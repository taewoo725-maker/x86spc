//! 삼성 SPC-1000. C 판 `x86spc1000/src/spc.c` 를 그대로 옮김 (정답지). 확장 슬롯: SD-725 디스크 카드([`fdd`]), VDP-UNIT(TMS9918A).
#![cfg_attr(not(test), no_std)]

use chips::psg::Psg;
use chips::tms9918::Tms9918;
use chips::z80::{Bus, Cycles, Z80};

pub mod fdd;
pub mod tape;
pub use fdd::Fdd;
pub use tape::Tape;

pub const CPU_HZ: u32 = 4_000_000;
/// 프레임당 T-state
const FRAME_T: u64 = 66817;
const LINES: u64 = 262;
/// FSYNC(IRQ)가 걸리는 줄
const FSYNC_LINE: u64 = 216;

/// CPU 밖의 것 (메모리·포트)
pub struct Hw {
    pub ram: [u8; 65536],
    pub rom: [u8; 32768],
    pub vram: [u8; 8192],
    /// 읽기가 ROM (리셋 직후). 포트 A000 접근마다 뒤집힘
    pub ipl: bool,
    pub gmode: u8,
    psg_sel: u8,
    psg_reg: [u8; 16],
    pub psg: Psg,
    /// 키보드 라인 (눌림 = 0)
    pub kbd: [u8; 10],
    /// 조이스틱 (눌림 = 1): 버튼1·오른쪽·왼쪽·위·아래·버튼2
    pub joy: u8,
    cass_out: u8,
    pub tape: Tape,
    /// 디스크 확장 카드 (꽂았을 때)
    pub fdd: Option<&'static mut Fdd>,
    /// VDP-UNIT (꽂았을 때)
    pub vdp: Option<&'static mut Tms9918>,
    /// 지금 명령이 시작한 시각 (장치 접근의 시각)
    now: Cycles,
}

impl Bus for Hw {
    #[inline]
    fn read(&mut self, a: u16) -> u8 {
        if self.ipl { self.rom[usize::from(a & 0x7FFF)] } else { self.ram[usize::from(a)] }
    }
    #[inline]
    fn write(&mut self, a: u16, v: u8) {
        self.ram[usize::from(a)] = v;
    }
    fn input(&mut self, p: u16) -> u8 {
        match p & 0xE000 {
            0x0000 => self.vram[usize::from(p & 0x1FFF)],
            0x2000 => self.gmode,
            0x4000 => self.psg_in(p),
            0x8000 => {
                let l = usize::from(p & 0x0F);
                if l <= 9 { self.kbd[l] } else { 0xFF }
            }
            0xA000 => {
                self.ipl = !self.ipl;
                0xFF
            }
            0xC000 => self.ext_in(p),
            _ => 0xFF,
        }
    }
    fn output(&mut self, p: u16, v: u8) {
        match p & 0xE000 {
            0x0000 => self.vram[usize::from(p & 0x1FFF)] = v,
            0x2000 => self.gmode = v,
            0x4000 => self.psg_out(p, v),
            0x6000 => self.cass_out(v),
            0xA000 => self.ipl = !self.ipl,
            0xC000 => self.ext_out(p, v),
            _ => {}
        }
    }
    #[inline]
    fn begin(&mut self, cycles: Cycles, _sp: u16) -> Option<(bool, u8)> {
        self.now = cycles;
        None
    }
}

impl Hw {
    /// 확장 슬롯 (C000~): 주소 비트 11 = VDP-UNIT(짝수 VRAM, 홀수 레지스터·상태), 그 밖 = 디스크 카드
    fn ext_in(&mut self, p: u16) -> u8 {
        if p & 0x800 != 0
            && let Some(v) = self.vdp.as_deref_mut()
        {
            return if p & 1 != 0 { v.read_status() } else { v.read_data() };
        }
        self.fdd.as_deref().map_or(0xFF, |f| f.host_read(p))
    }

    fn ext_out(&mut self, p: u16, val: u8) {
        if p & 0x800 != 0
            && let Some(v) = self.vdp.as_deref_mut()
        {
            if p & 1 != 0 { v.write_ctrl(val) } else { v.write_data(val) }
            return;
        }
        if let Some(f) = self.fdd.as_deref_mut() {
            f.host_write(p, val);
        }
    }

    fn psg_in(&self, p: u16) -> u8 {
        if p & 1 == 0 {
            return 0xFF;
        }
        if self.psg_sel == 14 {
            let mut v = 0x3Fu8;
            if self.tape.input {
                v |= 0x80;
            }
            if !self.tape.motor {
                v |= 0x40;
            }
            return v & !(self.joy & 0x3F);
        }
        self.psg_reg[usize::from(self.psg_sel & 15)]
    }

