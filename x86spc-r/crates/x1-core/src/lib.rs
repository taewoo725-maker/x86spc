//! 샤프 X1 / X1 turbo. C 판 `x86spc1000/src/x1.c`·`x1vid.c`·`x1bridge.c` 를 옮김 (정답지). 근거는 MAME x1.cpp 와 IPL ROM 분석.
//!
//! Z80A 4 MHz, RAM 64 KB, IPL ROM 4/32 KB, AY-3-8910, MB8877(D88), 데이터 레코더, 보조 CPU(명령 응답 흉내).
//! turbo: 확장 RAM 15 뱅크, 한자 ROM, Z80 DMA, SASI 하드디스크, FM 보드(YM2151 [`opm`] + 둘째 CTC).
#![cfg_attr(not(test), no_std)]

use chips::psg::Psg;
use chips::z80::Z80;

pub mod fdc;
mod hw;
pub mod keys;
pub mod opm;
pub mod sasi;
pub mod tape;
pub mod video;

pub use fdc::{RAW2D_D88_MAX, d88_is_2hd, is_d88, raw2d_to_d88};
pub use hw::Hw;
pub use sasi::HdIo;
pub use tape::wav_to_tap;
pub use video::{HEIGHT, WIDTH};

pub const CPU_HZ: u32 = 4_000_000;
/// [`X1::run_frame`] 한 번의 T-state (60 Hz, 소리 800 표본). CRTC 한 바퀴(약 62 Hz)와는 따로.
pub const FRAME_CYCLES: u32 = 66_667;
/// FM 표본 칸 (62.5 kHz, 한 프레임에 약 1050개)
const FM_BUF: usize = 2048;

const ROM_IPL: u32 = 1;
const ROM_ANK8: u32 = 2;
pub(crate) const ROM_ANK16: u32 = 4;
pub(crate) const ROM_IPL32: u32 = 8;
pub(crate) const ROM_KANJI: u32 = 0xF00;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    X1,
    X1Turbo,
}

/// ROM 파일 (C 판의 파일 이름)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rom {
    /// ipl.rom (4096 또는 32768 바이트)
    Ipl,
    /// ank8.rom (2048)
    Ank8,
    /// ank16.rom (4096)
    Ank16,
    /// kanji1.rom ~ kanji4.rom (각 32768, turbo). 값 = 1~4
    Kanji(u8),
}

/// 게임패드 → 키 입력
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PadKeys {
    #[default]
    Off,
    /// 방향키 + Space·Enter
    Cursor,
    /// 숫자패드 8 2 4 6 + Space·Enter
    Numpad,
}

/// 장치 상태 (화면 표시용)
#[derive(Debug, Clone, Copy, Default)]
pub struct Status {
    /// 올라온 IPL 크기 (4·32, 0 = 없음)
    pub ipl_kb: u8,
    pub ank8: bool,
    pub ank16: bool,
    /// 올라온 한자 ROM 개수
    pub kanji: u8,
    pub rom_at_0000: bool,
    /// turbo 확장 뱅크 (0 = 안 씀)
    pub ex_bank: u8,
    pub cols: u8,
    pub lines: u16,
    /// 4 KB IPL 인데 0x1000 위의 ROM 을 읽음 (32 KB ipl.rom 필요)
    pub ipl_miss: bool,
}

pub struct X1 {
    pub cpu: Z80,
    pub hw: Hw,
    /// 마지막 [`X1::run_frame`] 의 소리 (48 kHz 스테레오): `audio_l[..audio_n]`
    pub audio_l: [i16; chips::psg::FRAME_MAX],
    pub audio_r: [i16; chips::psg::FRAME_MAX],
    pub audio_n: usize,
    /// 음량 0~200 (100 = 보통)
    pub psg_vol: u8,
    pub fm_vol: u8,
    /// 좌우 -100~100
    pub psg_pan: i8,
    pub fm_pan: i8,
    /// 지난 프레임의 최대 진폭 (계기)
    pub psg_peak: u16,
    pub fm_peak: u16,
    /// 가상 키 매트릭스 (눌림 = 0)
    kbd: [u8; keys::ROWS],
    caps: keys::Caps,
    scanned: keys::Scan,
    /// 게임패드 1·2 (눌림 = 1: 0 위 1 아래 2 왼쪽 3 오른쪽 4 A 5 B)
    pad: [u8; 2],
    pub pad_keys: PadKeys,
    nmi: bool,
}

fn bcd(v: u32) -> u8 {
    (((v / 10) << 4) | (v % 10)) as u8
}

