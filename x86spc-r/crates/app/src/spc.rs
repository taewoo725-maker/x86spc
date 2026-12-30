//! SPC-1000 실행: 프레임 고리(입력 → 기계 → 화면 → 소리 → 시간 맞춤)와 F10 메뉴·파일 고르기.


use core::sync::atomic::{AtomicU64, Ordering};

use chips::mc6847::{self, Font};
use chips::tms9918::Tms9918;
use hal::BspToken;
use hal::uefi::file::BootVolume;
use hal::uefi::gop::{Gop, ModeNow};
use spc_core::{CPU_HZ, Spc1000};

use crate::bootlog::{self, say};
use crate::capture::Capture;
use crate::keyed::KeyEditor;
use crate::machine::{self, Machine, Roms, zeroed};
use crate::media::{self, Kind, Media};
use crate::settings::{self, Settings};
use crate::stateslots::{self, Slot, Slots};
use crate::usbfs::Fs;

/// USB 를 넘겨받기 전에 펌웨어 길로 읽어 두는 것
pub struct Files {
    rom: &'static [u8],
    font: Option<&'static [u8]>,
    fdd_rom: Option<&'static [u8]>,
    ui: Option<ui::Fonts>,
    ini: Option<&'static [u8]>,
    roms: Roms,
}

fn read(t: &BspToken, v: &BootVolume, path: &str) -> Option<&'static [u8]> {
    let size = usize::try_from(v.size(t, path)?).ok()?;
    if size == 0 || size > 4 << 20 {
        return None;
    }
    let buf = hal::uefi::alloc_pages(t, size, false)?;
    let n = v.read(t, path, buf).ok()?;
    Some(&buf[..n])
}

