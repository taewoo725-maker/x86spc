//! 삼성 SPC-1500. C 판 `x86spc1000/src/spc1500.c` 를 그대로 옮김 (정답지).
//! Z80A 4 MHz, RAM 64 KB, IPL 32 KB + 한글 BASIC 32 KB + 글꼴 4 x 8 KB, 60 Hz IRQ.
//! I/O 는 포트 상위 바이트로 해독한다. 디스크 카드 SD-1500A([`fdc`]), 카세트([`tape`]), 화면([`video`]), 키([`key`]).
#![cfg_attr(not(test), no_std)]

use chips::psg::Psg;
use chips::state::Visit;
use chips::z80::{Bus, Cycles, Z80};

pub mod fdc;
pub mod key;
pub mod tape;
pub mod video;
pub use fdc::Fdd;
pub use tape::Tape;
pub use video::{FB_H, FB_W};

pub const CPU_HZ: u32 = 4_000_000;
/// 프레임당 T-state (4 MHz / 60 Hz)
pub const FRAME_T: u32 = 66667;
/// 프레임 끝의 수직 귀선
const VBLANK_T: u32 = 10000;
/// 글꼴 ROM 하나의 크기 (ss150 영문 · ss151 초성 · ss152 중성 · ss153 종성)
pub const FONT_BANK: usize = 8192;
/// "디스크 접근 중"으로 보는 시간 (약 0.25초)
const FDC_BUSY_T: u64 = 1_000_000;

/// CPU 밖의 것 (메모리·포트)
pub struct Hw {
    pub ram: [u8; 65536],
    pub ipl: [u8; 32768],
    pub basic: [u8; 32768],
    pub font: [u8; 4 * FONT_BANK],
    /// I/O 0x2000~0xFFFF (인덱스 = 주소 - 0x2000): 속성 0x2000, 글자 0x3000, 그래픽 청 0x4000 · 적 0x8000 · 녹 0xC000
    pub vram: [u8; 0xE000],
    /// PCG 3면 (256자 x 8바이트)
    pub pcg: [[u8; 0x800]; 3],
    /// 0x0000~0x7FFF 읽기가 RAM (I/O 0x1E00), 거짓 = ROM (I/O 0x1D00)
    pub ram_sel: bool,
    /// DIP: 80열 (거짓 = 40열)
    pub col80: bool,
    /// DIP: 한국어 (거짓 = 영어)
    pub korean: bool,
    /// DIP: 세로 400줄 (거짓 = 200줄)
    pub vres400: bool,
    crtc_idx: u8,
    /// MC6845 레지스터
    pub crtc: [u8; 32],
    /// 팔레트 레지스터 (I/O 0x1000·0x1100·0x1200)
    pub pal: [u8; 3],
    /// 우선순위 (I/O 0x1300)
    pub prio: u8,
    /// 더블 액세스: 쓰기가 그래픽 3면에 복제됨
    dbl: bool,
    ppi_a: u8,
    ppi_c: u8,
    ppi_ctrl: u8,
    psg_sel: u8,
    psg_reg: [u8; 16],
    pub psg: Psg,
    /// 키보드 행 (눌림 = 1)
    pub kbd: [u8; 10],
    /// 행마다 읽힌 횟수
    pub kbd_reads: [u32; 10],
    /// 조이스틱 (눌림 = 1): 0 위 · 1 아래 · 2 왼쪽 · 3 오른쪽 · 5 버튼1 · 6 버튼2
    pub joy: u8,
    pub tape: Tape,
    /// SD-1500A 디스크 카드 (꽂았을 때)
    pub fdd: Option<&'static mut Fdd>,
    /// SD-1500A 제어 레지스터(0x0C00)에 마지막으로 쓴 값
    fdc_ctl: u8,
    /// FDC 를 마지막으로 만진 시각 + 1 (0 = 아직 없음)
    fdc_last: u64,
    /// 프레임 안 T-state
    frame_pos: u32,
    /// 지금 명령이 시작한 시각
    now: Cycles,
}