impl X1 {
    /// 1 MB 가 넘으므로(RAM·확장 RAM·한자 ROM) 앱은 이 크기의 메모리를 잡아 만든다. 스택에 두지 말 것.
    pub fn init_in(slot: &mut core::mem::MaybeUninit<Self>, model: Model) -> &mut Self {
        use core::ptr::addr_of_mut;
        let p = slot.as_mut_ptr();
        // SAFETY: 모든 칸은 0 이 올바른 값이거나(배열·정수·bool) 바로 아래에서 다시 쓴다(열거형·Option·cpu·psg·tape·opm).
        let s = unsafe {
            core::ptr::write_bytes(p.cast::<u8>(), 0, core::mem::size_of::<Self>());
            addr_of_mut!((*p).cpu).write(Z80::new());
            addr_of_mut!((*p).hw.model).write(model);
            addr_of_mut!((*p).hw.psg).write(Psg::new());
            addr_of_mut!((*p).hw.cart).write(None);
            addr_of_mut!((*p).hw.tape).write(tape::Cassette::empty());
            for d in 0..4 {
                addr_of_mut!((*p).hw.fdc.drive[d]).write(fdc::Drive::default());
                addr_of_mut!((*p).hw.sasi.mem[d]).write(None);
            }
            addr_of_mut!((*p).hw.sasi.io).write(None);
            addr_of_mut!((*p).pad_keys).write(PadKeys::Off);
            &mut *p
        };
        s.psg_vol = 100;
        s.fm_vol = 100;
        s.hw.fm_present = true;
        // DIP: 인터레이스 켬, 자동 부팅 장치 = 5" 2D
        s.hw.dip = 0x01;
        s.hw.ipl.fill(0xFF);
        s.cpu.cycles = 0;
        s.set_time(2026, 1, 1, 4, 12, 0, 0);
        s.reset();
        s
    }

    pub fn model(&self) -> Model {
        self.hw.model
    }

    pub fn load_rom(&mut self, which: Rom, d: &[u8]) -> bool {
        let h = &mut self.hw;
        match which {
            Rom::Ipl if d.len() == 0x1000 || d.len() == 0x8000 => {
                h.ipl.fill(0xFF);
                h.ipl[..d.len()].copy_from_slice(d);
                h.roms_loaded = (h.roms_loaded & !ROM_IPL32) | ROM_IPL | if d.len() == 0x8000 { ROM_IPL32 } else { 0 };
            }
            Rom::Ank8 if d.len() == h.ank8.len() => {
                h.ank8.copy_from_slice(d);
                h.roms_loaded |= ROM_ANK8;
            }
            Rom::Ank16 if d.len() == h.ank16.len() => {
                h.ank16.copy_from_slice(d);
                h.roms_loaded |= ROM_ANK16;
            }
            Rom::Kanji(n @ 1..=4) if d.len() == 0x8000 => {
                // MAME 과 같은 풀기: kanji4·kanji2 = 앞 2048자의 왼·오른쪽, kanji3·kanji1 = 뒤 2048자
                let right = usize::from(n == 1 || n == 2);
                let second = usize::from(n == 1 || n == 3);
                for (g, rows) in d.chunks_exact(16).enumerate() {
                    let at = (second * 2048 + g) * 32 + right * 16;
                    h.kanji[at..at + 16].copy_from_slice(rows);
                }
                h.roms_loaded |= 0x100 << (n - 1);
            }
            _ => return false,
        }
        true
    }

    /// 전원을 다시 켠 것처럼. ROM·시계·DIP·꽂은 매체·확장 RAM 은 그대로
    pub fn reset(&mut self) {
        let h = &mut self.hw;
        h.ram.fill(0);
        h.avram.fill(0);
        h.tvram.fill(0);
        h.kvram.fill(0);
        for bank in &mut h.gram {
            for plane in bank {
                plane.fill(0);
            }
        }
        for plane in &mut h.pcg {
            plane.fill(0);
        }
        h.ram_bank = 0;
        h.ex_io = false;
        h.ex_bank = 0x10;
        h.crtc = [0; 32];
        h.crtc_idx = 0;
        h.pal = [0; 3];
        h.pri = 0;
        h.scrn = 0;
        h.ppi_ctrl = 0;
        h.io_sys = 0;
        h.io_switch = 0;
        h.hres320 = 0;
        h.ppi_a = 0;
        h.psg_sel = 0;
        h.psg_reg = [0; 16];
        h.sub_cmd = 0;
        h.sub_val = [0; 6];
        h.sub_len = 0;
        h.sub_ptr = 0;
        h.sub_obf = 0x20;
        h.sub_ki = 0;
        h.key_vec = 0;
        h.key_code = 0;
        h.key_mod = 0;
        h.gamekey = [0; 3];
        h.tape.cmd = 0;
        h.tape.test = false;
        h.tape.motor = false;
        h.tape.input = false;
        h.tape.acc = 0;
        h.dma = Default::default();
        h.ctc = Default::default();
        h.ctc_vec = 0;
        h.ctcy_vec = 0;
        h.irq_pend = 0;
        h.irq_cur = -1;
        h.fm_on = false;
        h.fm_n = 0;
        h.fdc.reset();
        h.sasi.free();
        h.frame_count = 0;
        h.frame_pos = 0;
        h.timing_update();
        self.reset_cpu();
        let h = &mut self.hw;
        h.psg.reset(self.cpu.cycles);
        h.psg.set_clock(CPU_HZ);
        self.kbd = [0xFF; keys::ROWS];
        self.scanned = keys::Scan::default();
        self.audio_n = 0;
    }

