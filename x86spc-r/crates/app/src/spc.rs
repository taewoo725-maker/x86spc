//! SPC-1000 실행: 프레임 고리(입력 → 기계 → 화면 → 소리 → 시간 맞춤)와 F10 메뉴·파일 고르기.

use core::mem::MaybeUninit;

use chips::mc6847::{self, Font};
use chips::tms9918::{self, Tms9918};
use hal::BspToken;
use hal::uefi::file::BootVolume;
use hal::uefi::gop::{Gop, ModeNow};
use spc_core::{CPU_HZ, Fdd, Spc1000};

use crate::bootlog::{self, say};
use crate::media::{Kind, Media};
use crate::usbfs::Fs;

/// USB 를 넘겨받기 전에 펌웨어 길로 읽어 두는 것
pub struct Files {
    rom: &'static [u8],
    font: Option<&'static [u8]>,
    fdd_rom: Option<&'static [u8]>,
    ui: Option<ui::Fonts>,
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
    let font = read(t, v, "Machines\\SPC-1000\\MC6847.ROM");
    let fdd_rom = read(t, v, "Machines\\SPC-1000\\sd725a.bin");
    let regular = read(t, v, "fonts\\ui400.uif");
    let ui = regular.and_then(|r| {
        let or = |p: &str| read(t, v, p).unwrap_or(r);
        ui::Fonts::load(r, or("fonts\\ui600.uif"), or("fonts\\ui700.uif"), or("fonts\\mono500.uif")).ok()
    });
    say(t, format_args!("rom {} bytes, font {}, disk card {}, menu font {}", rom.len(), font.is_some(), fdd_rom.is_some(), ui.is_some()));
    Some(Files { rom, font, fdd_rom, ui })
}

/// 화면: 320x240 그림을 가운데 정수배로, 그 위에 메뉴
struct Screen {
    gop: Gop,
    mode: ModeNow,
    back: &'static mut [u32],
    scale: usize,
    x: usize,
    y: usize,
}

impl Screen {
    fn new(t: &BspToken) -> Option<Self> {
        let gop = Gop::locate(t)?;
        let mode = gop.now();
        let back = hal::uefi::alloc_u32(t, mode.w as usize * mode.h as usize, false)?;
        let scale = (mode.w as usize / mc6847::W).min(mode.h as usize / mc6847::H).max(1);
        if (mode.w as usize) < mc6847::W * scale || (mode.h as usize) < mc6847::H * scale {
            return None;
        }
        let x = (mode.w as usize - mc6847::W * scale) / 2;
        let y = (mode.h as usize - mc6847::H * scale) / 2;
        let mut s = Self { gop, mode, back, scale, x, y };
        s.clear();
        s.present(t, false);
        Some(s)
    }

    fn clear(&mut self) {
        self.back.fill(0);
    }

    /// 기계 그림을 뒷버퍼에
    fn draw(&mut self, fb: &[u32]) {
        let w = self.mode.w as usize;
        let s = self.scale;
        for sy in 0..mc6847::H {
            let first = (self.y + sy * s) * w + self.x;
            for (sx, px) in fb[sy * mc6847::W..][..mc6847::W].iter().enumerate() {
                self.back[first + sx * s..first + (sx + 1) * s].fill(*px & 0x00FF_FFFF);
            }
            for k in 1..s {
                self.back.copy_within(first..first + mc6847::W * s, first + k * w);
            }
        }
    }