impl Bus for Hw {
    #[inline]
    fn read(&mut self, a: u16) -> u8 {
        let i = usize::from(a);
        if a >= 0x8000 || self.ram_sel {
            self.ram[i]
        } else if self.psg_reg[15] & 0x02 != 0 {
            self.ipl[i]
        } else {
            self.basic[i]
        }
    }
    #[inline]
    fn write(&mut self, a: u16, v: u8) {
        self.ram[usize::from(a)] = v; // 쓰기는 항상 RAM
    }
    fn input(&mut self, p: u16) -> u8 {
        let v = if p >= 0x2000 {
            self.vram[vram_index(p)]
        } else {
            match p >> 8 {
                0x14..=0x17 => self.pcg_read(p),
                0x18 if p & 1 != 0 => self.crtc[usize::from(self.crtc_idx & 31)],
                0x18 => 0,
                0x19 => {
                    let r = usize::from(p & 0x0F);
                    if r < 10 {
                        self.kbd_reads[r] = self.kbd_reads[r].wrapping_add(1);
                        self.kbd[r]
                    } else {
                        0xFF
                    }
                }
                0x1A => self.ppi_read(p),
                0x1B => self.psg_data_read(),
                0x08 => {
                    self.fdc_last = self.now + 1;
                    self.fdd.as_deref_mut().map_or(0, |f| f.read((p & 1) as u8))
                }
                // bit0 FDC INT, bit1 선택한 드라이브에 디스크가 있음
                0x0C => {
                    let ctl = self.fdc_ctl;
                    self.fdd.as_deref().map_or(0, |f| {
                        u8::from(f.irq()) | u8::from((ctl & 1 != 0 && f.has_disk(0)) || (ctl & 2 != 0 && f.has_disk(1))) << 1
                    })
                }
                _ => 0xFF,
            }
        };
        self.dbl = false; // 어떤 I/O 읽기든 더블 액세스 해제
        v
    }
    fn output(&mut self, p: u16, v: u8) {
        if self.dbl {
            let off = usize::from(p & 0x3FFF);
            for base in [0x2000, 0x6000, 0xA000] {
                self.vram[base + off] = v;
            }
        } else if p >= 0x2000 {
            self.vram[vram_index(p)] = v;
        } else {
            match p >> 8 {
                n @ 0x10..=0x12 => self.pal[usize::from(n - 0x10)] = v,
                0x13 => self.prio = v,
                0x14..=0x17 => self.pcg_write(p, v),
                0x18 if p & 1 != 0 => self.crtc[usize::from(self.crtc_idx & 31)] = v,
                0x18 => self.crtc_idx = v & 31,
                0x1A => self.ppi_write(p, v),
                0x1B => self.psg_data_write(v),
                0x08 => {
                    self.fdc_last = self.now + 1;
                    if let Some(f) = self.fdd.as_deref_mut() {
                        f.write((p & 1) as u8, v);
                    }
                }
                // bit0 드라이브 A, bit1 드라이브 B 선택, bit3 상승 = TC
                0x0C => {
                    if v & 0x08 != 0
                        && self.fdc_ctl & 0x08 == 0
                        && let Some(f) = self.fdd.as_deref_mut()
                    {
                        f.tc();
                    }
                    self.fdc_ctl = v;
                }
                0x1C => self.psg_sel = v & 15,
                0x1D => self.ram_sel = false,
                0x1E => self.ram_sel = true,
                _ => {}
            }
        }
    }
    #[inline]
    fn begin(&mut self, cycles: Cycles, _sp: u16) -> Option<(bool, u8)> {
        self.now = cycles;
        None
    }
}

/// 비디오 RAM 위치 (포트 ≥ 0x2000). 0x2000~0x3FFF 는 bit 11 별칭
fn vram_index(p: u16) -> usize {
    let mut a = usize::from(p);
    if a < 0x4000 {
        a &= !0x800;
    }
    a - 0x2000
}

impl Hw {
    // ── PSG (0x1B00 데이터, 0x1C00 주소) ──
    fn psg_data_read(&self) -> u8 {
        if self.psg_sel & 15 == 14 {
            // 포트 A: bit4 언어, bit7 세로 해상도, 나머지 조이스틱 (눌림 = 0)
            let v = 0x6F | u8::from(self.korean) << 4 | u8::from(self.vres400) << 7;
            return v & !(self.joy & 0x6F);
        }
        self.psg_reg[usize::from(self.psg_sel & 15)]
    }