    fn reset_cpu(&mut self) {
        self.cpu.reset();
        self.cpu.int_hold = true;
        self.cpu.int_vec = 0xFF;
        self.nmi = false;
    }

    /// 앞면 패널 NMI 리셋: Z80 NMI → 0066h (RAM·장치 그대로)
    pub fn nmi_reset(&mut self) {
        self.nmi = true;
    }

    /// IPL 리셋: CPU 만 리셋하고 IPL ROM 을 다시 보이게 (RAM·화면·장치 그대로)
    pub fn ipl_reset(&mut self) {
        self.reset_cpu();
        self.hw.ram_bank = 0;
        self.hw.ex_bank = 0x10;
        self.hw.irq_pend = 0;
        self.hw.irq_cur = -1;
    }

    fn accept_nmi(&mut self) -> u32 {
        use chips::z80::Bus;
        let c = &mut self.cpu;
        self.hw.now = c.cycles;
        c.halted = false;
        c.ei_delay = false;
        c.q_prev = c.q;
        c.q = 0;
        c.iff2 = c.iff1;
        c.iff1 = false;
        c.r = (c.r & 0x80) | (c.r.wrapping_add(1) & 0x7F);
        let [lo, hi] = c.pc.to_le_bytes();
        c.sp = c.sp.wrapping_sub(1);
        self.hw.write(c.sp, hi);
        c.sp = c.sp.wrapping_sub(1);
        self.hw.write(c.sp, lo);
        c.pc = 0x0066;
        c.wz = 0x0066;
        c.cycles += 11;
        11
    }

    /// Z80 IM 2 데이지 체인
    fn irq_update(&mut self) {
        let h = &mut self.hw;
        if h.irq_cur >= 0 && !self.cpu.int_line {
            // 수락됨: 그 원의 요청을 지움
            h.irq_pend &= !(1 << h.irq_cur);
            h.irq_cur = -1;
        }
        // 이 모듈이 올린 요청이 아님
        if self.cpu.int_line && h.irq_cur < 0 {
            return;
        }
        // 수락 전에 요청이 사라짐
        if self.cpu.int_line && h.irq_pend == 0 {
            self.cpu.int_line = false;
            h.irq_cur = -1;
            return;
        }
        // 아직 수락 전이면 다시 계산 (벡터·우선순위가 그 사이 바뀔 수 있음)
        if let Some((src, vec)) = h.irq_next() {
            self.cpu.int_vec = vec;
            self.cpu.int_line = true;
            h.irq_cur = src;
        }
    }

    /// 명령 1개 + 장치 진행. 걸린 T-state
    pub fn step(&mut self) -> u32 {
        let c = if core::mem::take(&mut self.nmi) { self.accept_nmi() } else { self.cpu.step(&mut self.hw) };
        let h = &mut self.hw;
        h.frame_pos += c;
        h.ctc_advance(c);
        if h.fm_on {
            h.fm_advance(c);
        }
        h.tape.advance(c, h.io_sys & 1 != 0);
        // 테이프 읽는 소리 (SPC 처럼 재생 신호를 PSG 클릭으로)
        let click = h.tape.motor && h.tape.input;
        if click != h.psg.click {
            h.psg.sync(self.cpu.cycles);
            h.psg.click = click;
        }
        if h.dma.enabled {
            h.now = self.cpu.cycles;
            h.dma_run();
        }
        if h.frame_pos >= h.frame_len {
            h.frame_pos -= h.frame_len;
            h.frame_count += 1;
        }
        self.irq_update();
        c
    }

    pub fn run_cycles(&mut self, cycles: u32) {
        let end = self.cpu.cycles + u64::from(cycles);
        while self.cpu.cycles < end {
            self.step();
        }
    }

    /// 1/60 초: 키 매트릭스·패드를 넣고 [`FRAME_CYCLES`] 만큼 돌린 뒤 소리를 만든다
    pub fn run_frame(&mut self) {
        self.apply_input();
        self.hw.psg.buf_n = 0;
        self.run_cycles(FRAME_CYCLES);
        self.hw.psg.sync(self.cpu.cycles);
        self.mix();
        if self.hw.tape.dirty {
            self.hw.tape.update_header();
        }
    }

