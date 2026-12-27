//! 카세트. 신호 규격은 SPC-1000 과 같아 `spc-core/src/tape.rs` 를 복사했다 (그쪽의 진행 함수가 크레이트 밖에서 안 보임).
//! 비트 = 낮음 구간 + 높음 구간. 더한 것: [`Tape::pos_bytes`]·[`Tape::set_pos_bytes`].

const LOW: [i64; 2] = [945, 1785];
const HIGH: [i64; 2] = [903, 1743];
const REC_THRESHOLD: u64 = 1320;
const CAS_HEADER: u64 = 16;
/// 읽을 때 소리를 내는 시간: 테이프를 넣거나 되감은 뒤 처음 2초만 (머리 신호음)
const MONITOR_T: i64 = 2 * crate::CPU_HZ as i64;
/// 녹음 임시 칸
pub const REC_CAP: usize = 1024;

pub struct Tape {
    image: &'static [u8],
    /// .tap (바이트 하나 = 비트 하나) 이면 참, 아니면 .cas (16바이트 머리 + MSB 먼저)
    tap: bool,
    pub bit: u64,
    high: bool,
    left: i64,
    cur: usize,
    /// 입력 레벨 (PSG R14 bit7)
    pub input: bool,
    pub motor: bool,
    /// 재생 신호가 소리(click)를 켜 둔 상태
    pub(crate) monitor_on: bool,
    /// 넣은 뒤 테이프가 돈 시간 (T), [`MONITOR_T`] 를 넘으면 소리를 끔. 상태 파일에는 안 담음
    pub(crate) heard: i64,
    rec: [u8; REC_CAP],
    rec_n: usize,
    rec_acc: u8,
    rec_acc_n: u32,
    rec_rise: u64,
    rec_level: bool,
}

impl Default for Tape {
    fn default() -> Self {
        Self::new()
    }
}

impl Tape {
    pub const fn new() -> Self {
        Self {
            image: &[],
            tap: false,
            bit: 0,
            high: false,
            left: 0,
            cur: 0,
            input: false,
            motor: false,
            monitor_on: false,
            heard: 0,
            rec: [0; REC_CAP],
            rec_n: 0,
            rec_acc: 0,
            rec_acc_n: 0,
            rec_rise: 0,
            rec_level: false,
        }
    }

    /// 테이프 그림 자체는 담지 않는다 (앱이 같은 테이프를 넣어 둔다). 다른 테이프면 위치만 맞춰 봄
    pub(crate) fn state(&mut self, v: &mut dyn chips::state::Visit) {
        chips::items!(v; self.bit, self.high, self.left, self.cur, self.input, self.motor, self.monitor_on, self.rec, self.rec_n,
            self.rec_acc, self.rec_acc_n, self.rec_rise, self.rec_level);
        self.cur &= 1;
        self.rec_n = self.rec_n.min(REC_CAP);
        self.bit = self.bit.min(self.total_bits());
    }

    pub(crate) fn stop(&mut self) {
        self.motor = false;
        self.input = false;
        self.monitor_on = false;
        self.rec_n = 0;
        self.rec_acc = 0;
        self.rec_acc_n = 0;
        self.rec_level = false;
    }

    /// 이미지를 꽂음(처음부터). 빈 조각 = 뺌
    pub fn insert(&mut self, image: &'static [u8]) {
        self.image = image;
        self.tap = !image.starts_with(b"SPC-1000") && !image.is_empty() && image.iter().take(64).all(|&b| b == b'0' || b == b'1');
        self.bit = 0;
        self.high = false;
        self.left = 0;
        self.input = false;
        self.heard = 0;
        if self.total_bits() > 0 {
            self.start_bit();
        }
    }

    /// 지금 위치 (파일 바이트 번호)
    pub fn pos_bytes(&self) -> u64 {
        if self.tap { self.bit } else { CAS_HEADER + (self.bit >> 3) }
    }