    fn psg_data_write(&mut self, v: u8) {
        let r = usize::from(self.psg_sel & 15);
        let old = self.psg_reg[r];
        self.psg_reg[r] = v;
        if r < 14 {
            self.psg.sync(self.now);
            self.psg.write(self.psg_sel, v);
        } else if r == 15 {
            if old & 0x80 != 0 && v & 0x80 == 0 {
                // 카세트 모터: bit7 하강마다 토글
                self.tape.motor = !self.tape.motor;
                if !self.tape.motor {
                    self.monitor(false);
                    self.tape.monitor_on = false;
                }
            }
            if (old ^ v) & 0x02 != 0 {
                // IPL/BASIC 선택이 바뀌면 읽기 뱅크가 곧바로 ROM
                self.ram_sel = false;
            }
        }
    }

    /// 카세트 신호를 소리로
    fn monitor(&mut self, level: bool) {
        self.psg.sync(self.now);
        self.psg.click = level;
    }

    // ── i8255 (0x1A00~0x1A03) ──
    fn ppi_read(&self, p: u16) -> u8 {
        match p & 3 {
            0 => self.ppi_a,
            1 => {
                u8::from(!self.tape.motor)
                    | u8::from(self.tape.input) << 1
                    | u8::from(self.col80) << 4
                    | u8::from(self.frame_pos >= FRAME_T - VBLANK_T) << 7
            }
            2 => self.ppi_c,
            _ => self.ppi_ctrl,
        }
    }

    fn ppi_port_c(&mut self, v: u8) {
        let old = self.ppi_c;
        self.ppi_c = v;
        if v & 0x20 != 0 && old & 0x20 == 0 {
            self.dbl = true;
        }
        if (v ^ old) & 0x01 != 0 {
            // 카세트 출력
            let level = v & 1 != 0;
            if self.tape.motor {
                self.monitor(level);
            }
            self.tape.record_edge(level, self.now);
        }
    }

    fn ppi_write(&mut self, p: u16, v: u8) {
        match p & 3 {
            0 => self.ppi_a = v,
            2 => self.ppi_port_c(v),
            3 if v & 0x80 != 0 => {
                // 모드 설정: 출력 포트 지움
                self.ppi_ctrl = v;
                self.ppi_port_c(0);
            }
            3 => {
                // 포트 C 한 비트
                let bit = 1u8 << ((v >> 1) & 7);
                self.ppi_port_c(if v & 1 != 0 { self.ppi_c | bit } else { self.ppi_c & !bit });
            }
            _ => {}
        }
    }

    // ── PCG (0x1400~0x17FF) ──
    /// PCG 가 가리키는 글자 칸: 속성에 PCG 비트가 켜진 칸을 후보 순서로 (없으면 0x3FF)
    fn pcg_cell(&self) -> usize {
        [0x7FF, 0x3FF, 0x5FF, 0x1FF].into_iter().find(|&c| self.vram[c] & 0x20 != 0).unwrap_or(0x3FF)
    }

    /// PCG·글꼴 한 글자의 줄 수
    fn pcg_rows(&self) -> usize {
        if self.crtc[9] < 15 { 8 } else { 16 }
    }

    fn pcg_index(&self, p: u16) -> usize {
        let rows = self.pcg_rows();
        usize::from(self.vram[0x1000 + self.pcg_cell()]) * rows + (usize::from(p) & (rows - 1))
    }

    fn pcg_read(&self, p: u16) -> u8 {
        let idx = self.pcg_index(p);
        if self.vram[self.pcg_cell()] & 0x20 == 0 {
            // PCG 칸이 아니면 글꼴 ROM
            let base = if self.pcg_rows() == 16 { 0x1000 } else { 0 };
            return self.font[(base + idx) & 0x7FFF];
        }
        let plane = usize::from(p >> 8).checked_sub(0x15).unwrap_or(2);
        self.pcg[plane][idx & 0x7FF]
    }

    fn pcg_write(&mut self, p: u16, v: u8) {
        let Some(plane) = usize::from(p >> 8).checked_sub(0x15) else { return };
        if plane < 3 {
            let idx = self.pcg_index(p) & 0x7FF;
            self.pcg[plane][idx] = v;
        }
    }
}

pub struct Spc1500 {
    pub cpu: Z80,
    pub hw: Hw,
    pub frame_count: u64,
}