    fn canvas(&mut self) -> ui::Canvas<'_> {
        ui::Canvas::new(self.back, self.mode.w, self.mode.h, self.mode.w)
    }

    /// 화면으로 내보냄. `picture_only` 면 기계 그림 자리만
    fn present(&mut self, t: &BspToken, picture_only: bool) {
        let s = self.scale;
        let r = if picture_only {
            (self.x as u32, self.y as u32, (self.x + mc6847::W * s) as u32, (self.y + mc6847::H * s) as u32)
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

/// HDA 링에 모노 표본을 이어 씀. 재생 위치보다 앞서 가게 유지
struct Sound {
    h: hal::hda::Hda,
    wp: usize,
}

impl Sound {
    fn push(&mut self, samples: &[i16], volume: u8) {
        let play = self.h.raw_pos() as usize / 4 % RING;
        let lead = (self.wp + RING - play) % RING;
        if !(400..=4800).contains(&lead) {
            self.wp = (play + 2400) % RING;
        }
        let first = self.wp;
        let ring = self.h.ring();
        for &v in samples {
            // openMSX 와 같은 크기 (C 판 spcbridge)
            let v = (i32::from(v) * 1196 / 1000 * i32::from(volume) / 100).clamp(-32768, 32767) as i16;
            ring[self.wp * 2] = v;
            ring[self.wp * 2 + 1] = v;
            self.wp = (self.wp + 1) % RING;
        }
        let n = samples.len();
        self.h.flush(first, n.min(RING - first));
        if n > RING - first {
            self.h.flush(0, n - (RING - first));
        }
    }

    /// 멈춘 동안 링에 남은 소리가 되풀이되지 않게
    fn mute(&mut self) {
        self.h.ring().fill(0);
        self.h.flush(0, RING);
    }
}

/// 한 번 읽은 입력
pub struct Polled {
    /// 기계 키 행렬
    pub keys: crate::keys::Matrix,
    /// 새로 눌린 키 (HID 사용 번호)
    pub pressed: [u8; 16],
    pub n: usize,
}

/// 바깥(앱)이 주는 입력과 저장 장치
pub trait Host {
    fn poll(&mut self, t: &BspToken) -> Polled;
    fn storage(&mut self) -> Option<&mut io_boot::Storage>;
}

const HID_F10: u8 = 0x43;
const HID_F11: u8 = 0x44;
const HID_F12: u8 = 0x45;

/// 0 으로 채운 새 영역을 `T` 자리로 (돌려주지 않음)
fn zeroed<T>(t: &BspToken) -> Option<&'static mut MaybeUninit<T>> {
    let mem = hal::uefi::alloc_pages(t, core::mem::size_of::<T>(), false)?;
    // SAFETY: 4 KiB 정렬·크기 충분·0 으로 채운 새 영역
    Some(unsafe { &mut *mem.as_mut_ptr().cast::<MaybeUninit<T>>() })
}

/// VDP-UNIT 표시가 켜져 있으면 카드 화면, 아니면 본체(MC6847)
fn compose(font: &Font, spc: &Spc1000, fb: &mut [u32]) {
    match spc.hw.vdp.as_deref() {
        Some(v) if v.reg[1] & 0x40 != 0 => {
            fb.fill(tms9918::PALETTE[usize::from(v.backdrop())]);
            let (bx, by) = ((mc6847::W - tms9918::W) / 2, (mc6847::H - tms9918::H) / 2);
            for y in 0..tms9918::H {
                let dst = &mut fb[(by + y) * mc6847::W + bx..][..tms9918::W];
                for (d, &c) in dst.iter_mut().zip(&v.fb[y * tms9918::W..][..tms9918::W]) {
                    *d = tms9918::PALETTE[usize::from(c & 15)];
                }
            }
        }
        _ => mc6847::render(font, &spc.hw.vram, spc.hw.gmode, fb),
    }
}

/// 떠 있는 창
#[derive(Clone, Copy, PartialEq, Eq)]
enum Window {
    None,
    Menu,
    Pick(Kind),
    About,
}

pub fn run(t: &BspToken, tsc_hz: u64, f: &mut Files, audio: Option<hal::hda::Hda>, host: &mut dyn Host) -> Option<hal::hda::Hda> {
    let (Some(slot), Some(media), Some(mut fs)) = (zeroed::<Spc1000>(t), Media::new(t), Fs::new(t, tsc_hz)) else { return audio };
    let spc = Spc1000::init_in(slot);
    if !spc.load_rom(f.rom) {
        say(t, format_args!("ROM size must be 32768"));
        return audio;
    }
    if let Some(rom) = f.fdd_rom
        && let Some(slot) = zeroed::<Fdd>(t)
    {
        let fdd = Fdd::init_in(slot);
        if fdd.load_rom(rom) {
            spc.attach_fdd(fdd);
        }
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
    // 시작 때 넣어 두는 것
    media.load_default(t, &mut fs, host.storage(), spc);
    let Some(mut screen) = Screen::new(t) else { return audio };
    let (Some(fb), Some(prev)) = (hal::uefi::alloc_u32(t, mc6847::W * mc6847::H, false), hal::uefi::alloc_u32(t, mc6847::W * mc6847::H, false)) else { return audio };
    let mut sound = audio.map(|h| Sound { h, wp: 0 });

    let mut menu = ui::MenuBar::new();
    let mut picker = ui::Picker::new();
    let mut about = ui::About::new();
    let mut window = Window::None;
    let (mut paused, mut volume, mut redraw, mut quit) = (false, 100u8, true, false);

    let period = tsc_hz * 66817 / u64::from(CPU_HZ);
    let mut next = hal::time::tsc() + period;
    let (mut late, mut mark, mut since) = (0u32, hal::time::tsc(), 0u32);
    say(t, format_args!("SPC-1000 running. hold B for BASIC; F10 = menu, F11 = reset, F12 = power off"));
    while !quit {
        let input = host.poll(t);
        for &u in &input.pressed[..input.n] {
            let mut action = None;
            if u == HID_F12 {
                action = Some(ui::Action::PowerOff);
            } else if u == HID_F11 {
                action = Some(ui::Action::Reset);
            } else if u == HID_F10 {
                window = match window {
                    Window::None if f.ui.is_some() => {
                        menu.show(&media.menu_state(spc, paused, volume));
                        Window::Menu
                    }
                    _ => Window::None,
                };
                redraw = true;
            } else if let Some(k) = ui::Key::from_hid(u) {
                redraw = true;
                match window {
                    Window::None => redraw = false,
                    Window::Menu => match menu.key(k, &media.menu_state(spc, paused, volume)) {
                        ui::MenuEvent::Action(a) => action = Some(a),
                        ui::MenuEvent::Closed => window = Window::None,
                        ui::MenuEvent::None => {}
                    },
                    Window::About => {
                        if about.key(k) {
                            window = Window::None;
                        }
                    }
                    Window::Pick(kind) => {
                        if media.pick_key(t, &mut fs, host.storage(), spc, &mut picker, kind, k) {
                            window = Window::None;
                        }
                    }
                }
            }
            let Some(a) = action else { continue };
            redraw = true;
            // 체크·음량은 메뉴를 열어 둔 채, 나머지는 닫음
            if !matches!(a, ui::Action::Pause | ui::Action::VdpUnit | ui::Action::Volume(_)) {
                menu.close();
                window = Window::None;
            }
            match a {
                ui::Action::PowerOff => quit = true,
                ui::Action::Reset => {
                    spc.reset();
                    paused = false;
                    mark = hal::time::tsc();
                    since = 0;
                }
                ui::Action::Pause => paused = !paused,
                ui::Action::VdpUnit => match spc.hw.vdp.take() {
                    Some(v) => card = Some(v),
                    None => {
                        if let Some(v) = card.take() {
                            spc.attach_vdp(v);
                        }
                    }
                },
                ui::Action::Volume(v) => volume = v,
                ui::Action::About => {
                    about = ui::About::new();
                    window = Window::About;
                }
                ui::Action::TapeInsert | ui::Action::DiskInsert(_) => {
                    let kind = match a {
                        ui::Action::DiskInsert(d) => Kind::Disk(usize::from(d & 1)),
                        _ => Kind::Tape,
                    };
                    media.open_folder(t, &mut fs, host.storage(), kind);
                    picker.reset();
                    window = Window::Pick(kind);
                }
                ui::Action::TapeRewind => media.rewind(spc),
                ui::Action::TapeEject => media.eject_tape(spc),
                ui::Action::DiskEject(d) => media.eject_disk(t, &mut fs, host.storage(), spc, usize::from(d & 1)),
            }
        }
        if quit {
            break;
        }

        // 메뉴가 떠 있거나 일시정지면 기계를 멈춤
        let run = window == Window::None && !paused;
        if run {
            spc.hw.kbd = input.keys.0;
            spc.run_frame();
            if let Some(s) = sound.as_mut() {
                s.push(&spc.hw.psg.buf[..spc.hw.psg.buf_n], volume);
            }
            media.save_tick(t, &mut fs, host.storage(), spc);
            since += 1;
        }
        compose(&font, spc, fb);
        if redraw {
            screen.clear();
            screen.draw(fb);
            if let Some(fonts) = f.ui.as_ref() {
                let mut c = screen.canvas();
                match window {
                    Window::None => {}
                    Window::Menu => {
                        menu.draw(&mut c, fonts, &media.menu_state(spc, paused, volume));
                    }
                    Window::About => {
                        about.draw(&mut c, fonts, env!("CARGO_PKG_VERSION"), ui::ABOUT_TEXT);
                    }
                    Window::Pick(kind) => media.draw_picker(&mut c, fonts, &mut picker, kind),
                }
            }
            screen.present(t, false);
            prev.copy_from_slice(fb);
            redraw = false;
            if let Some(s) = sound.as_mut()
                && !run
            {
                s.mute();
            }
        } else if run && fb != prev {
            screen.draw(fb);
            screen.present(t, true);
            prev.copy_from_slice(fb);
        }
        if since == 300 {
            let now = hal::time::tsc();
            bootlog::serial(format_args!("frames 300 ({} ms per 300, late {late}) pc {:04X}", (now - mark) * 1000 / tsc_hz, spc.cpu.pc));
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
        while hal::time::tsc() < next {
            hal::uefi::stall(t, 100);
        }
        next += period;
        if !run {
            mark = hal::time::tsc();
            since = 0;
        }
    }
    media.flush(t, &mut fs, host.storage(), spc);
    sound.map(|s| s.h)
}