    fn apply_input(&mut self) {
        let mut kbd = self.kbd;
        let pad = self.pad[0] | self.pad[1];
        if self.pad_keys != PadKeys::Off && pad != 0 {
            let dirs: [(usize, u8); 4] =
                if self.pad_keys == PadKeys::Numpad { [(10, 4), (10, 3), (10, 6), (10, 1)] } else { [(3, 1), (4, 1), (2, 1), (1, 1)] };
            for (d, &(row, bit)) in dirs.iter().enumerate() {
                if pad & (1 << d) != 0 {
                    kbd[row] &= !(1 << bit);
                }
            }
            if pad & 16 != 0 {
                kbd[1] &= !(1 << 2);
            }
            if pad & 32 != 0 {
                kbd[1] &= !(1 << 3);
            }
        }
        let s = keys::scan(&kbd, &mut self.caps);
        if s.mods != self.scanned.mods {
            self.set_mods(s.mods);
        }
        if s.code != self.scanned.code {
            if self.scanned.code != 0 {
                self.key_code(self.scanned.code, false);
            }
            if s.code != 0 {
                self.key_code(s.code, true);
            }
        }
        self.scanned = s;
        self.hw.gamekey = s.gamekey;
        // 패드 → PSG 포트: 4 → 단추1(bit5), 5 → 단추2(bit6)
        for p in 0..2 {
            self.hw.joy[p] = (self.pad[p] & 0x0F) | ((self.pad[p] & 0x30) << 1);
        }
    }

    fn mix(&mut self) {
        let n = self.hw.psg.buf_n.min(self.audio_l.len());
        let pan = |p: i8| {
            let p = i32::from(p).clamp(-100, 100);
            (256 * (100 - p.max(0)) / 100, 256 * (100 + p.min(0)) / 100)
        };
        let clip = |v: i32| v.clamp(-32768, 32767) as i16;
        let (gl, gr) = pan(self.psg_pan);
        let (fl, fr) = pan(self.fm_pan);
        let vol = i32::from(self.psg_vol.min(200));
        // FM 100 = 0.5 배 (여러 채널이면 ±32768 까지 가서 2 배로 하면 잘림)
        let fm_gain = 256 * i32::from(self.fm_vol.min(200)) / 200;
        let h = &mut self.hw;
        let m = if h.fm_on { h.fm_n } else { 0 };
        let (mut peak, mut fm_peak) = (0u32, 0u32);
        for j in 0..n {
            let v = i32::from(h.psg.buf[j]) * vol / 100 * 1196 / 1000;
            peak = peak.max(v.unsigned_abs());
            let (mut l, mut r) = ((v * gl) >> 8, (v * gr) >> 8);
            if m > 0 {
                // 62.5 kHz → 48 kHz: 구간 평균
                let a = (j * m / n).min(m - 1);
                let b = ((j + 1) * m / n).max(a + 1).min(m);
                let cnt = (b - a) as i64;
                let sum = |s: &[i32]| s[a..b].iter().map(|&v| i64::from(v)).sum::<i64>();
                let x = (sum(&h.fm_l) / cnt * i64::from(fm_gain) / 256) as i32;
                let y = (sum(&h.fm_r) / cnt * i64::from(fm_gain) / 256) as i32;
                let (x, y) = ((x * fl) >> 8, (y * fr) >> 8);
                fm_peak = fm_peak.max(x.unsigned_abs()).max(y.unsigned_abs());
                l += x;
                r += y;
            }
            self.audio_l[j] = clip(l);
            self.audio_r[j] = clip(r);
        }
        h.fm_n = 0;
        self.audio_n = n;
        self.psg_peak = peak.min(65535) as u16;
        self.fm_peak = fm_peak.min(65535) as u16;
    }

    // ------------------------------------------------ 입력
    /// 가상 키 매트릭스 ([`keys`]). [`X1::run_frame`] 이 X1 키 코드로 바꿔 넣는다. 눌렀다 뗀 키는 적어도 한 프레임 눌러 둘 것
    pub fn key(&mut self, row: usize, bit: u32, down: bool) {
        if row >= keys::ROWS || bit > 7 {
            return;
        }
        if down {
            self.kbd[row] &= !(1 << bit);
        } else {
            self.kbd[row] |= 1 << bit;
        }
    }

    /// X1 키 코드를 바로 누름·뗌 (보조 CPU 에)
    pub fn key_code(&mut self, code: u16, down: bool) {
        if down {
            self.hw.key_code = code;
        } else if self.hw.key_code == code {
            self.hw.key_code = 0;
        } else {
            return;
        }
        self.hw.key_changed();
    }

    /// 보조키 (눌림 = 1: bit0 CTRL 1 SHIFT 2 KANA 3 CAPS 4 GRAPH)
    pub fn set_mods(&mut self, mods: u8) {
        if self.hw.key_mod != mods {
            self.hw.key_mod = mods;
            self.hw.key_changed();
        }
    }

    pub fn set_pad(&mut self, port: usize, pad: u8) {
        if let Some(p) = self.pad.get_mut(port) {
            *p = pad;
        }
    }

    /// 시계 (요일 0 = 일)
    #[allow(clippy::too_many_arguments)]
    pub fn set_time(&mut self, year: u32, mon: u32, day: u32, wday: u32, hour: u32, min: u32, sec: u32) {
        self.hw.rtc = [bcd(day), (((mon & 15) << 4) | (wday & 15)) as u8, bcd(year % 100), bcd(hour), bcd(min), bcd(sec)];
    }

