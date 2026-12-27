//! CPU 밖의 것: 메모리·I/O 지도, CTC, 보조 CPU, 8255, PSG, CRTC 시간, PCG, DMA (C 판 `x1.c`).

use chips::psg::Psg;
use chips::z80::{Bus, Cycles};

use crate::fdc::Fdc;
use crate::opm::Opm;
use crate::sasi::Sasi;
use crate::tape::Cassette;
use crate::{CPU_HZ, FM_BUF, FRAME_CYCLES, Model, ROM_IPL32, ROM_KANJI};

/// 인터럽트 원: 0 키보드, 1~4 본체 CTC, 5 DMA, 6~9 FM 보드 CTC
pub(crate) const IRQ_DMA: u16 = 1 << 5;
pub(crate) const IRQ_FM_CTC: u16 = 0xF << 6;
/// 우선순위: 키보드 > FM CTC > 본체 CTC > DMA
const IRQ_ORDER: [u8; 10] = [0, 6, 7, 8, 9, 1, 2, 3, 4, 5];

const fn ctc_src(ch: usize) -> u16 {
    1 << if ch < 4 { 1 + ch } else { 6 + (ch - 4) }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Ctc {
    ctrl: u8,
    tc: u8,
    cnt: u16,
    pre: u32,
    run: bool,
    wait_tc: bool,
    wait_trg: bool,
}

/// Z80 DMA (turbo, 1F80~1F8F)
#[derive(Clone, Copy, Default)]
pub(crate) struct Dma {
    follow: [u8; 8],
    nfollow: u8,
    fpos: u8,
    dir_a_to_b: bool,
    a_addr: u16,
    b_addr: u16,
    len: u16,
    a_cur: u16,
    b_cur: u16,
    cnt: u16,
    a_io: bool,
    b_io: bool,
    /// 0 감소 1 증가 2 고정
    a_mode: u8,
    b_mode: u8,
    pub(crate) enabled: bool,
    rd_mask: u8,
    rd_pos: u8,
    int_en: bool,
    int_end: bool,
    int_sav: bool,
    vec: u8,
}

const DF_A_LO: u8 = 1;
const DF_A_HI: u8 = 2;
const DF_LEN_LO: u8 = 3;
const DF_LEN_HI: u8 = 4;
const DF_B_LO: u8 = 5;
const DF_B_HI: u8 = 6;
const DF_TIMING: u8 = 7;
const DF_MASK: u8 = 9;
const DF_INTCTL: u8 = 11;
const DF_PULSE: u8 = 12;
const DF_VECTOR: u8 = 13;
const DF_READMASK: u8 = 20;

/// CPU 밖의 것
pub struct Hw {
    pub model: Model,
    pub ram: [u8; 65536],
    /// 속성 (2000~2FFF)
    pub avram: [u8; 0x800],
    /// 글자 코드 (3000~37FF)
    pub tvram: [u8; 0x800],
    /// turbo: 한자 상위 (3800~3FFF)
    pub kvram: [u8; 0x800],
    /// 그래픽 [뱅크][B,R,G]
    pub gram: [[[u8; 0x4000]; 3]; 2],
    /// PCG 3면(B,R,G)
    pub pcg: [[u8; 0x800]; 3],
    /// 0 = IPL ROM 이 0000~7FFF 에 보임, 0x10 = RAM
    pub(crate) ram_bank: u8,
    pub(crate) cart_idx: [u8; 3],
    pub(crate) cart: Option<&'static [u8]>,
    /// turbo 0B00: bit4 = 0 이면 0000~7FFF 가 확장 뱅크(bit0~3, 0 = 기본 RAM)
    pub(crate) ex_bank: u8,
    pub(crate) kanji_latch: u16,
    pub(crate) kanji_addr: u16,
    pub(crate) kanji_eksel: u8,
    /// turbo DIP 스위치
    pub dip: u8,
    pub(crate) ex_io: bool,
    pub(crate) crtc_idx: u8,
    pub crtc: [u8; 32],
    pub(crate) pal: [u8; 3],
    pub(crate) pri: u8,
    pub(crate) scrn: u8,
    pub(crate) ppi_ctrl: u8,
    pub(crate) io_sys: u8,
    pub(crate) io_switch: u8,
    pub(crate) hres320: u8,
    pub(crate) ppi_a: u8,
    pub psg: Psg,
    pub(crate) psg_sel: u8,
    pub(crate) psg_reg: [u8; 16],
    /// 조이스틱 1·2 (눌림 = 1: bit0 위 1 아래 2 왼쪽 3 오른쪽 5 단추1 6 단추2)
    pub joy: [u8; 2],
    // 보조 CPU
    pub(crate) sub_cmd: u8,
    pub(crate) sub_val: [u8; 6],
    pub(crate) sub_len: u8,
    pub(crate) sub_ptr: u8,
    pub(crate) sub_obf: u8,
    pub(crate) sub_ki: u8,
    pub(crate) key_vec: u8,
    pub(crate) key_mod: u8,
    pub(crate) key_code: u16,
    pub gamekey: [u8; 3],
    /// 일, 월<<4|요일, 년, 시, 분, 초 (BCD)
    pub(crate) rtc: [u8; 6],
    pub tape: Cassette,
    pub(crate) dma: Dma,
    pub(crate) ctc: [Ctc; 8],
    pub(crate) ctc_vec: u8,
    pub(crate) ctcy_vec: u8,
    pub(crate) irq_pend: u16,
    pub(crate) irq_cur: i32,
    pub fdc: Fdc,
    pub sasi: Sasi,
    pub frame_count: u64,
    /// CRTC 프레임 안 위치 (T)
    pub(crate) frame_pos: u32,
    /// 한 줄의 T x 256
    pub(crate) cpl256: u32,
    /// 한 CRTC 프레임의 T
    pub(crate) frame_len: u32,
    // ROM
    pub(crate) exram: [[u8; 65536]; 15],
    pub(crate) opm: Opm,
    pub(crate) fm_on: bool,
    pub(crate) fm_present: bool,
    pub(crate) fm_clk: u32,
    pub(crate) fm_n: usize,
    pub(crate) fm_l: [i32; FM_BUF],
    pub(crate) fm_r: [i32; FM_BUF],
    pub(crate) ipl: [u8; 0x8000],
    pub(crate) ank8: [u8; 0x800],
    pub(crate) ank16: [u8; 0x1000],
    /// 4096자 x 32바이트 (앞 16 = 왼쪽, 뒤 16 = 오른쪽)
    pub(crate) kanji: [u8; 0x20000],
    pub(crate) roms_loaded: u32,
    pub(crate) ipl_miss: bool,
    /// 지금 명령이 시작한 시각 (장치 접근의 시각)
    pub(crate) now: Cycles,
}

impl Bus for Hw {
    #[inline]
    fn read(&mut self, a: u16) -> u8 {
        let n = self.ex_bank & 15;
        if self.ex_bank & 0x10 == 0 && a < 0x8000 {
            return if n != 0 { self.exram[usize::from(n - 1)][usize::from(a)] } else { self.ram[usize::from(a)] };
        }
        if a < 0x8000 && self.ram_bank == 0 {
            if a >= 0x1000 && self.roms_loaded & ROM_IPL32 == 0 {
                self.ipl_miss = true;
            }
            return self.ipl[usize::from(a)];
        }
        self.ram[usize::from(a)]
    }

    #[inline]
    fn write(&mut self, a: u16, v: u8) {
        let n = self.ex_bank & 15;
        if self.ex_bank & 0x10 == 0 && a < 0x8000 && n != 0 {
            self.exram[usize::from(n - 1)][usize::from(a)] = v;
        } else {
            self.ram[usize::from(a)] = v;
        }
    }

    fn input(&mut self, port: u16) -> u8 {
        // 어떤 I/O 읽기든 확장 쓰기 모드 해제
        self.ex_io = false;
        self.io_read(port)
    }

    fn output(&mut self, port: u16, v: u8) {
        if self.ex_io {
            self.ex_gfx_write(port, v);
        } else {
            self.io_write(port, v);
        }
    }

    #[inline]
    fn begin(&mut self, cycles: Cycles, _sp: u16) -> Option<(bool, u8)> {
        self.now = cycles;
        None
    }
}

impl Hw {
    fn turbo(&self) -> bool {
        self.model == Model::X1Turbo
    }

    // ------------------------------------------------ 인터럽트
    /// 지금 가장 앞선 대기 원과 벡터
    pub(crate) fn irq_next(&self) -> Option<(i32, u8)> {
        let s = *IRQ_ORDER.iter().find(|&&s| self.irq_pend & (1 << s) != 0)?;
        let vec = match s {
            0 => self.key_vec,
            1..=4 => (self.ctc_vec & 0xF8) | ((s - 1) << 1),
            5 => {
                if self.dma.int_sav {
                    (self.dma.vec & 0xF9) | 0x04
                } else {
                    self.dma.vec
                }
            }
            _ => (self.ctcy_vec & 0xF8) | ((s - 6) << 1),
        };
        Some((i32::from(s), vec))
    }

    // ------------------------------------------------ CTC. ZC0→CH3, ZC1→CH1, ZC2→CH2 트리거
    fn ctc_trigger(&mut self, ch: usize) {
        let c = &mut self.ctc[ch];
        if c.wait_tc {
            return;
        }
        if c.ctrl & 0x40 != 0 {
            if !c.run {
                return;
            }
            c.cnt = c.cnt.saturating_sub(1);
            if c.cnt == 0 {
                c.cnt = if c.tc != 0 { u16::from(c.tc) } else { 256 };
                self.ctc_pulse(ch);
            }
        } else if c.wait_trg {
            c.wait_trg = false;
            c.run = true;
            c.pre = 0;
        }
    }

    fn ctc_pulse(&mut self, ch: usize) {
        if self.ctc[ch].ctrl & 0x80 != 0 {
            self.irq_pend |= ctc_src(ch);
        }
        match ch {
            // FM 보드 CTC: ZC0 → CH3 만
            4 => self.ctc_trigger(7),
            0 => self.ctc_trigger(3),
            // C 판·MAME 그대로: 1·2 의 ZC 는 자기 TRG 로
            1 => self.ctc_trigger(1),
            2 => self.ctc_trigger(2),
            _ => {}
        }
    }

    pub(crate) fn ctc_advance(&mut self, cycles: u32) {
        for ch in 0..8 {
            let c = &mut self.ctc[ch];
            if !c.run || c.ctrl & 0x40 != 0 {
                continue;
            }
            let period = if c.ctrl & 0x20 != 0 { 256 } else { 16 };
            c.pre += cycles;
            while self.ctc[ch].pre >= period {
                let c = &mut self.ctc[ch];
                c.pre -= period;
                c.cnt = c.cnt.saturating_sub(1);
                if c.cnt == 0 {
                    c.cnt = if c.tc != 0 { u16::from(c.tc) } else { 256 };
                    self.ctc_pulse(ch);
                }
            }
        }
    }

    fn ctc_write(&mut self, ch: usize, v: u8) {
        let c = &mut self.ctc[ch];
        if c.wait_tc {
            c.wait_tc = false;
            c.tc = v;
            c.cnt = if v != 0 { u16::from(v) } else { 256 };
            if c.ctrl & 0x40 != 0 {
                c.run = true;
            } else if c.ctrl & 0x08 != 0 {
                c.wait_trg = true;
                c.run = false;
            } else {
                c.run = true;
                c.pre = 0;
            }
            return;
        }
        if v & 1 != 0 {
            c.ctrl = v;
            if v & 2 != 0 {
                c.run = false;
                c.wait_trg = false;
            }
            c.wait_tc = v & 4 != 0;
            if v & 0x80 == 0 {
                self.irq_pend &= !ctc_src(ch);
            }
        } else if ch & 3 == 0 {
            if ch == 0 {
                self.ctc_vec = v & 0xF8;
            } else {
                self.ctcy_vec = v & 0xF8;
            }
        }
    }

    fn ctc_read(&self, ch: usize) -> u8 {
        self.ctc[ch].cnt as u8
    }

    // ------------------------------------------------ FM 보드: CPU 클럭마다 OPM 한 클럭
    fn fm_start(&mut self) {
        if !self.fm_on {
            self.opm.reset();
            self.fm_on = true;
            self.fm_clk = 0;
            self.fm_n = 0;
        }
    }

    pub(crate) fn fm_advance(&mut self, cycles: u32) {
        for _ in 0..cycles {
            let [l, r] = self.opm.clock();
            self.fm_clk += 1;
            if self.fm_clk >= 64 {
                self.fm_clk = 0;
                if self.fm_n < FM_BUF {
                    self.fm_l[self.fm_n] = l;
                    self.fm_r[self.fm_n] = r;
                    self.fm_n += 1;
                }
            }
        }
    }

    // ------------------------------------------------ 보조 CPU (1900)
    pub(crate) fn sub_write(&mut self, mut data: u8) {
        if self.sub_cmd == 0xE4 {
            self.key_vec = data;
            data = 0;
        }
        if self.sub_cmd == 0xE9 {
            self.tape.command(data);
            data = 0;
        }
        if data & 0xF0 == 0xD0 {
            self.sub_val = [0; 6];
            self.sub_len = 6;
        }
        let mut reply = |vals: &[u8]| {
            self.sub_val[..vals.len()].copy_from_slice(vals);
            self.sub_len = vals.len() as u8;
            self.sub_ptr = 0;
        };
        match data {
            0xE3 => reply(&self.gamekey),
            0xE6 => {
                let mut sh = 0xE0 | (!self.key_mod & 0x1F);
                if self.key_code != 0 {
                    sh &= !0x40;
                }
                if self.key_code & 0x100 != 0 {
                    sh &= !0x80;
                }
                reply(&[sh, self.key_code as u8]);
            }
            0xE8 => reply(&[self.sub_cmd]),
            0xEA => reply(&[self.tape.cmd]),
            // bit0 테이프 끝 아님, bit1 테이프 넣음, bit2 기록 가능
            0xEB => reply(&[0x05 | if self.tape.inserted() { 0x02 } else { 0 }]),
            0xED => reply(&[self.rtc[0], self.rtc[1], self.rtc[2]]),
            0xEF => reply(&[self.rtc[3], self.rtc[4], self.rtc[5]]),
            _ => {
                if data & 0xF0 == 0xD0 {
                    self.sub_ptr = 0;
                }
            }
        }
        self.sub_cmd = data;
        self.sub_obf = if self.sub_len != 0 { 0x00 } else { 0x20 };
    }

    fn sub_read(&mut self) -> u8 {
        if self.sub_obf != 0 {
            // 대기 중: 마지막 값을 번갈아 보임
            let v = self.sub_val[usize::from(self.sub_ki & 1)];
            self.sub_ki = (self.sub_ki + 1) & 1;
            return v;
        }
        self.sub_len = self.sub_len.saturating_sub(1);
        self.sub_obf = if self.sub_len != 0 { 0x00 } else { 0x20 };
        let v = self.sub_val[usize::from(self.sub_ptr & 7).min(5)];
        self.sub_ptr = self.sub_ptr.wrapping_add(1);
        if self.sub_len == 0 {
            self.sub_ptr = 0;
        }
        v
    }

    pub(crate) fn key_changed(&mut self) {
        // E4 로 벡터를 받기 전에는 키 인터럽트 없음
        if self.key_vec == 0 {
            return;
        }
        self.sub_write(0xE6);
        self.irq_pend |= 1;
    }

    // ------------------------------------------------ CRTC 시간
    /// HD6845: 문자 클럭 = 42.954545 MHz / 24 (640점) 또는 / 48 (320점). 80열인지는 R0 로 정함
    pub(crate) fn timing_update(&mut self) {
        let r0 = if self.crtc[0] != 0 { u64::from(self.crtc[0]) } else { 0x6F };
        let vt = if self.crtc[0] != 0 {
            (u64::from(self.crtc[4]) + 1) * (u64::from(self.crtc[9]) + 1) + u64::from(self.crtc[5])
        } else {
            258
        };
        let clk_div = if r0 + 1 < 80 { 48 } else { 24 };
        let cpl = ((r0 + 1) * u64::from(CPU_HZ) * 256 * clk_div / 42_954_545).max(256 * 100);
        self.cpl256 = cpl as u32;
        self.frame_len = (vt * cpl / 256) as u32;
        if self.frame_len < 1000 {
            self.frame_len = FRAME_CYCLES;
        }
    }

    fn vpos(&self) -> u64 {
        u64::from(self.frame_pos) * 256 / u64::from(self.cpl256.max(1))
    }

    /// 일반 모드의 PCG 접근은 빔이 훑는 칸에 걸림
    fn beam_cell(&self, ysz: u64) -> usize {
        let cols = if self.crtc[1] != 0 { u64::from(self.crtc[1]) } else { 80 };
        let cpl = u64::from(self.cpl256.max(1));
        let r0 = if self.crtc[0] != 0 { u64::from(self.crtc[0]) } else { 0x6F };
        let hbeam = (u64::from(self.frame_pos) * 256 % cpl) * (r0 + 1) / cpl;
        let vbeam = self.vpos() / ysz;
        let start = (u64::from(self.crtc[12]) << 8 & 0x3F00) | u64::from(self.crtc[13]);
        ((hbeam + vbeam * cols + start) & 0x7FF) as usize
    }

    /// PCG 가 가리키는 칸: 속성 bit5 가 선 첫 칸
    fn pcg_cell(&self) -> usize {
        [0x7FF, 0x3FF, 0x5FF, 0x1FF].into_iter().find(|&c| self.avram[c] & 0x20 != 0).unwrap_or(0x3FF)
    }

    fn pcg_read(&mut self, port: u16) -> u8 {
        let plane = usize::from((port & 0x300) >> 8);
        let ysz = (u64::from(self.crtc[9]) + 1).clamp(1, 8);
        let cell = self.beam_cell(ysz);
        let mut idx = usize::from(self.tvram[cell]) * 8 + (self.vpos() & (ysz - 1)) as usize;
        if self.scrn & 0x20 != 0 {
            // 고속 모드: 읽기도 쓰기처럼 줄을 포트 주소로
            let kanji = self.turbo() && self.roms_loaded & ROM_KANJI == ROM_KANJI;
            let pc = self.pcg_cell();
            let kc = if kanji && self.kvram[0x7FF] & 0x80 != 0 && self.avram[pc] & 0x20 == 0 { 0x7FF } else { pc };
            if kanji && self.kvram[kc] & 0x80 != 0 && plane == 0 {
                let kv = self.kvram[kc];
                let n = (usize::from(self.tvram[kc]) | usize::from(kv) << 8) & 0xFFF;
                return self.kanji[(n * 32 + if kv & 0x40 != 0 { 16 } else { 0 } + usize::from(port & 15)) & 0x1FFFF];
            }
            idx = usize::from(self.tvram[pc]) * 8 + usize::from((port & 0xE) >> 1);
        }
        if plane == 0 { self.ank8[idx & 0x7FF] } else { self.pcg[plane - 1][idx & 0x7FF] }
    }

    fn pcg_write(&mut self, port: u16, v: u8) {
        let plane = usize::from((port & 0x300) >> 8);
        if plane == 0 {
            return;
        }
        let idx = if self.scrn & 0x20 != 0 {
            usize::from(self.tvram[self.pcg_cell()]) * 8 + usize::from((port & 0xE) >> 1)
        } else {
            let mut ys = u64::from(self.crtc[9]) + 1;
            if ys > 8 {
                ys -= 8;
            }
            let ys = ys.max(1);
            usize::from(self.tvram[self.beam_cell(ys)]) * 8 + (self.vpos() & (ys - 1)) as usize
        };
        self.pcg[plane - 1][idx & 0x7FF] = v;
    }

    fn vram_write(&mut self, port: u16, v: u8) {
        let p = usize::from(port);
        if port < 0x3000 {
            self.avram[p & 0x7FF] = v;
        } else if port < 0x4000 {
            if self.turbo() && port & 0x800 != 0 {
                self.kvram[p & 0x7FF] = v;
            } else {
                self.tvram[p & 0x7FF] = v;
            }
        } else {
            self.gram[usize::from((self.scrn >> 4) & 1)][(p - 0x4000) >> 14][p & 0x3FFF] = v;
        }
    }

    fn vram_read(&self, port: u16) -> u8 {
        let p = usize::from(port);
        if port < 0x3000 {
            self.avram[p & 0x7FF]
        } else if port < 0x4000 {
            if self.turbo() && port & 0x800 != 0 { self.kvram[p & 0x7FF] } else { self.tvram[p & 0x7FF] }
        } else {
            self.gram[usize::from((self.scrn >> 4) & 1)][(p - 0x4000) >> 14][p & 0x3FFF]
        }
    }

    /// 확장 그래픽 쓰기: 면 선택은 포트 주소 범위
    fn ex_gfx_write(&mut self, port: u16, v: u8) {
        let mask = match port >> 14 {
            0 => 7,
            1 => 6,
            2 => 5,
            _ => 3,
        };
        let b = usize::from((self.scrn >> 4) & 1);
        for plane in 0..3 {
            if mask & (1 << plane) != 0 {
                self.gram[b][plane][usize::from(port & 0x3FFF)] = v;
            }
        }
    }

    // ------------------------------------------------ 8255 (1A00~1A03)
    fn ppi_portb(&mut self) -> u8 {
        let vpos = self.vpos();
        let rows = u64::from(self.crtc[9]) + 1;
        let vblank = u64::from(self.crtc[6]) * rows;
        let vsync = u64::from(self.crtc[7]) * rows;
        let mut v = self.ram_bank | self.sub_obf | if vpos < vsync { 0 } else { 0x04 } | if vpos < vblank { 0x80 } else { 0 };
        v |= 0x01;
        if self.tape.input {
            v |= 0x02;
        }
        if self.tape.test {
            self.tape.test = false;
            v &= !0x01;
        }
        v
    }

    fn ppi_portc(&mut self, v: u8) {
        if v & 0x40 != self.hres320 {
            self.hres320 = v & 0x40;
            self.timing_update();
        }
        // PC5 1→0: 확장 그래픽 쓰기 모드
        if v & 0x20 == 0 && self.io_switch & 0x20 != 0 {
            self.ex_io = true;
        }
        self.io_switch = v & 0x20;
        self.io_sys = v;
    }

    fn ppi_read(&mut self, reg: u16) -> u8 {
        match reg {
            0 => self.ppi_a,
            1 => self.ppi_portb(),
            2 => (self.io_sys & 0x9F) | self.hres320 | !self.io_switch,
            _ => self.ppi_ctrl,
        }
    }

    fn ppi_write(&mut self, reg: u16, v: u8) {
        match reg {
            0 => self.ppi_a = v,
            2 => self.ppi_portc(v),
            3 => {
                if v & 0x80 != 0 {
                    self.ppi_ctrl = v;
                    self.ppi_a = 0;
                    self.ppi_portc(0);
                } else {
                    let m = 1u8 << ((v >> 1) & 7);
                    let c = if v & 1 != 0 { self.io_sys | m } else { self.io_sys & !m };
                    self.ppi_portc(c);
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------ PSG (1B00 데이터, 1C00 주소)
    fn psg_data_read(&self) -> u8 {
        match self.psg_sel & 15 {
            14 => !self.joy[0],
            15 => !self.joy[1],
            r => self.psg_reg[usize::from(r)],
        }
    }

    fn psg_data_write(&mut self, v: u8) {
        let r = self.psg_sel & 15;
        self.psg_reg[usize::from(r)] = v;
        if r < 14 {
            self.psg.sync(self.now);
            self.psg.write(r, v);
        }
    }

    // ------------------------------------------------ Z80 DMA
    fn dma_write(&mut self, b: u8) {
        let d = &mut self.dma;
        if d.fpos < d.nfollow {
            // 앞서 예고된 값 바이트
            let what = d.follow[usize::from(d.fpos)];
            d.fpos += 1;
            let lo = |w: u16| (w & 0xFF00) | u16::from(b);
            let hi = |w: u16| (w & 0x00FF) | u16::from(b) << 8;
            match what {
                DF_A_LO => d.a_addr = lo(d.a_addr),
                DF_A_HI => d.a_addr = hi(d.a_addr),
                DF_LEN_LO => d.len = lo(d.len),
                DF_LEN_HI => d.len = hi(d.len),
                DF_B_LO => d.b_addr = lo(d.b_addr),
                DF_B_HI => d.b_addr = hi(d.b_addr),
                DF_VECTOR => d.vec = b,
                DF_READMASK => {
                    d.rd_mask = b;
                    d.rd_pos = 0;
                }
                DF_INTCTL => {
                    d.int_end = b & 0x02 != 0;
                    d.int_sav = b & 0x20 != 0;
                    if b & 0x08 != 0 {
                        d.follow(DF_PULSE);
                    }
                    if b & 0x10 != 0 {
                        d.follow(DF_VECTOR);
                    }
                }
                _ => {}
            }
            return;
        }
        d.nfollow = 0;
        d.fpos = 0;
        let follow_if = |d: &mut Dma, bit: u8, what: u8| {
            if b & bit != 0 {
                d.follow(what);
            }
        };
        let mode = ((b >> 4) & 3).min(2);
        if b & 0x80 == 0 {
            if b & 3 != 0 {
                // WR0
                d.dir_a_to_b = b & 0x04 != 0;
                follow_if(d, 0x08, DF_A_LO);
                follow_if(d, 0x10, DF_A_HI);
                follow_if(d, 0x20, DF_LEN_LO);
                follow_if(d, 0x40, DF_LEN_HI);
            } else if b & 7 == 4 {
                // WR1
                d.a_io = b & 0x08 != 0;
                d.a_mode = mode;
                follow_if(d, 0x40, DF_TIMING);
            } else if b & 7 == 0 {
                // WR2
                d.b_io = b & 0x08 != 0;
                d.b_mode = mode;
                follow_if(d, 0x40, DF_TIMING);
            }
            return;
        }
        if b & 3 == 0 {
            // WR3
            d.int_en = b & 0x20 != 0;
            follow_if(d, 0x08, DF_MASK);
            follow_if(d, 0x10, DF_MASK);
        } else if b & 3 == 1 {
            // WR4
            follow_if(d, 0x04, DF_B_LO);
            follow_if(d, 0x08, DF_B_HI);
            follow_if(d, 0x10, DF_INTCTL);
        } else if b & 3 == 3 {
            // WR6: 명령
            match b {
                0x83 => d.enabled = false,
                0x87 => d.enabled = true,
                0xCF => {
                    d.a_cur = d.a_addr;
                    d.b_cur = d.b_addr;
                    d.cnt = 0;
                }
                0xC3 => {
                    d.enabled = false;
                    self.irq_pend &= !IRQ_DMA;
                }
                0xAB => d.int_en = true,
                0xAF => {
                    d.int_en = false;
                    self.irq_pend &= !IRQ_DMA;
                }
                0x8B => self.irq_pend &= !IRQ_DMA,
                0xBB => d.follow(DF_READMASK),
                0xA7 => d.rd_pos = 0,
                _ => {}
            }
        }
    }

    fn dma_ready(&self) -> bool {
        let d = &self.dma;
        let io_addr = if d.a_io {
            d.a_cur
        } else if d.b_io {
            d.b_cur
        } else {
            0
        };
        if io_addr == 0x0FD0 {
            return self.sasi.drq();
        }
        if io_addr == 0x0FFB {
            return self.fdc.drq(self.now, d.dir_a_to_b == d.a_io);
        }
        true
    }

    /// 버스를 쓰는 시간은 세지 않는다 (C 판도 다음 명령에서 버려짐)
    pub(crate) fn dma_run(&mut self) {
        let mut n = 0;
        while self.dma.enabled && n < 1024 && self.dma_ready() {
            let d = self.dma;
            let ((src, src_io), (dst, dst_io)) =
                if d.dir_a_to_b { ((d.a_cur, d.a_io), (d.b_cur, d.b_io)) } else { ((d.b_cur, d.b_io), (d.a_cur, d.a_io)) };
            let v = if src_io { self.io_read(src) } else { self.read(src) };
            if dst_io {
                self.io_write(dst, v);
            } else {
                self.write(dst, v);
            }
            let d = &mut self.dma;
            let step = |a: u16, mode: u8| match mode {
                1 => a.wrapping_add(1),
                0 => a.wrapping_sub(1),
                _ => a,
            };
            d.a_cur = step(d.a_cur, d.a_mode);
            d.b_cur = step(d.b_cur, d.b_mode);
            n += 1;
            // 길이 N(≠0)이면 N + 1 바이트, 0 이면 CPU 가 끌 때까지
            let fin = d.len != 0 && d.cnt == d.len;
            d.cnt = d.cnt.wrapping_add(1);
            if fin {
                d.enabled = false;
                if d.int_en && d.int_end {
                    self.irq_pend |= IRQ_DMA;
                }
                break;
            }
        }
    }

    /// DMA 읽기: 마스크로 고른 항목(상태 → 바이트 카운터 → A 주소 → B 주소)을 차례로
    fn dma_read(&mut self) -> u8 {
        let d = &mut self.dma;
        let st = if d.enabled { 0x38 } else { 0x3B };
        let m = d.rd_mask & 0x7F;
        if m == 0 || m == 1 {
            return st;
        }
        // 길이 0 블록은 마지막으로 옮긴 주소를 보임
        let addr = |d: &Dma, cur: u16, mode: u8| {
            if d.len == 0 && d.cnt != 0 {
                match mode {
                    1 => cur.wrapping_sub(1),
                    0 => cur.wrapping_add(1),
                    _ => cur,
                }
            } else {
                cur
            }
        };
        for k in 0..7 {
            let bit = (d.rd_pos + k) % 7;
            if m & (1 << bit) == 0 {
                continue;
            }
            d.rd_pos = (bit + 1) % 7;
            return match bit {
                0 => st,
                1 => d.cnt as u8,
                2 => (d.cnt >> 8) as u8,
                3 => addr(d, d.a_cur, d.a_mode) as u8,
                4 => (addr(d, d.a_cur, d.a_mode) >> 8) as u8,
                5 => addr(d, d.b_cur, d.b_mode) as u8,
                _ => (addr(d, d.b_cur, d.b_mode) >> 8) as u8,
            };
        }
        st
    }

    // ------------------------------------------------ 한자 ROM 포트 (0E80~0E82)
    fn kanji_read(&mut self, off: u16) -> u8 {
        let a = self.kanji_addr & 0xFFF0;
        let (base, first, mask) = match a {
            0x0E00..=0x0E9F => (0x0E0, 0x0E00, 0xFF),
            0x0F00..=0x109F => (0x4C0, 0x0F00, 0x1FF),
            0x1100..=0x129F => (0x2C0, 0x1100, 0x1FF),
            0x0100..=0x01FF => (0x040, 0x0100, 0xFF),
            0x0500..=0x06FF => (0x240, 0x0500, 0x1FF),
            0x0300..=0x04FF => (0x440, 0x0300, 0x1FF),
            _ => (0, a, 0),
        };
        let code = (base + (usize::from((a - first) & mask) >> 3)) << 4;
        let v = self.kanji[(code + usize::from(off) * 0x10 + usize::from(self.kanji_addr & 0xF)) & 0x1FFFF];
        if off == 1 {
            self.kanji_latch = self.kanji_latch.wrapping_add(1);
        }
        v
    }

    fn kanji_write(&mut self, off: u16, v: u8) {
        match off {
            0 => self.kanji_latch = (self.kanji_latch & 0xFF00) | u16::from(v),
            1 => self.kanji_latch = (self.kanji_latch & 0x00FF) | u16::from(v) << 8,
            2 => {
                if self.kanji_eksel & 1 == 0 && v & 1 != 0 {
                    self.kanji_addr = self.kanji_latch;
                }
                self.kanji_eksel = v & 1;
            }
            _ => {}
        }
    }

    // ------------------------------------------------ I/O 지도
    pub(crate) fn io_read(&mut self, port: u16) -> u8 {
        let turbo = self.turbo();
        if turbo && port & 0xFFFC == 0x0FD0 {
            return self.sasi.read(port & 3);
        }
        if port & 0xFFF8 == 0x0FF8 {
            return self.fdc.read(self.now, port & 7);
        }
        if port >= 0x2000 {
            return self.vram_read(port);
        }
        match port >> 8 {
            // turbo FM 보드: 0700·0701 YM2151, 0704~0707 CTC
            0x07 if turbo && self.fm_present => {
                if port & 0xFE == 0 {
                    self.fm_start();
                    self.opm.status()
                } else if port & 0xFC == 0x04 {
                    self.ctc_read(4 + usize::from(port & 3))
                } else {
                    0
                }
            }
            0x0B if turbo => self.ex_bank & 0x3F,
            0x0E if port == 0x0E03 => {
                // ROM 카드 읽기
                let Some(c) = self.cart else { return 0 };
                let i = self.cart_idx;
                c.get(usize::from(i[0]) << 16 | usize::from(i[1]) << 8 | usize::from(i[2])).copied().unwrap_or(0xFF)
            }
            0x0E if turbo && port & 0xFE == 0x80 => self.kanji_read(port & 1),
            0x14..=0x17 => self.pcg_read(port),
            0x19 => self.sub_read(),
            0x1A => self.ppi_read(port & 3),
            0x1B => self.psg_data_read(),
            0x1F => {
                if port & 0xFC == 0xA0 || port & 0xFC == 0xA8 {
                    self.ctc_read(usize::from(port & 3))
                } else if turbo && port & 0xFF == 0xF0 {
                    self.dip
                } else if turbo && port & 0xF0 == 0x80 {
                    self.dma_read()
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    pub(crate) fn io_write(&mut self, port: u16, v: u8) {
        let turbo = self.turbo();
        if turbo && port & 0xFFFC == 0x0FD0 {
            self.sasi.write(port & 3, v);
            return;
        }
        if port & 0xFFF8 == 0x0FF8 {
            self.fdc.write(self.now, port & 7, v);
            return;
        }
        if port >= 0x2000 {
            self.vram_write(port, v);
            return;
        }
        match port >> 8 {
            0x07 if turbo && self.fm_present => {
                if port & 0xFE == 0 {
                    self.fm_start();
                    self.opm.write(port & 1, v);
                } else if port & 0xFC == 0x04 {
                    self.ctc_write(4 + usize::from(port & 3), v);
                }
            }
            0x0B if turbo => self.ex_bank = v & 0x3F,
            0x0E => {
                if (0x0E00..=0x0E02).contains(&port) {
                    self.cart_idx[usize::from(port - 0x0E00)] = v;
                } else if turbo && port & 0xFC == 0x80 {
                    self.kanji_write(port & 3, v);
                }
            }
            0x10..=0x12 => self.pal[usize::from((port >> 8) - 0x10)] = v,
            0x13 => self.pri = v,
            0x14..=0x17 => self.pcg_write(port, v),
            0x18 => {
                if port == 0x1800 {
                    self.crtc_idx = v & 31;
                } else if port == 0x1801 {
                    self.crtc[usize::from(self.crtc_idx & 31)] = v;
                    if matches!(self.crtc_idx, 0 | 4 | 5 | 9) {
                        self.timing_update();
                    }
                }
            }
            0x19 => self.sub_write(v),
            0x1A => self.ppi_write(port & 3, v),
            0x1B => self.psg_data_write(v),
            0x1C => self.psg_sel = v & 15,
            0x1D => self.ram_bank = 0,
            0x1E => self.ram_bank = 0x10,
            0x1F => {
                if port & 0xFC == 0xA0 || port & 0xFC == 0xA8 {
                    self.ctc_write(usize::from(port & 3), v);
                } else if turbo && port & 0xF0 == 0xD0 {
                    self.scrn = v;
                } else if turbo && port & 0xF0 == 0x80 {
                    self.dma_write(v);
                }
            }
            _ => {}
        }
    }
}

impl Dma {
    fn follow(&mut self, what: u8) {
        if let Some(slot) = self.follow.get_mut(usize::from(self.nfollow)) {
            *slot = what;
            self.nfollow += 1;
        }
    }
}

impl Ctc {
    pub(crate) fn state(&mut self, v: &mut dyn chips::state::Visit) {
        chips::items!(v; self.ctrl, self.tc, self.cnt, self.pre, self.run, self.wait_tc, self.wait_trg);
    }
}

impl Dma {
    pub(crate) fn state(&mut self, v: &mut dyn chips::state::Visit) {
        chips::items!(v; self.follow, self.nfollow, self.fpos, self.dir_a_to_b, self.a_addr, self.b_addr, self.len, self.a_cur, self.b_cur,
            self.cnt, self.a_io, self.b_io, self.a_mode, self.b_mode, self.enabled, self.rd_mask, self.rd_pos, self.int_en, self.int_end,
            self.int_sav, self.vec);
        self.rd_pos %= 7;
        self.nfollow = self.nfollow.min(8);
    }
}