    fn psg_out(&mut self, p: u16, v: u8) {
        if p & 1 == 0 {
            self.psg_sel = v & 15;
            return;
        }
        let r = self.psg_sel & 15;
        self.psg_reg[usize::from(r)] = v;
        if r < 14 {
            // 14·15 = 입출력 포트(카세트·조이스틱·프린터), 소리 아님
            self.psg.sync(self.now);
            self.psg.write(self.psg_sel, v);
        }
    }

    /// 6000: bit0 카세트 출력, bit1 모터(하강 에지마다 토글)
    fn cass_out(&mut self, v: u8) {
        if self.cass_out & 0x02 != 0 && v & 0x02 == 0 {
            self.tape.motor = !self.tape.motor;
            self.tape.heard = 0;
            if !self.tape.motor {
                self.monitor(false);
                self.tape.monitor_on = false;
            }
        }
        if (v ^ self.cass_out) & 0x01 != 0 {
            let level = v & 1 != 0;
            if self.tape.motor {
                self.monitor(level);
            }
            self.tape.record_edge(level, self.now);
        }
        self.cass_out = v;
    }

    /// 카세트 신호를 소리로
    fn monitor(&mut self, level: bool) {
        self.psg.sync(self.now);
        self.psg.click = level;
    }
}

pub struct Spc1000 {
    pub cpu: Z80,
    pub hw: Hw,
    pub frame_count: u64,
    line: u64,
    line_budget: u64,
}

impl Spc1000 {
    /// 큰 배열을 품으므로 앱은 이 크기의 메모리를 잡아 [`Spc1000::init_in`] 으로 만든다
    pub fn init_in(slot: &mut core::mem::MaybeUninit<Self>) -> &mut Self {
        let p = slot.as_mut_ptr();
        // SAFETY: 모든 칸은 0 이 올바른 값이거나(배열·정수·bool) 바로 아래에서 다시 만든다(cpu·psg·tape).
        let s = unsafe {
            core::ptr::write_bytes(p.cast::<u8>(), 0, core::mem::size_of::<Self>());
            core::ptr::addr_of_mut!((*p).cpu).write(Z80::new());
            core::ptr::addr_of_mut!((*p).hw.psg).write(Psg::new());
            core::ptr::addr_of_mut!((*p).hw.tape).write(Tape::new());
            core::ptr::addr_of_mut!((*p).hw.fdd).write(None);
            core::ptr::addr_of_mut!((*p).hw.vdp).write(None);
            &mut *p
        };
        s.cpu.cycles = 0;
        s.reset();
        s
    }

    pub fn load_rom(&mut self, d: &[u8]) -> bool {
        if d.len() != self.hw.rom.len() {
            return false;
        }
        self.hw.rom.copy_from_slice(d);
        true
    }

    pub fn reset(&mut self) {
        let h = &mut self.hw;
        h.ram.fill(0);
        h.vram.fill(0);
        h.ipl = true;
        h.gmode = 0;
        h.psg_sel = 0;
        h.psg_reg = [0; 16];
        h.kbd = [0xFF; 10];
        h.cass_out = 0;
        h.psg.click = false;
        h.tape.stop();
        self.frame_count = 0;
        self.line = 0;
        self.line_budget = 0;
        self.cpu.reset();
        self.cpu.int_hold = true;
        self.cpu.int_vec = 0xFF;
        h.psg.reset(self.cpu.cycles);
        h.psg.set_clock(CPU_HZ);
        if let Some(f) = h.fdd.as_deref_mut() {
            f.reset(self.cpu.cycles);
        }
        // C 판 앱의 리셋과 같이 VDP 카드도 (VRAM 은 둠)
        if let Some(v) = h.vdp.as_deref_mut() {
            v.reset();
        }
    }

    /// 디스크 카드를 꽂음 (본체 시계에 맞춤)
    pub fn attach_fdd(&mut self, f: &'static mut Fdd) {
        f.reset(self.cpu.cycles);
        self.hw.fdd = Some(f);
    }

    /// VDP-UNIT 을 꽂음
    pub fn attach_vdp(&mut self, v: &'static mut Tms9918) {
        v.vram.fill(0);
        v.reset();
        self.hw.vdp = Some(v);
    }

    pub fn key(&mut self, line: usize, bit: u32, down: bool) {
        if line > 9 || bit > 7 {
            return;
        }
        if down {
            self.hw.kbd[line] &= !(1 << bit);
        } else {
            self.hw.kbd[line] |= 1 << bit;
        }
    }

    /// 상태 파일 크기 (지금 꽂힌 장치 기준)
    pub fn state_size(&mut self) -> usize {
        let mut c = Counter(0);
        self.visit(&mut c);
        16 + c.0 + 8
    }