    // ------------------------------------------------ 디스크 (드라이브 0~3)
    /// D88 이미지를 꽂음. 쓰면 같은 버퍼가 바뀐다. 머리의 쓰기 보호(0x1A = 0x10)는 `wp` 와 상관없이 지킴. 형식이 아니면 버퍼를 돌려줌
    pub fn insert_d88(&mut self, d: usize, data: &'static mut [u8], wp: bool) -> Result<(), &'static mut [u8]> {
        if d > 3 || !is_d88(data) {
            return Err(data);
        }
        let len = data.len();
        let wp = wp || data[0x1A] == 0x10;
        self.hw.fdc.drive[d] = fdc::Drive { data: Some(data), len, wp, dirty: false };
        self.hw.fdc.disk_changed(d);
        Ok(())
    }

    pub fn eject_disk(&mut self, d: usize) -> Option<&'static mut [u8]> {
        let drive = self.hw.fdc.drive.get_mut(d)?;
        let data = core::mem::take(drive).data;
        self.hw.fdc.disk_changed(d);
        data
    }

    pub fn fdd_busy(&self) -> bool {
        self.hw.fdc.busy(self.cpu.cycles)
    }

    // ------------------------------------------------ 테이프
    /// `buf[..len]` = .tap 파일, `buf` 전체가 녹음 용량. `len` 0 + `writable` = 빈 테이프.
    /// 8000 Hz 보다 높은 테이프는 버퍼 안에서 다시 만든다(길이가 줄 수 있음 — `hw.tape.image()`).
    pub fn insert_tape(&mut self, buf: &'static mut [u8], len: usize, writable: bool) -> Result<(), &'static mut [u8]> {
        self.hw.tape.insert(buf, len, writable)
    }

    pub fn eject_tape(&mut self) -> Option<&'static mut [u8]> {
        self.hw.tape.eject()
    }

    /// 레코더 단추: 1 정지, 2 재생, 3 빨리감기, 4 되감기 (소프트웨어의 E9 명령과 같음)
    pub fn tape_command(&mut self, cmd: u8) {
        self.hw.tape.command(cmd);
    }

    /// 테이프 소리가 나는 중 (계기)
    pub fn tape_sound(&self) -> bool {
        self.hw.tape.motor && self.hw.tape.input
    }

    /// 위치 (샘플 번호, 전체 = `hw.tape.bits()`)
    pub fn set_tape_pos(&mut self, sample: u64) {
        self.hw.tape.set_pos(sample);
    }

    /// 녹음해서 테이프가 바뀌었으면 참 (표시를 지움)
    pub fn take_tape_dirty(&mut self) -> bool {
        core::mem::take(&mut self.hw.tape.dirty)
    }

    // ------------------------------------------------ ROM 카드·하드디스크·FM
    pub fn insert_cart(&mut self, data: Option<&'static [u8]>) {
        self.hw.cart = data.filter(|d| !d.is_empty());
        self.hw.cart_idx = [0; 3];
    }

    /// turbo: 메모리 하드디스크 (평면 256바이트 섹터, 끝의 VHD 꼬리 512바이트는 뺌). VHD 는 고정 크기만 받음
    pub fn insert_hd(&mut self, d: usize, data: &'static mut [u8]) -> bool {
        if self.hw.model != Model::X1Turbo || d > 3 {
            return false;
        }
        let mut len = data.len();
        // 동적·차분 VHD(머리에 꼬리 사본)·VHDX 를 평면으로 쓰면 파일이 망가진다
        if data.starts_with(b"conectix") || data.starts_with(b"vhdxfile") {
            return false;
        }
        if len >= 512 && data[len - 512..].starts_with(b"conectix") {
            len -= 512;
            // 디스크 종류 (빅 엔디언): 2 = 고정
            if data[len + 60..len + 64] != 2u32.to_be_bytes() {
                return false;
            }
        }
        if len < 256 {
            return false;
        }
        self.hw.sasi.secs[d] = (len / 256) as u32;
        self.hw.sasi.mem[d] = Some(data);
        self.hw.sasi.free();
        true
    }

    pub fn eject_hd(&mut self, d: usize) {
        let h = &mut self.hw.sasi;
        (h.secs[d & 3], h.mem[d & 3], h.span[d & 3]) = (0, None, (0, 0));
        h.free();
    }

    /// 마지막으로 가져간 뒤 쓴 바이트 범위 (처음, 길이)
    pub fn hd_take_written(&mut self, d: usize) -> Option<(usize, usize)> {
        let (a, b) = core::mem::take(&mut self.hw.sasi.span[d & 3]);
        (a != b).then(|| (a as usize * 256, (b - a) as usize * 256))
    }

    pub fn hd_data(&self, d: usize) -> Option<&[u8]> {
        self.hw.sasi.mem[d & 3].as_deref()
    }

    /// 하드디스크 섹터를 읽고 쓴 횟수 (늘었으면 접근 중)
    pub fn hd_used(&self) -> u32 {
        self.hw.sasi.used
    }

    /// turbo: 파일에 바로 읽고 쓰는 하드디스크의 처리기 (한 번)
    pub fn set_hd_io(&mut self, io: &'static mut dyn HdIo) {
        self.hw.sasi.io = Some(io);
    }