    /// 파일 바이트 번호로 감음
    pub fn set_pos_bytes(&mut self, pos: u64) {
        let bit = if self.tap { pos } else { pos.saturating_sub(CAS_HEADER).saturating_mul(8) };
        let total = self.total_bits();
        if bit < self.bit {
            self.heard = 0; // 되감음
        }
        self.bit = bit.min(total);
        self.input = false;
        if self.bit < total {
            self.start_bit();
        } else {
            self.high = false;
            self.left = 0;
        }
    }

    pub fn total_bits(&self) -> u64 {
        let n = self.image.len() as u64;
        if self.tap { n } else { n.saturating_sub(CAS_HEADER) * 8 }
    }

    fn start_bit(&mut self) {
        let b = if self.tap {
            self.image[self.bit as usize] & 1
        } else {
            (self.image[(CAS_HEADER + (self.bit >> 3)) as usize] >> (7 - (self.bit & 7))) & 1
        };
        self.cur = usize::from(b);
        self.high = false;
        self.left = LOW[self.cur];
    }

    /// `cycles` 만큼 감음. 소리 모니터가 바뀌어야 하면 참 (레벨은 `monitor_on`)
    #[inline]
    pub(crate) fn advance(&mut self, mut cycles: i64) -> bool {
        if !self.motor || self.image.is_empty() {
            return false;
        }
        let total = self.total_bits();
        self.heard = self.heard.saturating_add(cycles);
        while cycles > 0 && self.bit < total {
            if self.left > cycles {
                self.left -= cycles;
                break;
            }
            cycles -= self.left;
            if self.high {
                self.bit += 1;
                if self.bit >= total {
                    self.left = 0;
                    break;
                }
                self.start_bit();
            } else {
                self.high = true;
                self.left = HIGH[self.cur];
            }
            self.input = self.high;
        }
        if self.bit >= total {
            self.input = false;
        }
        let level = self.input && self.heard <= MONITOR_T;
        if level != self.monitor_on && (self.bit < total || self.monitor_on) {
            self.monitor_on = level;
            return true;
        }
        false
    }

    /// 녹음: 모터가 켜진 동안 출력 비트의 높음 폭으로 비트를 해독
    pub(crate) fn record_edge(&mut self, level: bool, now: u64) {
        if !self.motor {
            self.rec_level = level;
            return;
        }
        if level && !self.rec_level {
            self.rec_rise = now;
        } else if !level && self.rec_level {
            self.rec_acc = (self.rec_acc << 1) | u8::from(now - self.rec_rise > REC_THRESHOLD);
            self.rec_acc_n += 1;
            if self.rec_acc_n == 8 {
                if self.rec_n < REC_CAP {
                    self.rec[self.rec_n] = self.rec_acc;
                    self.rec_n += 1;
                }
                self.rec_acc = 0;
                self.rec_acc_n = 0;
            }
        }
        self.rec_level = level;
    }

    /// 녹음된 바이트를 가져감. 모터가 꺼져 있으면 남은 비트를 0 으로 채워 마저 내놓음
    pub fn take_recorded(&mut self, out: &mut [u8]) -> usize {
        if !self.motor {
            if self.rec_acc_n > 0 && self.rec_n < REC_CAP {
                self.rec[self.rec_n] = self.rec_acc << (8 - self.rec_acc_n);
                self.rec_n += 1;
            }
            self.rec_acc = 0;
            self.rec_acc_n = 0;
        }
        let n = self.rec_n.min(out.len());
        out[..n].copy_from_slice(&self.rec[..n]);
        self.rec.copy_within(n..self.rec_n, 0);
        self.rec_n -= n;
        n
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn 위치를_바이트로_옮김() {
        static CAS: [u8; 26] = *b"SPC-1000.CASfmt\0\x80\0\0\0\0\0\0\0\0\0";
        let mut t = Tape::new();
        t.insert(&CAS);
        assert_eq!(t.total_bits(), 80);
        t.set_pos_bytes(18);
        assert_eq!((t.bit, t.pos_bytes()), (16, 18));
        t.set_pos_bytes(1000);
        assert_eq!((t.bit, t.pos_bytes()), (80, 26));
    }
}