impl Spc1500 {
    /// 큰 배열을 품으므로 앱은 이 크기의 메모리를 잡아 만든다. DIP 는 80열·한국어·400줄
    pub fn init_in(slot: &mut core::mem::MaybeUninit<Self>) -> &mut Self {
        let p = slot.as_mut_ptr();
        // SAFETY: 모든 칸은 0 이 올바른 값이거나(배열·정수·bool) 바로 아래에서 다시 만든다(cpu·psg·tape·fdd).
        let s = unsafe {
            core::ptr::write_bytes(p.cast::<u8>(), 0, core::mem::size_of::<Self>());
            core::ptr::addr_of_mut!((*p).cpu).write(Z80::new());
            core::ptr::addr_of_mut!((*p).hw.psg).write(Psg::new());
            core::ptr::addr_of_mut!((*p).hw.tape).write(Tape::new());
            core::ptr::addr_of_mut!((*p).hw.fdd).write(None);
            &mut *p
        };
        s.set_dip(true, true, true);
        s.reset();
        s
    }

    pub fn load_ipl(&mut self, d: &[u8]) -> bool {
        load(&mut self.hw.ipl, d)
    }

    pub fn load_basic(&mut self, d: &[u8]) -> bool {
        load(&mut self.hw.basic, d)
    }

    /// `bank` 0~3 = ss150 · ss151 · ss152 · ss153 (각 8 KB)
    pub fn load_font(&mut self, bank: usize, d: &[u8]) -> bool {
        bank < 4 && load(&mut self.hw.font[bank * FONT_BANK..][..FONT_BANK], d)
    }

    /// DIP 스위치. 바뀌었으면 참 — IPL 은 켤 때 읽으므로 그때는 [`Spc1500::reset`] 을 부른다
    pub fn set_dip(&mut self, col80: bool, korean: bool, vres400: bool) -> bool {
        let h = &mut self.hw;
        let changed = (h.col80, h.korean, h.vres400) != (col80, korean, vres400);
        (h.col80, h.korean, h.vres400) = (col80, korean, vres400);
        changed
    }

    /// 리셋. ROM·DIP·테이프 위치·디스크는 그대로
    pub fn reset(&mut self) {
        let h = &mut self.hw;
        h.ram.fill(0);
        h.vram.fill(0);
        h.pcg = [[0; 0x800]; 3];
        h.ram_sel = false;
        h.crtc = [0; 32];
        h.crtc_idx = 0;
        h.pal = [0; 3];
        h.prio = 0;
        h.dbl = false;
        (h.ppi_a, h.ppi_c, h.ppi_ctrl) = (0, 0, 0);
        h.psg_sel = 0;
        h.psg_reg = [0; 16];
        h.psg_reg[15] = 0x02; // IPL ROM 이 0x0000 에
        h.kbd = [0; 10];
        h.fdc_ctl = 0;
        h.fdc_last = 0;
        h.frame_pos = 0;
        h.tape.stop();
        self.frame_count = 0;
        self.cpu.reset();
        self.cpu.int_hold = true;
        self.cpu.int_vec = 0xFF;
        h.now = self.cpu.cycles;
        h.psg.reset(self.cpu.cycles);
        h.psg.set_clock(CPU_HZ);
        if let Some(f) = h.fdd.as_deref_mut() {
            f.reset();
        }
    }

    /// 디스크 카드를 꽂음
    pub fn attach_fdd(&mut self, f: &'static mut Fdd) {
        f.reset();
        self.hw.fdd = Some(f);
    }

    pub fn key(&mut self, row: usize, bit: u32, down: bool) {
        if row > 9 || bit > 7 {
            return;
        }
        if down {
            self.hw.kbd[row] |= 1 << bit;
        } else {
            self.hw.kbd[row] &= !(1 << bit);
        }
    }

    /// 선택한 드라이브를 최근에 만졌음 (디스크 접근 표시·속도 제한 풀기용)
    pub fn fdd_busy(&self) -> bool {
        let h = &self.hw;
        h.fdd.is_some()
            && h.fdc_ctl & 0x03 != 0
            && h.fdc_last != 0
            && self.cpu.cycles.checked_sub(h.fdc_last - 1).is_some_and(|age| age < FDC_BUSY_T)
    }

    /// 명령 1개 + 장치 진행
    pub fn step(&mut self) {
        let c = self.cpu.step(&mut self.hw);
        let h = &mut self.hw;
        h.frame_pos += c;
        if h.tape.advance(i64::from(c)) {
            let level = h.tape.monitor_on;
            h.now = self.cpu.cycles;
            h.monitor(level);
        }
        if let Some(f) = h.fdd.as_deref_mut() {
            f.run(self.cpu.cycles);
        }
        if h.frame_pos >= FRAME_T {
            h.frame_pos -= FRAME_T;
            self.frame_count += 1;
            self.cpu.int_line = true; // 60 Hz IRQ (받으면 내려감)
        }
    }