    /// turbo: [`X1::set_hd_io`] 드라이브의 크기 (256바이트 섹터 수, 0 = 뺌)
    pub fn set_hd_size(&mut self, d: usize, secs: u32) -> bool {
        if self.hw.model != Model::X1Turbo || d > 3 {
            return false;
        }
        self.hw.sasi.secs[d] = secs;
        self.hw.sasi.mem[d] = None;
        self.hw.sasi.free();
        true
    }

    /// turbo FM 보드를 꽂음/뺌 (기본 꽂힘). 빼면 0700~0707 이 없는 장치처럼
    pub fn set_fm(&mut self, present: bool) {
        let h = &mut self.hw;
        h.fm_present = present;
        if present {
            return;
        }
        h.fm_on = false;
        h.fm_n = 0;
        h.fm_clk = 0;
        for c in &mut h.ctc[4..] {
            *c = Default::default();
        }
        h.ctcy_vec = 0;
        h.irq_pend &= !hw::IRQ_FM_CTC;
        if h.irq_cur >= 6 {
            h.irq_cur = -1;
            self.cpu.int_line = false;
        }
    }

    pub fn fm_present(&self) -> bool {
        self.hw.model == Model::X1Turbo && self.hw.fm_present
    }

    // ------------------------------------------------ 화면·상태
    /// 화면 한 줄 (y = 0~399), 0x00RRGGBB
    pub fn render_line(&self, y: usize, line: &mut [u32; WIDTH]) {
        video::render_line(&self.hw, y, line);
    }

    /// 640 x 400 전체. `fb` 가 작으면 들어가는 줄까지만
    pub fn render(&self, fb: &mut [u32]) {
        for (y, line) in fb.as_chunks_mut::<WIDTH>().0.iter_mut().take(HEIGHT).enumerate() {
            self.render_line(y, line);
        }
    }

    pub fn status(&self) -> Status {
        let h = &self.hw;
        let has = |m: u32| h.roms_loaded & m != 0;
        Status {
            ipl_kb: if has(ROM_IPL32) { 32 } else if has(ROM_IPL) { 4 } else { 0 },
            ank8: has(ROM_ANK8),
            ank16: has(ROM_ANK16),
            kanji: (h.roms_loaded & ROM_KANJI).count_ones() as u8,
            rom_at_0000: h.ram_bank == 0,
            ex_bank: if h.ex_bank & 0x10 == 0 { h.ex_bank & 15 } else { 0 },
            cols: h.crtc[1],
            lines: u16::from(h.crtc[6]) * (u16::from(h.crtc[9]) + 1),
            ipl_miss: h.ipl_miss,
        }
    }

    // ------------------------------------------------ 상태 저장
    /// ROM·꽂은 매체·확장 RAM 은 담지 않는다. FM 칩은 [`X1::visit_fm`] 이 뒤에 덧붙임
    fn visit(&mut self, v: &mut dyn chips::state::Visit) {
        self.cpu.state(v);
        let h = &mut self.hw;
        chips::items!(v; h.ram, h.avram, h.tvram, h.kvram, h.gram, h.pcg, h.ram_bank, h.cart_idx, h.ex_bank, h.kanji_latch, h.kanji_addr,
            h.kanji_eksel, h.dip, h.ex_io, h.crtc_idx, h.crtc, h.pal, h.pri, h.scrn, h.ppi_ctrl, h.io_sys, h.io_switch, h.hres320, h.ppi_a,
            h.psg_sel, h.psg_reg, h.joy, h.sub_cmd, h.sub_val, h.sub_len, h.sub_ptr, h.sub_obf, h.sub_ki, h.key_vec, h.key_mod, h.key_code,
            h.gamekey, h.rtc, h.tape.cmd, h.tape.test, h.tape.motor, h.tape.input, h.tape.pos, h.tape.acc, h.ctc_vec, h.ctcy_vec,
            h.irq_pend, h.irq_cur, h.frame_count, h.frame_pos, h.cpl256, h.frame_len, h.now);
        h.psg.state(v);
        h.dma.state(v);
        for c in &mut h.ctc {
            c.state(v);
        }
        h.fdc.state(v);
        h.sasi.state(v);
        h.crtc_idx &= 31;
        h.sub_len = h.sub_len.min(6);
        h.irq_cur = h.irq_cur.clamp(-1, 9);
        h.cpl256 = h.cpl256.max(256 * 100);
        h.frame_len = h.frame_len.max(1000);
    }

    /// turbo 의 FM(YM2151) 덩이. 본체 덩이 뒤에 덧붙이므로 이것이 없는 옛 파일도 읽는다 (둘째 CTC 는 본체 덩이에 있음)
    fn visit_fm(&mut self, v: &mut dyn chips::state::Visit) {
        let h = &mut self.hw;
        h.opm.state(v);
        chips::items!(v; h.fm_on, h.fm_clk);
        h.fm_clk %= 64;
        h.fm_on &= h.fm_present;
        h.fm_n = 0;
    }

