//! SPC-1000 실행: ROM 읽기, 프레임 고리(입력 → 기계 → 화면 → 소리 → 시간 맞춤).

use core::mem::MaybeUninit;

use chips::mc6847::{self, Font};
use chips::tms9918::{self, Tms9918};
use hal::BspToken;
use hal::uefi::file::BootVolume;
use hal::uefi::gop::{Gop, ModeNow};
use spc_core::{CPU_HZ, Fdd, Spc1000};

use crate::bootlog::{self, say};

/// USB 를 넘겨받기 전에 펌웨어 길로 읽어 두는 것
pub struct Files {
    rom: &'static [u8],
    font: Option<&'static [u8]>,
    tape: Option<&'static [u8]>,
    /// 디스크 카드 펌웨어와 드라이브 A 이미지 (D88 이면 참)
    fdd_rom: Option<&'static [u8]>,
    disk: Option<(&'static mut [u8], bool)>,
}

fn read(t: &BspToken, v: &BootVolume, path: &str) -> Option<&'static [u8]> {
    read_mut(t, v, path).map(|d| &*d)
}

fn read_mut(t: &BspToken, v: &BootVolume, path: &str) -> Option<&'static mut [u8]> {
    let size = usize::try_from(v.size(t, path)?).ok()?;
    if size == 0 || size > 4 << 20 {
        return None;
    }
    let buf = hal::uefi::alloc_pages(t, size, false)?;
    let n = v.read(t, path, buf).ok()?;
    Some(&mut buf[..n])
}

pub fn read_files(t: &BspToken, v: &BootVolume) -> Option<Files> {
    let Some(rom) = read(t, v, "Machines\\SPC-1000\\spcall.rom") else {
        say(t, format_args!("SPC-1000 ROM not found: \\Machines\\SPC-1000\\spcall.rom"));
        return None;
    };
    let font = read(t, v, "Machines\\SPC-1000\\MC6847.ROM");
    let tape = read(t, v, "TAPE.CAS").or_else(|| read(t, v, "TAPE.TAP"));
    let fdd_rom = read(t, v, "Machines\\SPC-1000\\sd725a.bin");
    let disk = read_mut(t, v, "DISK.DSK").map(|d| (d, false)).or_else(|| read_mut(t, v, "DISK.D88").map(|d| (d, true)));
    say(t, format_args!("rom {} bytes, font {}, tape {}, disk card {}, disk {}", rom.len(), font.is_some(), tape.map_or(0, <[u8]>::len), fdd_rom.is_some(), disk.as_ref().map_or(0, |d| d.0.len())));
    Some(Files { rom, font, tape, fdd_rom, disk })
}

