//! AY-3-8910. C 판 `x86spc1000/src/psg.c` 를 그대로 옮김 (정답지 — 표본이 같아야 한다).
//! 내부 틱 = CPU 16 T-state, 출력은 48 kHz 구간 평균.

pub const RATE: u64 = 48000;
/// 한 프레임 최대 표본 수 (보통 801)
pub const FRAME_MAX: usize = 1024;
const T_PER_TICK: u64 = 16;
const T_PER_SAMPLE_FP: u64 = 3_579_545 * 65536 / RATE;
const VOL: [i32; 16] = [0, 55, 77, 109, 155, 219, 309, 438, 619, 875, 1237, 1750, 2475, 3500, 4950, 7000];
const CLICK_LEVEL: i32 = 3000;
const REG_MASK: [u8; 16] = [0xFF, 0x0F, 0xFF, 0x0F, 0xFF, 0x0F, 0x1F, 0xFF, 0x1F, 0x1F, 0x1F, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF];

pub struct Psg {
    pub reg: [u8; 16],
    tone_cnt: [u16; 3],
    tone_out: [u8; 3],
    noise_cnt: u16,
    lfsr: u32,
    noise_out: u8,
    env_cnt: u32,
    env_step: i32,
    env_attack: i32,
    env_hold: bool,
    env_alt: bool,
    env_holding: bool,
    pub click: bool,
    /// 믹서: 음원 음량·테이프 소리 음량 0~100 (상태 파일에는 안 담음)
    pub tone_vol: u8,
    pub click_vol: u8,
    next_tick: u64,
    next_sample_fp: u64,
    sample_fp: u64,
    acc: i32,
    acc_n: i32,
    pub buf: [i16; FRAME_MAX],
    pub buf_n: usize,
}

impl Default for Psg {
    fn default() -> Self {
        Self::new()
    }
}

impl Psg {
    pub const fn new() -> Self {
        Self {
            reg: [0; 16],
            tone_cnt: [0; 3],
            tone_out: [0; 3],
            noise_cnt: 0,
            lfsr: 1,
            noise_out: 0,
            env_cnt: 0,
            env_step: 0,
            env_attack: 0,
            env_hold: false,
            env_alt: false,
            env_holding: false,
            click: false,
            tone_vol: 100,
            click_vol: 100,
            next_tick: 0,
            next_sample_fp: 0,
            sample_fp: 0,
            acc: 0,
            acc_n: 0,
            buf: [0; FRAME_MAX],
            buf_n: 0,
        }
    }

    pub fn reset(&mut self, now: u64) {
        *self = Self::new();
        self.reg[7] = 0xFF;
        self.env_restart();
        self.next_tick = now;
        self.next_sample_fp = now << 16;
    }

    pub fn state(&mut self, v: &mut dyn crate::state::Visit) {
        crate::items!(v; self.reg, self.tone_cnt, self.tone_out, self.noise_cnt, self.lfsr, self.noise_out, self.env_cnt, self.env_step,
            self.env_attack, self.env_hold, self.env_alt, self.env_holding, self.click, self.next_tick, self.next_sample_fp, self.sample_fp, self.acc, self.acc_n);
    }

    /// CPU 클럭(Hz) — `reset` 뒤에 부른다
    pub fn set_clock(&mut self, cpu_hz: u32) {
        self.sample_fp = u64::from(cpu_hz) * 65536 / RATE;
    }

    fn env_restart(&mut self) {
        let shape = self.reg[13];
        self.env_attack = if shape & 0x04 != 0 { 0x0F } else { 0 };
        if shape & 0x08 == 0 {
            self.env_hold = true;
            self.env_alt = self.env_attack != 0;
        } else {
            self.env_hold = shape & 0x01 != 0;
            self.env_alt = shape & 0x02 != 0;
        }
        self.env_step = 0x0F;
        self.env_holding = false;
        self.env_cnt = 0;
    }

    fn tick(&mut self) {
        for c in 0..3 {
            let mut period = u16::from(self.reg[c * 2]) | (u16::from(self.reg[c * 2 + 1] & 0x0F) << 8);
            if period == 0 {
                period = 1;
            }
            self.tone_cnt[c] = self.tone_cnt[c].wrapping_add(1);
            if self.tone_cnt[c] >= period {
                self.tone_cnt[c] = 0;
                self.tone_out[c] ^= 1;
            }
        }
        let np = u16::from(self.reg[6] & 0x1F).max(1);
        self.noise_cnt = self.noise_cnt.wrapping_add(1);
        if self.noise_cnt >= np * 2 {
            self.noise_cnt = 0;
            let bit = (self.lfsr ^ (self.lfsr >> 3)) & 1;
            self.lfsr = (self.lfsr >> 1) | (bit << 16);
            self.noise_out = (self.lfsr & 1) as u8;
        }
        let ep = (u32::from(self.reg[11]) | (u32::from(self.reg[12]) << 8)).max(1);
        self.env_cnt = self.env_cnt.wrapping_add(1);
        if self.env_cnt >= ep * 2 {
            self.env_cnt = 0;
            if !self.env_holding {
                self.env_step -= 1;
                if self.env_step < 0 {
                    if self.env_alt {
                        self.env_attack ^= 0x0F;
                    }
                    if self.env_hold {
                        self.env_holding = true;
                        self.env_step = 0;
                    } else {
                        self.env_step = 0x0F;
                    }
                }
            }
        }
    }

    fn level(&self) -> i32 {
        let mut sum = 0;
        let mix = self.reg[7];
        let env = ((self.env_step ^ self.env_attack) & 0x0F) as usize;
        for c in 0..3 {
            let tone = (mix >> c) & 1 != 0 || self.tone_out[c] != 0;
            let noise = (mix >> (c + 3)) & 1 != 0 || self.noise_out != 0;
            if tone && noise {
                let a = self.reg[8 + c];
                sum += VOL[if a & 0x10 != 0 { env } else { usize::from(a & 0x0F) }];
            }
        }
        sum = sum * i32::from(self.tone_vol) / 100;
        if self.click {
            sum += CLICK_LEVEL * i32::from(self.click_vol) / 100;
        }
        sum
    }

    /// `now`(CPU T-state)까지 표본 만들기
    pub fn sync(&mut self, now: u64) {
        loop {
            let sample_t = self.next_sample_fp >> 16;
            let limit = sample_t.min(now);
            while self.next_tick <= limit {
                self.tick();
                self.acc += self.level();
                self.acc_n += 1;
                self.next_tick += T_PER_TICK;
            }
            if sample_t > now {
                break;
            }
            let v = if self.acc_n != 0 { self.acc / self.acc_n } else { self.level() };
            if self.buf_n < FRAME_MAX {
                self.buf[self.buf_n] = v as i16;
                self.buf_n += 1;
            }
            self.acc = 0;
            self.acc_n = 0;
            self.next_sample_fp += if self.sample_fp != 0 { self.sample_fp } else { T_PER_SAMPLE_FP };
        }
    }

    pub fn write(&mut self, reg: u8, v: u8) {
        let r = usize::from(reg & 0x0F);
        self.write_masked(r, v & REG_MASK[r]);
    }

    fn write_masked(&mut self, r: usize, v: u8) {
        self.reg[r] = v;
        if r == 13 {
            self.env_restart();
        }
    }
}