    /// FM 덩이가 없는 상태 파일의 크기
    fn base_size(&mut self) -> usize {
        let mut c = Counter(0);
        self.visit(&mut c);
        16 + c.0 + 8
    }

    pub fn state_size(&mut self) -> usize {
        let mut c = Counter(0);
        if self.hw.model == Model::X1Turbo {
            self.visit_fm(&mut c);
        }
        self.base_size() + c.0
    }

    /// `out`(≥ [`X1::state_size`])에 상태를 씀. 쓴 바이트 수
    pub fn save_state(&mut self, out: &mut [u8]) -> Option<usize> {
        let size = self.state_size();
        let out = out.get_mut(..size)?;
        out[..8].copy_from_slice(STATE_MAGIC);
        out[8..12].copy_from_slice(&chips::state::VERSION.to_le_bytes());
        out[12..16].copy_from_slice(&(self.hw.model as u32).to_le_bytes());
        let mut w = Writer { b: &mut out[16..size - 8], at: 0 };
        self.visit(&mut w);
        if self.hw.model == Model::X1Turbo {
            self.visit_fm(&mut w);
        }
        let sum = checksum(&out[..size - 8]);
        out[size - 8..].copy_from_slice(&sum.to_le_bytes());
        Some(size)
    }

    /// 상태 파일의 기종 (머리가 틀리면 `None`)
    pub fn state_model(data: &[u8]) -> Option<Model> {
        if data.len() < 16 || &data[..8] != STATE_MAGIC || data[8..12] != chips::state::VERSION.to_le_bytes() {
            return None;
        }
        Some(if data[12] == 0 { Model::X1 } else { Model::X1Turbo })
    }

    /// 판·기종·크기·검사합이 모두 맞을 때만 불러온다 (아니면 아무것도 바꾸지 않음)
    pub fn load_state(&mut self, data: &[u8]) -> bool {
        if Self::state_model(data) != Some(self.hw.model) {
            return false;
        }
        // 옛 파일(FM 덩이 없음)도 받음
        let old = data.len() == self.base_size();
        if !old && data.len() != self.state_size() {
            return false;
        }
        let end = data.len() - 8;
        if data[end..] != checksum(&data[..end]).to_le_bytes() {
            return false;
        }
        let mut r = Reader { b: &data[16..end], at: 0 };
        self.visit(&mut r);
        if self.hw.model == Model::X1Turbo {
            if old {
                // FM 소리는 프로그램이 다시 쓸 때부터
                (self.hw.fm_on, self.hw.fm_clk, self.hw.fm_n) = (false, 0, 0);
                self.hw.opm.reset();
            } else {
                self.visit_fm(&mut r);
            }
        }
        self.hw.tape.pos = self.hw.tape.pos.min(self.hw.tape.bits());
        true
    }
}

const STATE_MAGIC: &[u8; 8] = b"X86X1ST\0";

/// FNV-1a 64
fn checksum(data: &[u8]) -> u64 {
    data.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3))
}

struct Counter(usize);
impl chips::state::Visit for Counter {
    fn bytes(&mut self, b: &mut [u8]) {
        self.0 += b.len();
    }
}
struct Writer<'a> {
    b: &'a mut [u8],
    at: usize,
}
impl chips::state::Visit for Writer<'_> {
    fn bytes(&mut self, b: &mut [u8]) {
        self.b[self.at..self.at + b.len()].copy_from_slice(b);
        self.at += b.len();
    }
}
struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}
impl chips::state::Visit for Reader<'_> {
    fn bytes(&mut self, b: &mut [u8]) {
        b.copy_from_slice(&self.b[self.at..self.at + b.len()]);
        self.at += b.len();
    }
}

#[cfg(test)]
mod tape_sound_tests {
    use super::*;

    /// 재생 중 1 인 테이프는 PSG 로 소리가 남
    #[test]
    fn playing_tape_is_audible() {
        let mut slot = Box::new_uninit();
        let m = X1::init_in(&mut slot, Model::X1);
        let buf: &'static mut [u8] = Box::leak(vec![0xFFu8; 4096].into_boxed_slice());
        buf[..0x28].fill(0);
        buf[..4].copy_from_slice(b"TAPE");
        buf[0x1C..0x20].copy_from_slice(&8000u32.to_le_bytes());
        assert!(m.insert_tape(buf, 4096, false).is_ok());
        m.run_frame();
        assert!(!m.tape_sound() && m.psg_peak == 0);
        m.tape_command(2);
        m.run_frame();
        assert!(m.tape_sound() && m.psg_peak > 0);
    }
}

#[cfg(test)]
mod fm_state_tests {
    use super::*;

    fn turbo() -> std::boxed::Box<X1> {
        let mut slot = std::boxed::Box::new_uninit();
        X1::init_in(&mut slot, Model::X1Turbo);
        // SAFETY: `init_in` 이 모든 칸을 채웠음
        unsafe { slot.assume_init() }
    }

    fn sound(x: &mut X1) -> std::vec::Vec<i32> {
        x.hw.fm_n = 0;
        x.hw.fm_advance(64 * 200);
        x.hw.fm_l[..x.hw.fm_n].to_vec()
    }