/// 320x240 그림을 화면 가운데 정수배로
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
        back.fill(0);
        let scale = (mode.w as usize / mc6847::W).min(mode.h as usize / mc6847::H).max(1);
        if (mode.w as usize) < mc6847::W * scale || (mode.h as usize) < mc6847::H * scale {
            return None;
        }
        let x = (mode.w as usize - mc6847::W * scale) / 2;
        let y = (mode.h as usize - mc6847::H * scale) / 2;
        // 화면 전체를 한 번 지움
        gop.blt(t, back, mode.w, (0, 0, mode.w, mode.h));
        Some(Self { gop, mode, back, scale, x, y })
    }

    fn show(&mut self, t: &BspToken, fb: &[u32]) {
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
        let r = (self.x as u32, self.y as u32, (self.x + mc6847::W * s) as u32, (self.y + mc6847::H * s) as u32);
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
    fn push(&mut self, samples: &[i16]) {
        let play = self.h.raw_pos() as usize / 4 % RING;
        let lead = (self.wp + RING - play) % RING;
        if !(400..=4800).contains(&lead) {
            self.wp = (play + 2400) % RING;
        }
        let first = self.wp;
        let ring = self.h.ring();
        for &v in samples {
            // openMSX 와 같은 크기 (C 판 spcbridge)
            let v = (i32::from(v) * 1196 / 1000).clamp(-32768, 32767) as i16;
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
}

/// 바깥(앱)이 주는 입력: 키 행렬과 F11(리셋)·F12(끄기)
pub trait Host {
    fn poll(&mut self, t: &BspToken, frame: u64) -> (crate::keys::Matrix, u8);
}

/// 0 으로 채운 새 영역을 `T` 자리로 (돌려주지 않음)
fn zeroed<T>(t: &BspToken) -> Option<&'static mut MaybeUninit<T>> {
    let mem = hal::uefi::alloc_pages(t, core::mem::size_of::<T>(), false)?;
    // SAFETY: 4 KiB 정렬·크기 충분·0 으로 채운 새 영역
    Some(unsafe { &mut *mem.as_mut_ptr().cast::<MaybeUninit<T>>() })
}

/// 디스크 카드(펌웨어가 있을 때)와 VDP-UNIT 을 꽂음
fn attach(t: &BspToken, spc: &mut Spc1000, f: &mut Files) {
    if let Some(rom) = f.fdd_rom
        && let Some(slot) = zeroed::<Fdd>(t)
    {
        let fdd = Fdd::init_in(slot);
        if fdd.load_rom(rom) {
            spc.attach_fdd(fdd);
        }
    }
    if let Some(v) = zeroed::<Tms9918>(t) {
        // SAFETY: Tms9918 은 모든 칸이 0 이 올바른 값
        spc.attach_vdp(unsafe { v.assume_init_mut() });
    }
    spc.reset();
    if let (Some((data, d88)), Some(fdd)) = (f.disk.take(), spc.hw.fdd.as_deref_mut()) {
        let ok = if d88 { fdd.insert_d88(0, data) } else { fdd.insert(0, Some(data), false) };
        if !ok {
            say(t, format_args!("disk image not recognised"));
        }
    }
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

pub fn run(t: &BspToken, tsc_hz: u64, f: &mut Files, audio: Option<hal::hda::Hda>, host: &mut dyn Host) -> Option<hal::hda::Hda> {
    let Some(mem) = hal::uefi::alloc_pages(t, core::mem::size_of::<Spc1000>(), false) else { return audio };
    // SAFETY: 4 KiB 정렬·크기 충분한 새 영역, 돌려주지 않음
    let slot = unsafe { &mut *mem.as_mut_ptr().cast::<MaybeUninit<Spc1000>>() };
    let spc = Spc1000::init_in(slot);
    if !spc.load_rom(f.rom) {
        say(t, format_args!("ROM size must be 32768"));
        return audio;
    }
    attach(t, spc, f);
    let mut font = Font::new();
    if let Some(d) = f.font {
        font.load(d);
    }
    if let Some(tp) = f.tape {
        spc.hw.tape.insert(tp);
    }
    let Some(mut screen) = Screen::new(t) else { return audio };
    let (Some(fb), Some(prev)) = (hal::uefi::alloc_u32(t, mc6847::W * mc6847::H, false), hal::uefi::alloc_u32(t, mc6847::W * mc6847::H, false)) else { return audio };
    let mut sound = audio.map(|h| Sound { h, wp: 0 });
    let period = tsc_hz * 66817 / u64::from(CPU_HZ);
    let mut next = hal::time::tsc() + period;
    let (mut late, mut mark) = (0u32, hal::time::tsc());
    say(t, format_args!("SPC-1000 running. hold B for BASIC; F11 = reset, F12 = power off"));
    loop {
        let (keys, special) = host.poll(t, spc.frame_count);
        if special == crate::keys::F12 {
            break;
        }
        if special == crate::keys::F11 {
            spc.reset();
            mark = hal::time::tsc();
            next = mark + period;
        }
        spc.hw.kbd = keys.0;
        spc.run_frame();
        if let Some(s) = sound.as_mut() {
            s.push(&spc.hw.psg.buf[..spc.hw.psg.buf_n]);
        }
        compose(&font, spc, fb);
        if spc.frame_count == 1 || fb != prev {
            screen.show(t, fb);
            prev.copy_from_slice(fb);
        }
        if spc.frame_count % 300 == 0 {
            let now = hal::time::tsc();
            bootlog::serial(format_args!("frames {} ({} ms per 300, late {late}) pc {:04X}", spc.frame_count, (now - mark) * 1000 / tsc_hz, spc.cpu.pc));
            mark = now;
        }
        let now = hal::time::tsc();
        if now > next + 5 * period {
            next = now;
            late += 1;
        }
        while hal::time::tsc() < next {
            hal::uefi::stall(t, 100);
        }
        next += period;
    }
    sound.map(|s| s.h)
}