pub fn read_files(t: &BspToken, v: &BootVolume) -> Option<Files> {
    let Some(rom) = read(t, v, "Machines\\SPC-1000\\spcall.rom") else {
        say(t, format_args!("SPC-1000 ROM not found: \\Machines\\SPC-1000\\spcall.rom"));
        return None;
    };
    if rom.len() != 32768 {
        say(t, format_args!("SPC-1000 ROM size must be 32768 (\\Machines\\SPC-1000\\spcall.rom is {})", rom.len()));
        return None;
    }
    let font = read(t, v, "Machines\\SPC-1000\\MC6847.ROM");
    let fdd_rom = read(t, v, "Machines\\SPC-1000\\sd725a.bin");
    let regular = read(t, v, "fonts\\ui400.uif");
    let ui = regular.and_then(|r| {
        let or = |p: &str| read(t, v, p).unwrap_or(r);
        ui::Fonts::load(r, or("fonts\\ui600.uif"), or("fonts\\ui700.uif"), or("fonts\\mono500.uif")).ok()
    });
    say(t, format_args!("rom {} bytes, font {}, disk card {}, menu font {}", rom.len(), font.is_some(), fdd_rom.is_some(), ui.is_some()));
    let ini = read(t, v, settings::PATH);
    // 다른 기종의 ROM (있는 것만 메뉴에서 고를 수 있음)
    let all = |dir: &str, names: &[&str], out: &mut [&'static [u8]]| {
        names.iter().zip(out.iter_mut()).all(|(n, o)| {
            let mut p = ui::Txt::<64>::new();
            p.push("Machines\\").push(dir).push("\\").push(n);
            read(t, v, p.as_str()).map(|d| *o = d).is_some()
        })
    };
    let mut roms = Roms::default();
    let mut a: [&'static [u8]; 6] = [&[]; 6];
    if all("SPC-1500", &["ipl.rom", "basic.rom", "ss150fnt.bin", "ss151fnt.bin", "ss152fnt.bin", "ss153fnt.bin"], &mut a) {
        roms.s1500 = Some(a);
    }
    let mut x: [&'static [u8]; 3] = [&[]; 3];
    if all("X1", &["ipl.rom", "ank8.rom", "ank16.rom"], &mut x) {
        roms.x1 = Some(x);
    }
    if all("X1turbo", &["ipl.rom", "ank8.rom", "ank16.rom"], &mut x) {
        roms.x1turbo = Some(x);
        for (i, k) in roms.kanji.iter_mut().enumerate() {
            let mut p = ui::Txt::<64>::new();
            p.push("Machines\\X1turbo\\kanji").num(i as u64 + 1).push(".rom");
            *k = read(t, v, p.as_str());
        }
    }
    say(t, format_args!("machines: {:04b}", roms.mask()));
    Some(Files { rom, font, fdd_rom, ui, ini, roms })
}

/// 화면: 320x240 그림을 가운데 정수배로, 그 위에 메뉴
struct Screen {
    gop: Gop,
    mode: ModeNow,
    back: &'static mut [u32],
    /// 화면에서 기계 그림이 놓인 자리 (x, y, 폭, 높이)
    at: (usize, usize, usize, usize),
    video: ui::VideoPrefs,
    /// 기계 그림 크기
    sw: usize,
    sh: usize,
}

impl Screen {
    fn new(t: &BspToken) -> Option<Self> {
        let gop = Gop::locate(t)?;
        let mode = gop.now();
        let back = hal::uefi::alloc_u32(t, mode.w as usize * mode.h as usize, false)?;
        let mut s = Self { gop, mode, back, at: (0, 0, 0, 0), video: ui::VideoPrefs::new(), sw: 0, sh: 0 };
        if !s.source(mc6847::W, mc6847::H) {
            return None;
        }
        s.present(t, false);
        Some(s)
    }

    /// 그림 크기를 바꿈: 화면 비율 설정대로 가운데에. 화면보다 크면 거짓
    fn source(&mut self, sw: usize, sh: usize) -> bool {
        let (mw, mh) = (self.mode.w as usize, self.mode.h as usize);
        if mw < sw || mh < sh {
            return false;
        }
        (self.sw, self.sh) = (sw, sh);
        self.at = self.video.place(mw, mh, sw, sh);
        self.clear();
        true
    }

    fn clear(&mut self) {
        self.back.fill(0);
    }

    /// 화면 설정을 바꿈 (자리를 다시 잡고 지움)
    fn set_video(&mut self, v: ui::VideoPrefs) {
        self.video = v;
        self.source(self.sw, self.sh);
    }

    /// 기계 그림을 뒷버퍼에
    fn draw(&mut self, fb: &[u32]) {
        self.video.blit(self.back, self.mode.w as usize, self.at, fb, self.sw, self.sh);
    }

    fn canvas(&mut self) -> ui::Canvas<'_> {
        ui::Canvas::new(self.back, self.mode.w, self.mode.h, self.mode.w)
    }

    /// 화면으로 내보냄. `picture_only` 면 기계 그림 자리만
    fn present(&mut self, t: &BspToken, picture_only: bool) {
        let (x, y, w, h) = self.at;
        let r = if picture_only {
            (x as u32, y as u32, (x + w) as u32, (y + h) as u32)
        } else {
            (0, 0, self.mode.w, self.mode.h)
        };
        // 펌웨어 Blt 가 느린 PC 가 있어 화면 메모리가 BGR 이면 직접 복사
        if self.mode.bgr && self.mode.fb_base != 0 {
            hal::uefi::gop::direct_copy(&self.mode, self.back, self.mode.w, r);
        } else {
            self.gop.blt(t, self.back, self.mode.w, r);
        }
    }
}

const RING: usize = hal::hda::RING_FRAMES;
/// 디스크 톡 길이 (48 kHz 표본)
const TICK_LEN: usize = 240;

/// USB 소리 장치 (IO 코어가 돌림 — X86MSX 의 `UsbDev` 와 같은 길)
struct Usb {
    port: io_boot::AudioPort,
    ring: &'static mut [i16],
    /// 시작을 요청해 둔 꽂힘 번호 (같은 장치에 되풀이 요청하지 않게)
    asked: Option<u32>,
    /// 재생 위치가 멈춰 있는 프레임 수
    last_pos: u32,
    stuck: u32,
}

/// 모노 표본을 링에 이어 씀. 출력은 USB 소리 장치가 돌고 있으면 USB, 아니면 HDA
struct Sound {
    hda: Option<hal::hda::Hda>,
    usb: Option<Usb>,
    on_usb: bool,
    /// 쓸 자리. `RING` = 재생 위치에 다시 맞춤
    wp: usize,
    /// 디스크 접근 소리(틱): 남은 표본 수와 크기 0~100
    tick: usize,
    tick_vol: u8,
}

impl Sound {
    fn new(t: &BspToken, hda: Option<hal::hda::Hda>, st: Option<&mut io_boot::Storage>) -> Self {
        let usb = st.and_then(|s| s.audio_port_any()).and_then(|port| {
            let mem = hal::uefi::alloc_pages(t, RING * 4, false)?;
            // SAFETY: 4 KiB 정렬·RING*4 바이트·0 으로 채운 전용 영역 (돌려주지 않음)
            let ring = unsafe { core::slice::from_raw_parts_mut(mem.as_mut_ptr().cast::<i16>(), RING * 2) };
            Some(Usb { port, ring, asked: None, last_pos: 0, stuck: 0 })
        });
        Self { hda, usb, on_usb: false, wp: RING, tick: 0, tick_vol: 0 }
    }

    /// 프레임마다: 장치가 꽂히면 시작을 요청하고, 돌기 시작하면 넘어감. 빠지면 HDA 로 (기다리지 않음)
    fn follow(&mut self, t: &BspToken) {
        let Some(u) = self.usb.as_mut() else { return };
        u.port.beat();
        let mut now = false;
        if u.port.present() {
            let turn = u.port.attach_gen();
            // 다시 꽂으면 IO 코어가 저절로 이어서 켜므로, 돌고 있으면 또 요청하지 않고 그대로 씀
            if u.port.running() {
                u.asked = Some(turn);
                now = true;
            } else if !u.port.starting() && u.asked != Some(turn) {
                u.asked = Some(turn);
                u.port.request_start();
            }
        } else {
            u.asked = None;
        }
        if now {
            // 위치가 1 초 넘게 멈추면 다시 열기
            let pos = u.port.raw_pos();
            u.stuck = if pos == u.last_pos { u.stuck + 1 } else { 0 };
            u.last_pos = pos;
            if u.stuck >= 60 {
                u.stuck = 0;
                u.port.reopen();
            }
        }
        if now != self.on_usb {
            self.mute();
            self.on_usb = now;
            self.wp = RING;
            if now {
                let (v, p, rate, _) = self.usb.as_ref().map_or((0, 0, 0, false), |u| u.port.info());
                say(t, format_args!("sound: USB audio {v:04X}:{p:04X} {rate} Hz"));
            } else {
                say(t, format_args!("sound: USB audio gone, back to {}", if self.hda.is_some() { "HDA" } else { "nothing" }));
            }
        }
    }

    /// 드라이브 헤드의 짧은 '톡' (다음 [`Sound::push`] 들에 섞임)
    fn disk_tick(&mut self, vol: u8) {
        (self.tick, self.tick_vol) = (TICK_LEN, vol);
    }

    /// 톡 소리의 다음 표본: 400 Hz 네모파가 5 ms 동안 잦아듦
    fn tick_sample(&mut self) -> i32 {
        if self.tick == 0 {
            return 0;
        }
        let at = TICK_LEN - self.tick;
        let a = 4000 * i32::from(self.tick_vol) / 100 * self.tick as i32 / TICK_LEN as i32;
        self.tick -= 1;
        if (at / 60) & 1 == 0 { a } else { -a }
    }

    /// `fix` = 스피커 보정 (내장 스피커로 나갈 때만). 돌려줌 = 낸 소리의 최대 진폭
    fn push(&mut self, (left, right, gain): (&[i16], &[i16], i32), volume: u8, fix: (&mut ui::spkfx::SpkFx, u8)) -> u32 {
        let n = left.len().min(right.len()).min(RING);
        // 링을 빌리기 전에 틱 표본을 만들어 둠
        let mut click = [0i16; TICK_LEN];
        for c in click.iter_mut().take(n) {
            *c = self.tick_sample() as i16;
        }
        let (play, ring) = match (self.on_usb, self.usb.as_mut(), self.hda.as_mut()) {
            (true, Some(u), _) => (u.port.raw_pos() as usize / 4 % RING, &mut *u.ring),
            (false, _, Some(h)) => (h.raw_pos() as usize / 4 % RING, h.ring()),
            _ => return 0,
        };
        let lead = (self.wp + RING - play) % RING;
        if self.wp >= RING || !(400..=4800).contains(&lead) {
            self.wp = (play + 2400) % RING;
        }
        let first = self.wp;
        let (fx, level) = fix;
        let level = if self.on_usb { 0 } else { level };
        let mut peak = 0u32;
        for (i, (&l, &r)) in left[..n].iter().zip(&right[..n]).enumerate() {
            let tick = i32::from(click.get(i).copied().unwrap_or(0));
            // SPC 는 openMSX 와 같은 크기 (C 판 spcbridge)
            let v = |v: i16| (i32::from(v) * gain / 1000 + tick) * i32::from(volume) / 100;
            let (mut l, mut r) = (v(l), v(r));
            if level != 0 {
                (l, r) = fx.step(level, l, r);
            }
            let (l, r) = (l.clamp(-32768, 32767) as i16, r.clamp(-32768, 32767) as i16);
            ring[self.wp * 2] = l;
            ring[self.wp * 2 + 1] = r;
            peak = peak.max(u32::from(l.unsigned_abs())).max(u32::from(r.unsigned_abs()));
            self.wp = (self.wp + 1) % RING;
        }
        self.flush(first, n);
        peak
    }

    fn flush(&mut self, first: usize, n: usize) {
        match (self.on_usb, self.usb.as_mut(), self.hda.as_mut()) {
            (true, Some(u), _) => u.port.write(u.ring, first, n),
            (false, _, Some(h)) => {
                h.flush(first, n.min(RING - first));
                if n > RING - first {
                    h.flush(0, n - (RING - first));
                }
            }
            _ => {}
        }
    }

    /// 멈춘 동안 링에 남은 소리가 되풀이되지 않게
    fn mute(&mut self) {
        match (self.on_usb, self.usb.as_mut(), self.hda.as_mut()) {
            (true, Some(u), _) => u.ring.fill(0),
            (false, _, Some(h)) => h.ring().fill(0),
            _ => return,
        }
        self.flush(0, RING);
    }

    /// 끝낼 때: USB 재생 멈춤 요청, HDA 는 돌려줌
    fn finish(self) -> Option<hal::hda::Hda> {
        if let Some(u) = self.usb {
            u.port.stop();
        }
        self.hda
    }
}

/// 한 번 읽은 입력
pub struct Polled {
    /// 기계 키 행렬
    pub keys: crate::keys::Matrix,
    /// 새로 눌린 키 (HID 사용 번호)
    pub pressed: [u8; 16],
    pub n: usize,
    /// 게임패드 두 개: 지금 `PAD_*` 비트, 앞 단추 넷, 연결(비트 0·1)
    pub pads: [u8; 2],
    pub face: [u8; 2],
    pub pad_mask: u8,
    /// 지금 눌려 있는 PC 키 (세트 1, 확장은 0x80)
    pub held: [bool; 256],
}

/// 바깥(앱)이 주는 입력과 저장 장치
pub trait Host {
    fn poll(&mut self, t: &BspToken) -> Polled;
    fn storage(&mut self) -> Option<&mut io_boot::Storage>;
    fn keymap(&mut self) -> &mut crate::keys::Keymap;
}

const HID_F7: u8 = 0x40;
const HID_F8: u8 = 0x41;
const HID_F9: u8 = 0x42;
const HID_F10: u8 = 0x43;
const HID_F11: u8 = 0x44;
const HID_F12: u8 = 0x45;
const HID_PRTSC: u8 = 0x46;

/// 떠 있는 창
#[derive(Clone, Copy, PartialEq, Eq)]
enum Window {
    None,
    Menu,
    Pick(Kind),
    /// 카세트 창
    Tape,
    /// 디스크 창
    Disk,
    /// 시스템 보기 (고른 항목). 기계는 계속 돎
    Sys(usize),
    About,
    Help,
    /// 저장해 둔 상태 목록
    States,
    /// 키 편집 목록
    Keys,
    /// 바꿀 PC 키를 기다림 (SPC 키 번호)
    KeyWait(usize),
    /// 조이스틱 창. 기계는 멈춤
    Input,
    /// 믹서 창. 기계는 계속 돎
    Mixer,
    /// 알림 (Esc·Enter 로 닫음)
    Notice(&'static str),
}

static WATCH_HZ: AtomicU64 = AtomicU64::new(0);

extern "efiapi" fn on_watch(_: *mut core::ffi::c_void, _: *mut core::ffi::c_void) {
    hal::hda::hda_watch(WATCH_HZ.load(Ordering::Relaxed));
}

const LOG_PATH: &str = "X86SPC.LOG";
const STATE_CAP: usize = 4 << 20;

fn save_state(t: &BspToken, fs: &mut Fs, host: &mut dyn Host, m: &mut Machine, buf: &mut [u8]) -> &'static str {
    let path = m.kind().state_path();
    let ok = m.save_state(buf).is_some_and(|n| fs.save(t, host.storage(), path, &buf[..n]));
    bootlog::serial(format_args!("state save {}", if ok { "ok" } else { "FAILED" }));
    if ok { "# 상태 저장\n지금 상태를 \\States 폴더에 저장했습니다.\n디스크 내용은 담지 않습니다." } else { "# 상태 저장\n저장하지 못했습니다." }
}

/// 실패하면 알림 글 (성공은 조용히)
fn load_state(t: &BspToken, fs: &mut Fs, host: &mut dyn Host, m: &mut Machine, card: &mut Option<&'static mut Tms9918>, buf: &mut [u8]) -> Option<&'static str> {
    let Some(n) = fs.read(t, host.storage(), m.kind().state_path(), buf) else { return Some("# 상태 불러오기\n저장해 둔 상태가 없습니다.") };
    apply_state(m, card, &buf[..n])
}

/// VDP-UNIT 을 꽂거나 뺌 (뺀 카드는 `card` 에)
fn set_vdp(spc: &mut Spc1000, card: &mut Option<&'static mut Tms9918>, on: bool) {
    if on {
        if let Some(v) = card.take() {
            spc.attach_vdp(v);
        }
    } else if let Some(v) = spc.hw.vdp.take() {
        *card = Some(v);
    }
}

fn apply_state(m: &mut Machine, card: &mut Option<&'static mut Tms9918>, data: &[u8]) -> Option<&'static str> {
    // VDP-UNIT 은 저장할 때와 같이 맞춤
    let had_vdp = matches!(m, Machine::S1000(spc) if spc.hw.vdp.is_some());
    if let Machine::S1000(spc) = m {
        let Some(on) = Spc1000::state_has_vdp(data) else { return Some("# 상태 불러오기\n이 판에서 쓸 수 없는 상태 파일입니다.") };
        set_vdp(spc, card, on);
    }
    let ok = m.load_state(data);
    // 못 불러왔으면 VDP-UNIT 을 있던 대로
    if !ok && let Machine::S1000(spc) = m {
        set_vdp(spc, card, had_vdp);
    }
    bootlog::serial(format_args!("state load {}", if ok { "ok" } else { "FAILED" }));
    (!ok).then_some("# 상태 불러오기\n상태 파일이 지금 장치 구성과 맞지 않습니다.")
}

/// 새 자리에 저장 (들어 있는 매체의 경로도 함께)
fn save_slot(t: &BspToken, fs: &mut Fs, host: &mut dyn Host, m: &mut Machine, media: &Media, buf: &mut [u8]) -> &'static str {
    let ok = stateslots::next(t, fs, host.storage(), m.kind()).is_some_and(|slot| {
        let Some(n) = m.save_state(buf) else { return false };
        let Some(tail) = media.state_tail(m, &mut buf[n..]) else { return false };
        fs.save(t, host.storage(), slot.path().as_str(), &buf[..n + tail])
    });
    bootlog::serial(format_args!("state slot save {}", if ok { "ok" } else { "FAILED" }));
    if ok { "# 상태 저장\n\\States 폴더의 새 자리에 저장했습니다.\n디스크 내용은 담지 않습니다." } else { "# 상태 저장\n저장하지 못했습니다." }
}

/// 목록에서 고른 자리 (기종은 부르는 쪽이 이미 맞춤). 알릴 것이 있으면 알림 글
#[allow(clippy::too_many_arguments)]
fn load_slot(t: &BspToken, fs: &mut Fs, host: &mut dyn Host, m: &mut Machine, media: &mut Media, card: &mut Option<&'static mut Tms9918>, buf: &mut [u8], slot: Slot) -> Option<&'static str> {
    if m.kind() != slot.kind {
        return Some("# 상태 불러오기\n그 기종을 켤 수 없습니다.");
    }
    let Some(n) = fs.read(t, host.storage(), slot.path().as_str(), buf) else { return Some("# 상태 불러오기\n파일을 읽지 못했습니다.") };
    let (data, tail) = media::split_tail(&buf[..n]);
    // 테이프 위치를 되살리려면 매체가 먼저 들어 있어야 함
    let media_ok = tail.is_none_or(|x| media.restore_tail(t, fs, host.storage(), m, x));
    let refused = apply_state(m, card, data);
    if refused.is_none() {
        m.read_board(&mut media.board);
    }
    refused.or((!media_ok).then_some("# 상태 불러오기\n상태는 불러왔지만 저장할 때의 테이프·디스크를 넣지 못했습니다."))
}

/// 지금 값을 설정에 모아 바뀌었으면 저장. 저장에 실패하면 거짓 (`old` 를 그대로 두어 다음에 다시)
#[allow(clippy::too_many_arguments)]
fn save_settings(t: &BspToken, fs: &mut Fs, host: &mut dyn Host, m: &Machine, media: &Media, volume: u8, set: &mut Settings, buf: &mut [u8], old: &mut [u8], old_len: &mut usize) -> bool {
    set.volume = volume;
    if let Machine::S1000(spc) = m {
        set.vdp_unit = spc.hw.vdp.is_some();
    }
    set.tape_dir = media.tape_dir;
    set.disk_dir = media.disk_dir;
    set.hd = media.hd_dir;
    set.cart = media.cart_dir;
    set.board = media.board;
    set.tape_recent = media.tape_recent;
    set.disk_recent = media.disk_recent;
    set.video = media.video;
    let n = set.write(host.keymap(), buf);
    if buf[..n] == old[..*old_len] {
        return true;
    }
    let ok = fs.save(t, host.storage(), settings::PATH, &buf[..n]);
    bootlog::serial(format_args!("settings save {}", if ok { "ok" } else { "FAILED" }));
    if ok {
        old[..n].copy_from_slice(&buf[..n]);
        *old_len = n;
    }
    ok
}

fn menu_state<'a>(media: &'a Media, m: &Machine, mask: u8, paused: bool, volume: u8, set: &Settings) -> ui::MenuState<'a> {
    let mut st = media.menu_state(m, paused, volume);
    st.machines = mask;
    (st.speed, st.tape_fast, st.disk_fast) = (set.speed, set.tape_fast, set.disk_fast);
    st
}

/// ROM 을 못 읽었을 때 화면에 적는 글
pub const NO_ROM: &str = "SPC-1000 ROM (32768 bytes) is needed: \\Machines\\SPC-1000\\spcall.rom";

pub fn run(t: &BspToken, tsc_hz: u64, f: &mut Files, audio: Option<hal::hda::Hda>, host: &mut dyn Host) -> Option<hal::hda::Hda> {
    let (Some(slot), Some(media), Some(mut fs)) = (zeroed::<Spc1000>(t), Media::new(t), Fs::new(t, tsc_hz)) else { return audio };
    let spc = Spc1000::init_in(slot);
    if !spc.load_rom(f.rom) {
        crate::titleboot::stop(t);
        say(t, format_args!("ROM size must be 32768"));
        return audio;
    }
    if let Some(rom) = f.fdd_rom {
        machine::spc1000_fdd(t, spc, rom);
    }
    // VDP-UNIT 은 뺐다가 다시 꽂을 수 있게 들고 있음
    let mut card: Option<&'static mut Tms9918> = zeroed::<Tms9918>(t).map(|s| {
        // SAFETY: Tms9918 은 모든 칸이 0 이 올바른 값
        unsafe { s.assume_init_mut() }
    });
    if let Some(v) = card.take() {
        spc.attach_vdp(v);
    }
    spc.reset();
    let mut font = Font::new();
    if let Some(d) = f.font {
        font.load(d);
    }
    // 설정 (음량·VDP-UNIT·폴더·키)
    let mut set = Settings::new();
    if let Some(d) = f.ini {
        set.parse(d, host.keymap());
        bootlog::serial(format_args!("settings loaded: volume {}, {} bytes", set.volume, d.len()));
    }
    media.tape_dir = set.tape_dir;
    media.disk_dir = set.disk_dir;
    media.hd_dir = set.hd;
    media.cart_dir = set.cart;
    media.board = set.board;
    media.tape_recent = set.tape_recent;
    media.disk_recent = set.disk_recent;
    media.video = set.video;
    if !set.vdp_unit
        && let Some(v) = spc.hw.vdp.take()
    {
        card = Some(v);
    }
    let (Some(state), Some(ini_buf), Some(ini_old), Some(editor)) = (
        hal::uefi::alloc_pages(t, STATE_CAP, false),
        hal::uefi::alloc_pages(t, settings::CAP, false),
        hal::uefi::alloc_pages(t, settings::CAP, false),
        KeyEditor::new(t),
    ) else {
        return audio;
    };
    let Some(slot_win) = Slots::new(t) else { return audio };
    // 목록에서 고른 상태 (기종을 바꾼 뒤에 불러옴)
    let mut pending: Option<Slot> = None;
    let mut ini_old_len = set.write(host.keymap(), ini_old);
    // 설정 저장에 실패한 뒤 다시 하기까지 남은 프레임
    let mut ini_wait = 0u32;
    // 고른 기종. 만든 것은 다시 고를 때 쓰려고 둠
    let mut slots: [Option<Machine>; 4] = [None, None, None, None];
    let mut current = Machine::S1000(spc);
    let want = machine::Kind::from_index(set.machine);
    if want != machine::Kind::Spc1000
        && let Some(m) = Machine::create(t, want, &f.roms)
    {
        slots[0] = Some(core::mem::replace(&mut current, m));
    }
    host.keymap().kind = current.kind().index();
    let m = &mut current;
    // 시작 때 넣어 두는 것
    media.load_default(t, &mut fs, host.storage(), m);
    if m.kind() == machine::Kind::X1Turbo && !media.hd_dir.as_str().is_empty() {
        let p = media.hd_dir;
        media.insert_hd(t, &mut fs, host.storage(), m, p.as_str());
    }
    if m.kind() == machine::Kind::X1Turbo {
        media.restore_cart(t, &mut fs, host.storage(), m);
    }
    let mut hd_seen = 0u32;
    // X1 시계를 다음에 맞출 때까지 남은 프레임
    let mut clock_in = 0u32;
    let Some(mut screen) = Screen::new(t) else { return audio };
    let (Some(fb), Some(prev)) = (hal::uefi::alloc_u32(t, machine::FB_MAX, false), hal::uefi::alloc_u32(t, machine::FB_MAX, false)) else { return audio };
    {
        let (w, h) = m.size();
        screen.source(w, h);
    }
    let mut sound = Sound::new(t, audio, host.storage());
    let mut capture = Capture::new();
    let mut shot = false;

    let mut menu = ui::MenuBar::new();
    let mut picker = ui::Picker::new();
    let mut input_win = ui::InputWin::new();
    let mut mixer_win = ui::MixerWin::new(|_| true);
    // 지난 프레임에 눌려 있던 키 (키 잡기), 연결된 패드
    let (mut held_before, mut mask_before) = ([false; 256], 0u8);
    // 스피커 보정 필터, 믹서에 적을 저장 결과
    let (mut spk, mut mix_note) = (ui::spkfx::SpkFx::default(), "");
    let mut about = ui::About::new();
    let mut tape_win = ui::TapeWin::new(&ui::TapeState::default());
    let mut disk_win = ui::DiskWin::new(&[]);
    // 창 움직임의 시계, 고르기 전의 드라이브 모양, 테이프 작은 그림이 떠 있나
    let (win_t0, ms) = (hal::time::tsc(), (tsc_hz / 1000).max(1));
    let (mut before, mut reel_shown) = (0u32, false);
    let mut window = Window::None;
    static mut PERF: ui::Perf = ui::Perf::new();
    // SAFETY: run 은 메인 코어에서 한 번만 불리고 PERF 는 여기서만 씀
    let perf = unsafe { &mut *core::ptr::addr_of_mut!(PERF) };
    let Some(mut meter) = crate::perf::Meter::new(t, tsc_hz, perf) else { return sound.finish() };
    let (mut paused, mut volume, mut redraw, mut quit) = (false, set.volume, true, false);

    // 준비 끝: 방이 환해지고(켠 뒤 적어도 1.5초) 모니터 속으로 들어간다 — 돌아오면 검은 화면
    if let Some((ready, end)) = crate::titleboot::finish(t) {
        bootlog::serial(format_args!("title: the boot was ready {ready} ms after the title came up, the SPC-1000 starts at {end} ms"));
        let mut g = [(0u32, 0u32); 8];
        let n = crate::titleboot::gaps(&mut g);
        bootlog::serial(format_args!("title: the timer was held up {n} times for over 150 ms (start ms, length ms; first 8): {g:?}"));
    }
    // 창에서 쓴 키(Enter·Esc 등)는 모두 뗄 때까지 기계에 넘기지 않음
    let mut swallow = false;
    let mut period = tsc_hz * if m.kind() == machine::Kind::Spc1000 { 66817 } else { 66667 } / u64::from(CPU_HZ);
    let mut next = hal::time::tsc() + period;
    let (mut late, mut mark, mut since) = (0u32, hal::time::tsc(), 0u32);
    // 소리를 끈 중인가, 제한 없이 돌렸나, 화면 번호, 2배속에서 솎은 소리
    let (mut quiet, mut unpaced, mut frames) = (false, false, 0u32);
    let mut thin = [[0i16; 1024]; 2];
    say(t, format_args!("SPC-1000 running. hold B for BASIC; F8/F9 = save/load state, F10 = menu, F11 = reset, F12 = power off"));
    fs.save(t, host.storage(), LOG_PATH, bootlog::text());
    #[cfg(feature = "diag")] // [DIAG]
    crate::diag::running(t); // [DIAG]
    // 메인 고리가 멈추면(느린 USB 쓰기 따위) 펌웨어 타이머가 소리 링을 비워 되풀이 소리를 막음
    WATCH_HZ.store(tsc_hz, Ordering::Relaxed);
    let watch = hal::uefi::timer_start_stoppable(t, 100, on_watch);
    while !quit {
        let input = host.poll(t);
        #[cfg(feature = "diag")] // [DIAG]
        crate::diag::tick(t, &mut fs, host.storage()); // [DIAG]
        let (mut tape_ev, mut disk_ev) = (ui::TapeEvent::None, ui::DiskEvent::None);
        let now_ms = (hal::time::tsc() - win_t0) / ms;
        match window {
            Window::Tape => {
                let (moved, e) = tape_win.step(now_ms);
                redraw |= moved | tape_win.update(&media.tape_state(m));
                tape_ev = e;
            }
            Window::Disk => {
                let (moved, e) = disk_win.step(now_ms);
                redraw |= moved;
                disk_ev = e;
            }
            _ => {}
        }
        // 조이스틱 포트 값
        let pad = |n: usize| (input.pad_mask & (1 << n) != 0).then(|| input.pads[n & 1]);
        let joy_out = set.input.joy.frame(&input.held, pad, false, false);
        redraw |= window == Window::Input && input.pad_mask != mask_before;
        mask_before = input.pad_mask;
        // 키를 잡는 중이면 새로 눌린 키가 그 자리의 키
        let mut taken = false;
        if window == Window::Input && input_win.cap.is_some() {
            taken = true;
            if let Some(code) = (1..256).find(|&c| input.held[c] && !held_before[c]) {
                input_win.capture(&mut set.input, code as u8);
                redraw = true;
            }
        }
        held_before = input.held;
        let pad_buttons = input.pads[0] | input.pads[1];
        for &u in &input.pressed[..if taken { 0 } else { input.n }] {
            // 조이스틱 창에서 패드의 START·SELECT 는 시험만
            if window == Window::Input && ((u == HID_F10 && pad_buttons & 0x40 != 0) || (u == HID_F7 && pad_buttons & 0x80 != 0)) {
                continue;
            }
            // 화면 저장 키와 소리 저장 키(LShift+F7)는 어느 창에서든
            if u == HID_PRTSC {
                shot = true;
                continue;
            }
            if u == HID_F7 && input.held[0x2A] {
                if capture.recording {
                    sound.mute();
                    capture.stop(t, &mut fs, host.storage(), now_ms);
                } else {
                    capture.start(t, now_ms);
                }
                media.recording = capture.recording;
                redraw = true;
                continue;
            }
            let mut action = None;
            if let Window::KeyWait(i) = window {
                // 다음에 누른 PC 키를 그 SPC 키에 (Esc 취소, Del 처음대로)
                editor.pressed(host.keymap(), i, u);
                window = Window::Keys;
                redraw = true;
                continue;
            }
            if u == HID_F8 {
                action = Some(ui::Action::StateSave);
            } else if u == HID_F9 {
                action = Some(ui::Action::StateLoad);
            } else if u == HID_F12 {
                action = Some(ui::Action::PowerOff);
            } else if u == HID_F7 {
                action = Some(ui::Action::Pause);
            } else if u == HID_F11 {
                action = Some(ui::Action::Reset);
            } else if u == HID_F10 {
                window = match window {
                    Window::None if f.ui.is_some() => {
                        menu.show(&menu_state(media, m, f.roms.mask(), paused, volume, &set));
                        Window::Menu
                    }
                    _ => Window::None,
                };
                redraw = true;
            } else if let Some(k) = ui::Key::from_hid(u) {
                redraw = true;
                match window {
                    Window::None => redraw = false,
                    Window::Sys(sel) => match k {
                        ui::Key::Up => window = Window::Sys(sel.saturating_sub(1)),
                        ui::Key::Down => window = Window::Sys((sel + 1).min(2)),
                        ui::Key::Esc => window = Window::None,
                        _ => {}
                    },
                    Window::Menu => match menu.key(k, &menu_state(media, m, f.roms.mask(), paused, volume, &set)) {
                        ui::MenuEvent::Action(a) => action = Some(a),
                        ui::MenuEvent::Closed => window = Window::None,
                        ui::MenuEvent::None => {}
                    },
                    Window::States => match slot_win.key(k) {
                        stateslots::Event::None => {}
                        stateslots::Event::Close => window = Window::None,
                        stateslots::Event::Load(s) => {
                            pending = Some(s);
                            action = Some(ui::Action::Machine(s.kind.index() as u8));
                        }
                    },
                    Window::About | Window::Help => {
                        if about.key(k) {
                            window = Window::None;
                        }
                    }
                    Window::Keys => match editor.key(host.keymap(), k) {
                        crate::keyed::Event::None => {}
                        crate::keyed::Event::Close => window = Window::None,
                        crate::keyed::Event::Wait(i) => window = Window::KeyWait(i),
                    },
                    Window::KeyWait(_) => {}
                    Window::Input => {
                        if input_win.key(k, &mut set.input) == ui::InEvent::Close {
                            menu.show(&menu_state(media, m, f.roms.mask(), paused, volume, &set));
                            window = Window::Menu;
                        }
                    }
                    Window::Mixer => {
                        set.mixer.master = volume;
                        mix_note = "바꾼 값은 바로 쓰이고, 메뉴를 닫으면 저장됩니다";
                        match mixer_win.key(k, &mut set.mixer) {
                            ui::MixEvent::Changed => volume = set.mixer.master,
                            ui::MixEvent::Save => {
                                set.volume = volume;
                                set.video = media.video;
                                let n = set.write(host.keymap(), ini_buf);
                                let ok = fs.save(t, host.storage(), settings::PATH, &ini_buf[..n]);
                                bootlog::serial(format_args!("settings save {}", if ok { "ok" } else { "FAILED" }));
                                if ok {
                                    ini_old[..n].copy_from_slice(&ini_buf[..n]);
                                    ini_old_len = n;
                                }
                                mix_note = if ok { "설정을 저장했습니다" } else { "저장하지 못했습니다" };
                            }
                            ui::MixEvent::Close => {
                                menu.show(&menu_state(media, m, f.roms.mask(), paused, volume, &set));
                                window = Window::Menu;
                            }
                            ui::MixEvent::None => {}
                        }
                    }
                    Window::Notice(_) => {
                        if about.key(k) {
                            window = Window::None;
                        }
                    }
                    Window::Tape => {
                        if tape_ev == ui::TapeEvent::None {
                            tape_ev = tape_win.key(k);
                        }
                    }
                    Window::Disk => {
                        if disk_ev == ui::DiskEvent::None {
                            disk_ev = disk_win.key(k);
                        }
                    }
                    Window::Pick(kind) => {
                        if media.pick_key(t, &mut fs, host.storage(), m, &mut picker, kind, k) {
                            // 고르거나 그만두면 연 창으로. 바뀌었으면 들어가는 움직임
                            match kind {
                                Kind::Tape => {
                                    let st = media.tape_state(m);
                                    tape_win = ui::TapeWin::new(&st);
                                    if st.sig() != before {
                                        tape_win.inserted();
                                    }
                                    window = Window::Tape;
                                }
                                Kind::Hard => window = Window::None,
                                Kind::Cart => {
                                    // 소프트가 카드를 처음부터 보게 다시 켬
                                    if media.take_cart_new() {
                                        m.reset();
                                    }
                                    window = Window::None;
                                }
                                Kind::Disk(d) => {
                                    disk_win = media.disk_window(m);
                                    disk_win.focus(d as u8, media.disk_sig(d) != before);
                                    window = Window::Disk;
                                }
                            }
                        }
                    }
                }
            }
            let Some(a) = action else { continue };
            #[cfg(feature = "diag")] // [DIAG]
            bootlog::serial(format_args!("menu: {a:?}")); // [DIAG]
            redraw = true;
            // 체크·음량·화면 설정은 메뉴를 열어 둔 채, 나머지는 닫음
            if !matches!(a, ui::Action::Pause | ui::Action::VdpUnit | ui::Action::Volume(_) | ui::Action::Speed(_) | ui::Action::TapeFast | ui::Action::DiskFast | ui::Action::Monitor(_) | ui::Action::Scanlines(_) | ui::Action::Aspect(_) | ui::Action::ShotFull) {
                menu.close();
                window = Window::None;
            }
            match a {
                ui::Action::PowerOff => quit = true,
                ui::Action::Reboot => {
                    crate::app::REBOOT.store(true, core::sync::atomic::Ordering::Relaxed);
                    quit = true;
                }
                ui::Action::Reset => {
                    m.reset();
                    paused = false;
                    mark = hal::time::tsc();
                    since = 0;
                }
                ui::Action::Pause => paused = !paused,
                ui::Action::VdpUnit => {
                    if let Machine::S1000(spc) = m {
                        match spc.hw.vdp.take() {
                            Some(v) => card = Some(v),
                            None => {
                                if let Some(v) = card.take() {
                                    spc.attach_vdp(v);
                                }
                            }
                        }
                    }
                }
                ui::Action::Machine(i) => {
                    let kind = machine::Kind::from_index(usize::from(i));
                    if kind != m.kind() {
                        if let Some(next) = slots[kind.index()].take().or_else(|| Machine::create(t, kind, &f.roms)) {
                            // 넣은 것은 저장하고 모두 뺌. 못 썼으면 이번에는 바꾸지 않음
                            if !media.eject_all(t, &mut fs, host.storage(), m) {
                                slots[kind.index()] = Some(next);
                                pending = None;
                                continue;
                            }
                            clock_in = 0;
                            let old = core::mem::replace(m, next);
                            let at = old.kind().index();
                            slots[at] = Some(old);
                            // 스위치를 먼저 맞추고 켬 (불러온 상태가 다음 프레임에 리셋되지 않게)
                            m.apply_board(&media.board);
                            m.reset();
                            if kind == machine::Kind::X1Turbo && !media.hd_dir.as_str().is_empty() {
                                let p = media.hd_dir;
                                media.insert_hd(t, &mut fs, host.storage(), m, p.as_str());
                            }
                            if kind == machine::Kind::X1Turbo {
                                media.restore_cart(t, &mut fs, host.storage(), m);
                            }
                            host.keymap().kind = kind.index();
                            let (w, h) = m.size();
                            screen.source(w, h);
                            prev.fill(u32::MAX);
                            period = tsc_hz * if kind == machine::Kind::Spc1000 { 66817 } else { 66667 } / u64::from(CPU_HZ);
                            set.machine = kind.index();
                            paused = false;
                            swallow = true;
                            mark = hal::time::tsc();
                            since = 0;
                            bootlog::serial(format_args!("machine: {}", kind.key()));
                        } else {
                            bootlog::serial(format_args!("machine: cannot start {}", kind.key()));
                        }
                    }
                }
                ui::Action::Volume(v) => volume = v,
                ui::Action::Board(op) => {
                    use ui::BoardOp;
                    match op {
                        BoardOp::CartInsert => {
                            if f.ui.is_some() {
                                media.open_folder(t, &mut fs, host.storage(), Kind::Cart);
                                picker.reset();
                                window = Window::Pick(Kind::Cart);
                            }
                        }
                        BoardOp::CartEject => {
                            media.detach_cart(m);
                            media.cart_dir = settings::Text::EMPTY;
                        }
                        BoardOp::Nmi | BoardOp::Ipl => {
                            m.front_button(op);
                            paused = false;
                        }
                        BoardOp::Play | BoardOp::Stop | BoardOp::Ff | BoardOp::Rew => m.front_button(op),
                        _ => media.board.toggle(op),
                    }
                }
                ui::Action::Speed(v) => set.speed = v,
                ui::Action::TapeFast => set.tape_fast = !set.tape_fast,
                ui::Action::DiskFast => set.disk_fast = !set.disk_fast,
                ui::Action::Screenshot => shot = true,
                ui::Action::AudioRec => {
                    if capture.recording {
                        sound.mute();
                        capture.stop(t, &mut fs, host.storage(), now_ms);
                    } else {
                        capture.start(t, now_ms);
                    }
                    media.recording = capture.recording;
                }
                ui::Action::Monitor(i) => media.video.monitor = i,
                ui::Action::Scanlines(v) => media.video.scanlines = v,
                ui::Action::Aspect(v) => media.video.aspect = v,
                ui::Action::ShotFull => media.video.shot_full = !media.video.shot_full,
                ui::Action::StateSave => {
                    about = ui::About::new();
                    let msg = save_state(t, &mut fs, host, m, state);
                    // 글꼴이 없으면 알림을 그릴 수 없으므로 창을 열지 않음 (보이지 않는 창이 기계를 멈추던 것)
                    if f.ui.is_some() {
                        window = Window::Notice(msg);
                    }
                }
                ui::Action::StateLoad => {
                    if let Some(msg) = load_state(t, &mut fs, host, m, &mut card, state) {
                        about = ui::About::new();
                        if f.ui.is_some() {
                            window = Window::Notice(msg);
                        } else {
                            bootlog::serial(format_args!("state load refused"));
                        }
                    }
                    m.read_board(&mut media.board);
                    mark = hal::time::tsc();
                    since = 0;
                }
                ui::Action::SlotSave => {
                    about = ui::About::new();
                    let msg = save_slot(t, &mut fs, host, m, media, state);
                    if f.ui.is_some() {
                        window = Window::Notice(msg);
                    }
                }
                ui::Action::SlotList => {
                    if f.ui.is_some() {
                        slot_win.open(t, &mut fs, host.storage());
                        window = Window::States;
                    }
                }
                ui::Action::Help => {
                    if f.ui.is_some() {
                        about = ui::About::new();
                        window = Window::Help;
                    }
                }
                ui::Action::KeyEdit => {
                    editor.open(host.keymap());
                    window = Window::Keys;
                }
                ui::Action::About => {
                    about = ui::About::new();
                    window = Window::About;
                }
                ui::Action::Input => {
                    if f.ui.is_some() {
                        input_win = ui::InputWin::new();
                        window = Window::Input;
                    }
                }
                ui::Action::Mixer => {
                    if f.ui.is_some() {
                        mixer_win = ui::MixerWin::new(|c| m.has_channel(c));
                        set.mixer.master = volume;
                        mix_note = "바꾼 값은 바로 쓰이고, 메뉴를 닫으면 저장됩니다";
                        window = Window::Mixer;
                    }
                }
                ui::Action::SysView => {
                    if f.ui.is_some() {
                        window = Window::Sys(0);
                    }
                }
                ui::Action::Tape => {
                    if f.ui.is_some() {
                        tape_win = ui::TapeWin::new(&media.tape_state(m));
                        window = Window::Tape;
                    }
                }
                ui::Action::NewTape => {
                    media.new_tape(t, &mut fs, host.storage(), m);
                }
                ui::Action::HardDisk => {
                    if f.ui.is_some() {
                        media.open_folder(t, &mut fs, host.storage(), Kind::Hard);
                        picker.reset();
                        window = Window::Pick(Kind::Hard);
                    }
                }
                ui::Action::HardEject => {
                    if media.eject_hd(t, &mut fs, host.storage(), m) {
                        media.hd_dir = settings::Text::EMPTY;
                    }
                }
                ui::Action::NewDiskA => {
                    media.new_disk(t, &mut fs, host.storage(), m, 0);
                }
                ui::Action::NewDiskB => {
                    media.new_disk(t, &mut fs, host.storage(), m, 1);
                }
                ui::Action::Disk => {
                    if f.ui.is_some() {
                        disk_win = media.disk_window(m);
                        window = Window::Disk;
                    }
                }
            }
            if let Some(s) = pending.take() {
                if let Some(msg) = load_slot(t, &mut fs, host, m, media, &mut card, state, s) {
                    about = ui::About::new();
                    window = Window::Notice(msg);
                }
                swallow = true;
                mark = hal::time::tsc();
                since = 0;
            }
        }
        if quit {
            // 끄기 전에 모두 저장 (메뉴를 연 채 눌러도). 못 쓴 것이 있으면 알리고 한 번은 끄지 않음
            let mut saved = media.flush(t, &mut fs, host.storage(), m);
            saved &= save_settings(t, &mut fs, host, m, media, volume, &mut set, ini_buf, ini_old, &mut ini_old_len);
            if !media.keep(media::K_QUIT, saved) {
                break;
            }
            (quit, ini_wait) = (false, media::RETRY);
            crate::app::REBOOT.store(false, core::sync::atomic::Ordering::Relaxed);
            redraw = true;
        }

        // 카세트 창이 알린 일 (F8 등으로 창이 닫혔으면 버림)
        if window == Window::Tape && tape_ev != ui::TapeEvent::None {
            redraw = true;
            match tape_ev {
                ui::TapeEvent::Close => {
                    menu.show(&menu_state(media, m, f.roms.mask(), paused, volume, &set));
                    window = Window::Menu;
                }
                ui::TapeEvent::Insert => {
                    before = media.tape_state(m).sig();
                    media.open_folder(t, &mut fs, host.storage(), Kind::Tape);
                    picker.reset();
                    window = Window::Pick(Kind::Tape);
                }
                ui::TapeEvent::Pick(i) => {
                    let path = media.tape_recent.list[usize::from(i) % crate::settings::RECENT];
                    if media.insert_tape(t, &mut fs, host.storage(), m, path.as_str()) {
                        tape_win = ui::TapeWin::new(&media.tape_state(m));
                        tape_win.inserted();
                    }
                }
                ui::TapeEvent::Eject => {
                    media.eject_tape(t, &mut fs, host.storage(), m);
                }
                ui::TapeEvent::Rewind => media.rewind(m),
                ui::TapeEvent::Loaded => window = Window::None,
                _ => {}
            }
        }
        if window == Window::Disk && disk_ev != ui::DiskEvent::None {
            redraw = true;
            match disk_ev {
                ui::DiskEvent::Close => {
                    menu.show(&menu_state(media, m, f.roms.mask(), paused, volume, &set));
                    window = Window::Menu;
                }
                ui::DiskEvent::Insert(d) => {
                    let d = usize::from(d & 1);
                    before = media.disk_sig(d);
                    media.open_folder(t, &mut fs, host.storage(), Kind::Disk(d));
                    picker.reset();
                    window = Window::Pick(Kind::Disk(d));
                }
                ui::DiskEvent::Eject(d) => {
                    let d = usize::from(d & 1);
                    media.eject_disk(t, &mut fs, host.storage(), m, d);
                    disk_win.update(media.drive(m, d));
                }
                ui::DiskEvent::Next(d) => {
                    let d = usize::from(d & 1);
                    media.next_disk(t, &mut fs, host.storage(), m, d);
                    disk_win.update(media.drive(m, d));
                }
                ui::DiskEvent::Wp(d) => {
                    let d = usize::from(d & 1);
                    media.toggle_wp(m, d);
                    disk_win.update(media.drive(m, d));
                }
                ui::DiskEvent::Recent(_) => disk_win.note = "최근 파일이 없습니다",
                ui::DiskEvent::Pick(d, i) => {
                    let d = usize::from(d & 1);
                    let path = media.disk_recent.list[usize::from(i) % crate::settings::RECENT];
                    if media.insert_disk(t, &mut fs, host.storage(), m, d, path.as_str(), 0) {
                        disk_win = media.disk_window(m);
                        disk_win.focus(d as u8, true);
                    } else {
                        disk_win.note = "파일을 넣지 못했습니다";
                    }
                }
                ui::DiskEvent::Run(_) => {
                    m.reset();
                    paused = false;
                    window = Window::None;
                    mark = hal::time::tsc();
                    since = 0;
                }
                ui::DiskEvent::None => {}
            }
        }

        let switched = m.apply_board(&media.board);
        if m.turbo_dip_sync(media.board.hd_boot) || switched {
            m.reset();
            bootlog::serial(format_args!("DIP switches changed: restarted"));
        }
        if clock_in == 0 {
            m.set_clock(t);
            clock_in = 60;
        }
        clock_in -= 1;

        // 창을 모두 닫았고 설정이 바뀌었으면 저장 (실패했으면 한참 뒤에 다시)
        let due = ini_wait == 1;
        ini_wait = ini_wait.saturating_sub(1);
        if window == Window::None && (due || (redraw && ini_wait == 0)) && !save_settings(t, &mut fs, host, m, media, volume, &mut set, ini_buf, ini_old, &mut ini_old_len) {
            ini_wait = media::RETRY;
            media.alert = Some(media::FAILED);
        }

        swallow |= window != Window::None;

        sound.follow(t);
        // 살아 있다는 신호와 헤드폰 꽂힘 확인 (30 번에 한 번 일함)
        hal::hda::hda_heartbeat();
        if let Some(h) = sound.hda.as_mut() {
            h.hp_poll(t);
        }

        // 메뉴가 떠 있거나 일시정지면 기계를 멈춤
        let run = matches!(window, Window::None | Window::Sys(_) | Window::Mixer) && !paused;
        if run {
            if swallow && input.keys == crate::keys::Matrix::NONE {
                swallow = false;
            }
            let keys = if swallow { crate::keys::Matrix::NONE } else { input.keys };
            set.mixer.master = volume;
            m.apply_mixer(&set.mixer);
            let joy = if swallow { [0; 2] } else { joy_out.port };
            let master = if set.mixer.master_mute { 0 } else { volume };
            // 디스크·하드를 읽고 쓰는 동안 톡
            let disk_vol = set.mixer.ch_vol(ui::Ch::Disk);
            let tock = disk_vol != 0 && m.disk_motor() && frames % 6 == 0;
            if tock {
                sound.disk_tick(disk_vol);
            }
            let used = m.hd_used();
            let hard_vol = set.mixer.ch_vol(ui::Ch::Hard);
            let hard = hard_vol != 0 && used != hd_seen && frames % 3 == 0;
            if hard {
                sound.disk_tick(hard_vol);
                hd_seen = used;
            }
            // 빠르게: 테이프·디스크 모터가 도는 동안과 '최대'는 화면 한 번 시간의 3/4 만큼 돌림
            let speed = set.speed;
            let fast = |m: &Machine| speed == 0 || (set.tape_fast && media.tape_running(m)) || (set.disk_fast && media.disk_running(m));
            let turbo = fast(m);
            let times = if turbo { u32::MAX } else { u32::from(speed / 100).max(1) };
            let deadline = hal::time::tsc() + period * 3 / 4;
            // 최대 속도와 4배는 소리를 끔 (C 판: 200% 넘으면 무음), 2배는 솎아 냄
            let silent = turbo || times > 2;
            if silent && !quiet {
                sound.mute();
                sound.wp = RING;
            }
            quiet = silent;
            let (mut k, mut peak, mut full) = (0, 0, false);
            loop {
                m.run_frame(&keys, joy);
                k += 1;
                if !silent {
                    full |= capture.feed(m.audio());
                    let (l, r, gain) = m.audio();
                    let audio = if times == 2 {
                        let n = l.len().min(r.len()).min(thin[0].len() * 2) / 2;
                        for (o, i) in (0..n).map(|i| (i, i * 2)) {
                            (thin[0][o], thin[1][o]) = (l[i], r[i]);
                        }
                        (&thin[0][..n], &thin[1][..n], gain)
                    } else {
                        (l, r, gain)
                    };
                    peak = sound.push(audio, master, (&mut spk, set.mixer.spk));
                }
                since += 1;
                meter.frame();
                // 모터가 멎으면 바로 보통 속도로
                if k >= times || (turbo && (!fast(m) || hal::time::tsc() >= deadline)) {
                    break;
                }
            }
            unpaced = turbo;
            // 녹음 파일이 다 참
            if full {
                sound.mute();
                capture.stop(t, &mut fs, host.storage(), now_ms);
                media.recording = false;
                redraw = true;
            }
            if window == Window::Mixer {
                let mut levels = m.levels();
                if hard {
                    levels[ui::Ch::Hard as usize] = 40 * u16::from(hard_vol);
                }
                if tock {
                    levels[ui::Ch::Disk as usize] = 40 * u16::from(disk_vol);
                }
                mixer_win.feed(&levels, peak);
                redraw |= frames % 3 == 0;
            }
            frames = frames.wrapping_add(1);
            media.save_tick(t, &mut fs, host.storage(), m);
        }
        if meter.tick(t, period, perf) && matches!(window, Window::Sys(_)) {
            redraw = true;
        }
        // 조이스틱 창의 시험 칸
        let port = if window == Window::Input { input_win.shown_port(&set.input) } else { 0 };
        let shown = set.input.joy.pad_of(port).unwrap_or(0);
        let shown_on = input.pad_mask & (1 << shown) != 0;
        let test = ui::Probe {
            pad: shown_on.then(|| input.pads[shown & 1]),
            face: if shown_on { input.face[shown & 1] } else { 0 },
            port: port as u8,
            value: joy_out.port[port],
        };
        let env = ui::InputEnv { pad: [0, 1].map(|n| (input.pad_mask & (1 << n) != 0).then_some("USB gamepad")) };
        let test_moved = window == Window::Input && input_win.tick(test, now_ms as u32);
        m.render(&font, fb);
        if screen.video != media.video {
            screen.set_video(media.video);
            redraw = true;
        }
        if let Some(a) = media.alert.take() {
            capture.notify(a, now_ms);
            redraw = true;
        }
        redraw |= capture.expire(now_ms);
        if redraw {
            screen.clear();
            screen.draw(fb);
            if let Some(fonts) = f.ui.as_ref() {
                let mut c = screen.canvas();
                match window {
                    Window::None => {}
                    Window::Menu => {
                        menu.draw(&mut c, fonts, &menu_state(media, m, f.roms.mask(), paused, volume, &set));
                    }
                    Window::About => {
                        about.draw(&mut c, fonts, env!("CARGO_PKG_VERSION"), ui::ABOUT_TEXT);
                    }
                    Window::Tape => {
                        tape_win.behind = false;
                        tape_win.draw(&mut c, fonts);
                    }
                    Window::Disk => {
                        disk_win.behind = false;
                        disk_win.draw(&mut c, fonts);
                    }
                    Window::Pick(kind) => {
                        // 연 창을 왼쪽 위로 비껴 뒤에 깔고 고르기 창
                        if matches!(kind, Kind::Tape) {
                            tape_win.behind = true;
                            tape_win.draw(&mut c, fonts);
                        } else {
                            disk_win.behind = true;
                            disk_win.draw(&mut c, fonts);
                        }
                        media.draw_picker(&mut c, fonts, &mut picker, kind);
                    }
                    Window::Help => {
                        about.draw_help(&mut c, fonts);
                    }
                    Window::States => slot_win.draw(&mut c, fonts),
                    Window::Keys => editor.draw(&mut c, fonts),
                    Window::Input => input_win.draw(&mut c, fonts, &set.input, &env),
                    Window::Mixer => {
                        set.mixer.master = volume;
                        mixer_win.draw(&mut c, fonts, &set.mixer, mix_note);
                    }
                    Window::Sys(sel) => ui::draw_sys(&mut c, fonts, sel, perf),
                    Window::KeyWait(i) => editor.draw_wait(&mut c, fonts, m.kind().index(), i),
                    Window::Notice(msg) => {
                        about.draw(&mut c, fonts, env!("CARGO_PKG_VERSION"), msg);
                    }
                }
                if let Some(note) = capture.note() {
                    ui::draw_toast(&mut c, fonts, note);
                }
            }
            screen.present(t, false);
            prev.copy_from_slice(fb);
            redraw = false;
            if !run {
                sound.mute();
            }
        } else if test_moved && let Some(fonts) = f.ui.as_ref() {
            input_win.draw_test(&mut screen.canvas(), fonts, &set.input, &env);
            screen.present(t, false);
        }
        // 테이프가 도는 동안은 화면 위에 작은 녹음기 (다 읽으면 지움)
        let reel = run && m.tape_motor() && f.ui.is_some() && media.tape_state(m).present;
        // 창이 떠 있으면 화면은 다시 그릴 때만 바꿈 (시스템 보기는 1초마다)
        if run && window == Window::None && (reel || reel_shown || fb != prev) {
            screen.draw(fb);
            if reel && let Some(fonts) = f.ui.as_ref() {
                let s = media.tape_state(m);
                ui::draw_running(&mut screen.canvas(), fonts, s.name.as_str(), s.pos_kb, s.size_kb, now_ms);
            }
            if let (Some(note), Some(fonts)) = (capture.note(), f.ui.as_ref()) {
                ui::draw_toast(&mut screen.canvas(), fonts, note);
                screen.present(t, false);
            } else {
                screen.present(t, true);
            }
            prev.copy_from_slice(fb);
        }
        reel_shown = reel;
        // 지금 보이는 화면을 다 그린 뒤에 저장
        if core::mem::take(&mut shot) {
            sound.mute();
            if media.video.shot_full {
                let (w, h) = (screen.mode.w as usize, screen.mode.h as usize);
                let back = &*screen.back;
                capture.screenshot(t, &mut fs, host.storage(), w, h, |x, y| back[y * w + x], now_ms);
            } else {
                let (w, v) = (screen.sw, screen.video);
                capture.screenshot(t, &mut fs, host.storage(), w, screen.sh, |x, y| v.tint(fb[y * w + x]), now_ms);
            }
            // 알림이 바로 보이게 (일시정지·메뉴 중에도)
            if let (Some(note), Some(fonts)) = (capture.note(), f.ui.as_ref()) {
                ui::draw_toast(&mut screen.canvas(), fonts, note);
                screen.present(t, false);
            }
        }
        if since >= 300 {
            let now = hal::time::tsc();
            bootlog::serial(format_args!("frames 300 ({} ms per 300, late {late}) pc {:04X}", (now - mark) * 1000 / tsc_hz, m.pc()));
            mark = now;
            since = 0;
        }
        let now = hal::time::tsc();
        if now > next + 5 * period {
            next = now;
            if run {
                late += 1;
            }
        }
        let rest = hal::time::tsc();
        while hal::time::tsc() < next {
            hal::uefi::stall(t, 100);
        }
        meter.idle(hal::time::tsc() - rest);
        next += period;
        // 제한 없이 돌린 뒤에는 밀린 시간을 갚지 않음
        if core::mem::take(&mut unpaced) {
            next = hal::time::tsc() + period / 4;
        }
        if !run {
            mark = hal::time::tsc();
            since = 0;
        }
    }
    capture.stop(t, &mut fs, host.storage(), 0);
    #[cfg(feature = "diag")] // [DIAG]
    bootlog::serial(format_args!("quit (power off or PC reboot)")); // [DIAG]
    fs.save(t, host.storage(), LOG_PATH, bootlog::text());
    media.flush(t, &mut fs, host.storage(), m);
    if let Some(h) = watch {
        hal::uefi::timer_stop(t, h);
    }
    sound.finish()
}