    #[test]
    fn fm_is_saved_and_old_files_still_load() {
        let mut x = turbo();
        x.hw.fm_on = true;
        x.hw.opm.reset();
        // 채널 0 을 소리 냄
        for (r, v) in [(0x20u8, 0xC7u8), (0x28, 0x4A), (0x40, 0x01), (0x60, 0x00), (0x80, 0x1F), (0xE0, 0x0F), (0x08, 0x78)] {
            x.hw.opm.write(0, r);
            x.hw.fm_advance(64 * 4);
            x.hw.opm.write(1, v);
            x.hw.fm_advance(64 * 4);
        }
        let mut a = std::vec![0u8; x.state_size()];
        x.save_state(&mut a).unwrap();
        let first = sound(&mut x);
        assert!(first.iter().any(|&s| s != 0), "FM 이 소리를 내지 않음");
        x.hw.opm.reset();
        assert!(x.load_state(&a));
        assert!(x.hw.fm_on);
        assert_eq!(sound(&mut x), first);

        // FM 덩이가 없는 옛 파일
        let base = x.base_size();
        assert!(base < a.len());
        let mut old = a[..base - 8].to_vec();
        old.extend_from_slice(&checksum(&old).to_le_bytes());
        assert!(x.load_state(&old));
        assert!(!x.hw.fm_on);
        // 크기가 어느 쪽도 아니면 거절
        assert!(!x.load_state(&a[..a.len() - 1]));
    }
}

#[cfg(test)]
mod media_tests {
    use super::*;

    fn machine(model: Model) -> std::boxed::Box<X1> {
        let mut slot = std::boxed::Box::new_uninit();
        X1::init_in(&mut slot, model);
        // SAFETY: `init_in` 이 모든 칸을 채웠음
        unsafe { slot.assume_init() }
    }

    fn disk() -> &'static mut [u8] {
        let mut out = std::vec![0u8; RAW2D_D88_MAX];
        let n = raw2d_to_d88(&[0u8; 4096], &mut out).unwrap();
        out.truncate(n);
        out.leak()
    }

    fn image(head: &[u8], kind: Option<u32>) -> &'static mut [u8] {
        let mut v = std::vec![0u8; 4096];
        v[..head.len()].copy_from_slice(head);
        if let Some(k) = kind {
            v[3584..3592].copy_from_slice(b"conectix");
            v[3644..3648].copy_from_slice(&k.to_be_bytes());
        }
        v.leak()
    }

    #[test]
    fn only_fixed_vhd_or_raw_hard_disk() {
        let mut x = machine(Model::X1Turbo);
        assert!(x.insert_hd(0, image(b"", None)));
        assert!(x.insert_hd(0, image(b"", Some(2))));
        assert_eq!(x.hw.sasi.secs[0], 14);
        x.eject_hd(0);
        for bad in [image(b"", Some(3)), image(b"conectix", Some(3)), image(b"", Some(4)), image(b"conectix", None), image(b"vhdxfile", None)] {
            assert!(!x.insert_hd(0, bad));
        }
        assert!(x.hd_data(0).is_none());
    }

    #[test]
    fn d88_header_write_protect() {
        let mut x = machine(Model::X1);
        let img = disk();
        img[0x1A] = 0x10;
        assert!(x.insert_d88(0, img, false).is_ok());
        assert!(x.hw.fdc.drive[0].wp);
        x.hw.fdc.write(0, 2, 1);
        x.hw.fdc.write(0, 0, 0xA0);
        assert_eq!(x.hw.fdc.read(0, 0), 0x40);
        assert!(x.insert_d88(0, disk(), false).is_ok());
        assert!(!x.hw.fdc.drive[0].wp);
    }

    #[test]
    fn disk_change_cancels_write() {
        for eject_only in [false, true] {
            let mut x = machine(Model::X1);
            assert!(x.insert_d88(0, disk(), false).is_ok());
            x.hw.fdc.write(0, 2, 1);
            x.hw.fdc.write(0, 0, 0xA0);
            for _ in 0..10 {
                x.hw.fdc.write(5000, 3, 0x5A);
            }
            if eject_only {
                x.eject_disk(0);
            }
            assert!(x.insert_d88(0, disk(), false).is_ok());
            for _ in 0..256 {
                x.hw.fdc.write(5000, 3, 0x5A);
            }
            assert!(!x.hw.fdc.drive[0].dirty);
            assert_eq!(x.hw.fdc.read(5000, 0), 0x10);
        }
    }

    #[test]
    fn reset_frees_the_sasi_bus() {
        let mut x = machine(Model::X1Turbo);
        assert!(x.insert_hd(0, image(b"", None)));
        // 선택해서 명령 단계
        x.hw.sasi.write(3, 1);
        x.hw.sasi.write(1, 0);
        assert_ne!(x.hw.sasi.read(1), 0);
        x.reset();
        assert_eq!(x.hw.sasi.read(1), 0);
    }
}