    /// `out`(≥ [`Spc1000::state_size`])에 상태를 씀. 쓴 바이트 수
    pub fn save_state(&mut self, out: &mut [u8]) -> Option<usize> {
        let size = self.state_size();
        let out = out.get_mut(..size)?;
        out[..8].copy_from_slice(STATE_MAGIC);
        out[8..12].copy_from_slice(&chips::state::VERSION.to_le_bytes());
        out[12..16].copy_from_slice(&self.state_flags().to_le_bytes());
        let mut w = Writer { b: &mut out[16..size - 8], at: 0 };
        self.visit(&mut w);
        let sum = checksum(&out[..size - 8]);
        out[size - 8..].copy_from_slice(&sum.to_le_bytes());
        Some(size)
    }

    fn state_flags(&self) -> u32 {
        u32::from(self.hw.fdd.is_some()) | u32::from(self.hw.vdp.is_some()) << 1
    }

    /// 상태 파일에 VDP-UNIT 이 꽂혀 있었는가 (머리가 틀리면 `None`)
    pub fn state_has_vdp(data: &[u8]) -> Option<bool> {
        if data.len() < 16 || &data[..8] != STATE_MAGIC || data[8..12] != chips::state::VERSION.to_le_bytes() {
            return None;
        }
        Some(data[12] & 2 != 0)
    }

    /// 판·장치·크기·검사합이 모두 맞을 때만 (깨진 시간 값은 기계를 멈추게 할 수 있음) 불러온다 (아니면 아무것도 바꾸지 않음)
    pub fn load_state(&mut self, data: &[u8]) -> bool {
        if Self::state_has_vdp(data).is_none() || data[12..16] != self.state_flags().to_le_bytes() || data.len() != self.state_size() {
            return false;
        }
        let end = data.len() - 8;
        if data[end..] != checksum(&data[..end]).to_le_bytes() {
            return false;
        }
        let mut r = Reader { b: &data[16..end], at: 0 };
        self.visit(&mut r);
        true
    }

    fn visit(&mut self, v: &mut dyn chips::state::Visit) {
        self.cpu.state(v);
        let h = &mut self.hw;
        chips::items!(v; h.ram, h.vram, h.ipl, h.gmode, h.psg_sel, h.psg_reg, h.cass_out, h.now, self.frame_count, self.line, self.line_budget);
        h.psg.state(v);
        h.tape.state(v);
        if let Some(f) = h.fdd.as_deref_mut() {
            f.state(v);
        }
        if let Some(d) = h.vdp.as_deref_mut() {
            d.state(v);
        }
        self.line = self.line.min(LINES - 1);
        h.psg_sel &= 15;
    }

    /// 명령 1개 + 장치 진행
    pub fn step(&mut self) {
        let c = u64::from(self.cpu.step(&mut self.hw));
        self.line_budget += c;
        loop {
            let need = FRAME_T * (self.line + 1) / LINES - FRAME_T * self.line / LINES;
            if self.line_budget < need {
                break;
            }
            self.line_budget -= need;
            if let Some(v) = self.hw.vdp.as_deref_mut() {
                // 끝난 줄을 그리고, 표시 영역(192줄) 끝에서 F 플래그
                v.render_line(self.line as usize);
                if self.line + 1 == 192 {
                    v.frame_end();
                }
            }
            self.line += 1;
            if self.line == FSYNC_LINE {
                self.cpu.int_line = true;
            }
            if self.line >= LINES {
                self.line = 0;
                self.frame_count += 1;
            }
        }
        if self.hw.tape.advance(c as i64) {
            let level = self.hw.tape.monitor_on;
            self.hw.now = self.cpu.cycles;
            self.hw.monitor(level);
        }
        if let Some(f) = self.hw.fdd.as_deref_mut() {
            f.run(self.cpu.cycles);
        }
    }

    /// 한 프레임. 끝에서 소리를 프레임 끝까지 만들고, 표본은 `hw.psg.buf[..hw.psg.buf_n]`
    pub fn run_frame(&mut self) {
        self.hw.psg.buf_n = 0;
        let target = self.frame_count + 1;
        while self.frame_count < target {
            self.step();
        }
        self.hw.psg.sync(self.cpu.cycles);
    }
}

/// USB 게임패드 비트(눌림 = 1: 0 위 · 1 아래 · 2 왼쪽 · 3 오른쪽 · 4 A · 5 B) → [`Hw::joy`] 비트. C 판 `spcbridge` 와 같음
pub fn joy_from_pad(pad: u8) -> u8 {
    [(0x01u8, 0x08u8), (0x02, 0x10), (0x04, 0x04), (0x08, 0x02), (0x10, 0x01), (0x20, 0x20)]
        .iter()
        .filter(|&&(from, _)| pad & from != 0)
        .fold(0, |v, &(_, to)| v | to)
}

const STATE_MAGIC: &[u8; 8] = b"X86SPCST";

/// FNV-1a 64 (깨짐 확인용)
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