    /// 한 프레임. 끝에서 소리를 프레임 끝까지 만들고, 표본은 `hw.psg.buf[..hw.psg.buf_n]` (48 kHz)
    pub fn run_frame(&mut self) {
        self.hw.psg.buf_n = 0;
        let target = self.frame_count + 1;
        while self.frame_count < target {
            self.step();
        }
        self.hw.psg.sync(self.cpu.cycles);
    }

    /// 화면 한 줄 (y = 0~399, 0x00RRGGBB)
    pub fn render_line(&self, y: usize, line: &mut [u32; FB_W]) {
        video::render_line(&self.hw, y, line);
    }

    /// 화면 전체. `fb` 는 [`FB_W`] x [`FB_H`] 이상
    pub fn render(&self, fb: &mut [u32]) {
        for (y, line) in fb.as_chunks_mut::<FB_W>().0.iter_mut().take(FB_H).enumerate() {
            self.render_line(y, line);
        }
    }

    /// 상태 파일 크기 (지금 꽂힌 장치 기준)
    pub fn state_size(&mut self) -> usize {
        let mut c = Counter(0);
        self.visit(&mut c);
        16 + c.0 + 8
    }

    /// `out`(≥ [`Spc1500::state_size`])에 상태를 씀. 쓴 바이트 수. ROM·테이프·디스크 내용은 담지 않는다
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
        u32::from(self.hw.fdd.is_some())
    }

    /// 판·장치·크기·검사합이 모두 맞을 때만 불러온다 (아니면 아무것도 바꾸지 않음)
    pub fn load_state(&mut self, data: &[u8]) -> bool {
        if data.len() != self.state_size()
            || &data[..8] != STATE_MAGIC
            || data[8..12] != chips::state::VERSION.to_le_bytes()
            || data[12..16] != self.state_flags().to_le_bytes()
        {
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

    fn visit(&mut self, v: &mut dyn Visit) {
        self.cpu.state(v);
        let h = &mut self.hw;
        chips::items!(v; h.ram, h.vram, h.pcg, h.ram_sel, h.col80, h.korean, h.vres400, h.crtc_idx, h.crtc, h.pal, h.prio, h.dbl,
            h.ppi_a, h.ppi_c, h.ppi_ctrl, h.psg_sel, h.psg_reg, h.fdc_ctl, h.fdc_last, h.frame_pos, h.now, self.frame_count);
        h.psg.state(v);
        h.tape.state(v);
        if let Some(f) = h.fdd.as_deref_mut() {
            f.state(v);
        }
        h.psg_sel &= 15;
        h.frame_pos = h.frame_pos.min(FRAME_T - 1);
    }
}

fn load(to: &mut [u8], d: &[u8]) -> bool {
    let ok = d.len() == to.len();
    if ok {
        to.copy_from_slice(d);
    }
    ok
}

/// USB 게임패드 비트(눌림 = 1: 0 위 · 1 아래 · 2 왼쪽 · 3 오른쪽 · 4 A · 5 B) → [`Hw::joy`] 비트. C 판 `spcbridge15` 와 같음
pub fn joy_from_pad(pad: u8) -> u8 {
    (pad & 0x0F) | (pad & 0x30) << 1
}

const STATE_MAGIC: &[u8; 8] = b"X86SPC15";

/// FNV-1a 64 (깨짐 확인용)
fn checksum(data: &[u8]) -> u64 {
    data.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3))
}

struct Counter(usize);
impl Visit for Counter {
    fn bytes(&mut self, b: &mut [u8]) {
        self.0 += b.len();
    }
}
struct Writer<'a> {
    b: &'a mut [u8],
    at: usize,
}
impl Visit for Writer<'_> {
    fn bytes(&mut self, b: &mut [u8]) {
        self.b[self.at..self.at + b.len()].copy_from_slice(b);
        self.at += b.len();
    }
}
struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}
impl Visit for Reader<'_> {
    fn bytes(&mut self, b: &mut [u8]) {
        b.copy_from_slice(&self.b[self.at..self.at + b.len()]);
        self.at += b.len();
    }
}
