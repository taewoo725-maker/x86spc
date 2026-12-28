//! X1 데이터 레코더와 .tap (8000 Hz 1비트 파형, 바이트 안은 MSB 먼저). C 판 `x1.c`·`x1bridge.c` 의 카세트 부분.
//! 형식: 새 'TAPE' 머리(속도 0x1C, 데이터 0x28~) 또는 옛 형식(앞 4바이트가 속도).

use crate::CPU_HZ;

pub(crate) fn le32(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

/// 레코더. `cmd` = 보조 CPU 명령 (1 정지, 2 재생, 3·5 빨리감기, 4·6 되감기, 0A 녹음)
pub struct Cassette {
    /// 테이프 버퍼 (전체 길이가 녹음할 수 있는 용량)
    pub(crate) img: Option<&'static mut [u8]>,
    pub(crate) len: usize,
    pub(crate) off: usize,
    pub(crate) rate: u32,
    pub(crate) writable: bool,
    /// 재생 위치 (샘플 번호)
    pub pos: u64,
    pub(crate) acc: u64,
    pub(crate) input: bool,
    pub motor: bool,
    pub cmd: u8,
    pub(crate) test: bool,
    pub(crate) dirty: bool,
}

impl Cassette {
    pub(crate) fn empty() -> Self {
        Self { img: None, len: 0, off: 0, rate: 0, writable: false, pos: 0, acc: 0, input: false, motor: false, cmd: 0, test: false, dirty: false }
    }

    pub fn inserted(&self) -> bool {
        self.img.is_some()
    }

    /// 전체 샘플 수
    pub fn bits(&self) -> u64 {
        if self.inserted() && self.len > self.off { (self.len - self.off) as u64 * 8 } else { 0 }
    }

    /// 꽂힌 테이프의 내용 (녹음한 것 포함)
    pub fn image(&self) -> &[u8] {
        self.img.as_deref().map_or(&[], |d| &d[..self.len])
    }

    /// `buf[..len]` 이 테이프 파일. `len` 0 이면 빈 테이프를 만든다. 아날로그 녹음(8000 Hz 초과)은 파형을 다시 만든다.
    pub(crate) fn insert(&mut self, buf: &'static mut [u8], mut len: usize, writable: bool) -> Result<(), &'static mut [u8]> {
        if len > buf.len() {
            return Err(buf);
        }
        if len == 0 && writable && buf.len() > 0x28 {
            buf[..0x28].fill(0);
            buf[..4].copy_from_slice(b"TAPE");
            buf[0x1C..0x20].copy_from_slice(&8000u32.to_le_bytes());
            len = 0x28;
        }
        if len > 0x28 {
            len = regen(&mut buf[..len]);
        }
        if len < 8 {
            return Err(buf);
        }
        let (rate, off) = if len >= 0x28 && buf.starts_with(b"TAPE") { (le32(buf, 0x1C), 0x28) } else { (le32(buf, 0), 4) };
        if !(1000..=48000).contains(&rate) {
            return Err(buf);
        }
        self.eject();
        self.img = Some(buf);
        self.len = len;
        self.off = off;
        self.rate = rate;
        self.writable = writable;
        Ok(())
    }

    pub(crate) fn eject(&mut self) -> Option<&'static mut [u8]> {
        self.len = 0;
        self.off = 0;
        self.rate = 0;
        self.writable = false;
        self.pos = 0;
        self.acc = 0;
        self.input = false;
        self.motor = false;
        self.dirty = false;
        self.img.take()
    }

    pub(crate) fn set_pos(&mut self, s: u64) {
        self.pos = s.min(self.bits());
        self.acc = 0;
    }

    pub(crate) fn command(&mut self, cmd: u8) {
        self.cmd = cmd;
        // 테이프가 없으면 명령 번호만 기억
        if !self.inserted() {
            return;
        }
        match cmd {
            0x01 => {
                self.motor = false;
                self.test = true;
            }
            0x02 | 0x0A => self.motor = true,
            0x03..=0x06 => self.motor = false,
            _ => {}
        }
    }

    /// `cycles` T-state 진행. `out` = 녹음할 비트 (8255 포트 C bit0)
    #[inline]
    pub(crate) fn advance(&mut self, cycles: u32, out: bool) {
        if self.img.is_none() {
            self.input = false;
            return;
        }
        if !self.motor && !(3..=6).contains(&self.cmd) {
            self.input = false;
            return;
        }
        self.run(cycles, out);
    }

    fn run(&mut self, cycles: u32, out: bool) {
        let n = self.bits();
        let hz = u64::from(CPU_HZ);
        let step = u64::from(cycles) * u64::from(self.rate);
        if self.motor && self.cmd == 0x0A {
            self.acc += step;
            let s = self.acc / hz;
            self.acc %= hz;
            self.input = false;
            let cap = match (&self.img, self.writable) {
                (Some(d), true) => d.len(),
                _ => 0,
            };
            for _ in 0..s {
                let bi = self.off + (self.pos >> 3) as usize;
                if bi >= cap {
                    return;
                }
                let Some(d) = self.img.as_deref_mut() else { return };
                if self.len <= bi {
                    d[self.len..=bi].fill(0);
                    self.len = bi + 1;
                }
                let m = 0x80u8 >> (self.pos & 7);
                if out {
                    d[bi] |= m;
                } else {
                    d[bi] &= !m;
                }
                self.dirty = true;
                self.pos += 1;
            }
            return;
        }
        if self.motor {
            self.acc += step;
            self.pos = (self.pos + self.acc / hz).min(n);
            self.acc %= hz;
        } else if (3..=6).contains(&self.cmd) {
            // 감기: 16 배속
            self.acc += step * 16;
            let s = self.acc / hz;
            self.acc %= hz;
            if self.cmd == 3 || self.cmd == 5 {
                self.pos += s;
                if self.pos >= n {
                    self.pos = n;
                    self.cmd = 1;
                }
            } else if self.pos <= s {
                self.pos = 0;
                self.cmd = 1;
            } else {
                self.pos -= s;
            }
        }
        self.input = false;
        if self.motor
            && self.pos < n
            && let Some(d) = self.img.as_deref()
        {
            self.input = (d[self.off + (self.pos >> 3) as usize] >> (7 - (self.pos & 7))) & 1 != 0;
        }
    }

    /// 녹음으로 바뀐 'TAPE' 머리의 샘플 수를 고침
    pub(crate) fn update_header(&mut self) {
        let len = self.len;
        if let Some(d) = self.img.as_deref_mut()
            && len >= 0x28
            && d.starts_with(b"TAPE")
        {
            d[0x20..0x24].copy_from_slice(&(((len - 0x28) * 8) as u32).to_le_bytes());
        }
    }
}

struct RunReader {
    off: usize,
    n: u64,
    pos: u64,
    rate: u32,
    peek: Option<(u8, f64)>,
}

impl RunReader {
    fn bit_at(&self, d: &[u8], i: u64) -> u8 {
        (d[self.off + (i >> 3) as usize] >> (7 - (i & 7))) & 1
    }

    /// 같은 값이 이어지는 구간 하나 (값, µs)
    fn raw(&mut self, d: &[u8]) -> Option<(u8, f64)> {
        if let Some(p) = self.peek.take() {
            return Some(p);
        }
        if self.pos >= self.n {
            return None;
        }
        let b = self.bit_at(d, self.pos);
        let mut k = 0u64;
        while self.pos < self.n && self.bit_at(d, self.pos) == b {
            self.pos += 1;
            k += 1;
        }
        Some((b, k as f64 * 1e6 / f64::from(self.rate)))
    }

    /// 40 µs 보다 짧은 잡음 펄스는 앞뒤 구간에 합침
    fn clean(&mut self, d: &[u8]) -> Option<f64> {
        let (a, mut au) = self.raw(d)?;
        while let Some((b, bu)) = self.raw(d) {
            if bu >= 40.0 {
                self.peek = Some((b, bu));
                break;
            }
            if let Some((c, cu)) = self.raw(d) {
                if c == a {
                    au += bu + cu;
                    continue;
                }
                self.peek = Some((c, cu));
            }
            au += bu;
        }
        Some(au)
    }
}

/// 아날로그 녹음을 1비트로 바꾼 .tap(8000 Hz 보다 높음)은 펄스 폭이 흔들려 IPL 이 체크섬을 못 맞춤. 펄스를 다시 세어
/// 이상적인 8000 Hz 파형으로 제자리에서 다시 만든다. 새 길이를 돌려줌 (8000 Hz 이하·형식 오류는 그대로).
pub fn regen(data: &mut [u8]) -> usize {
    let len = data.len();
    let (rate, off) = if len >= 0x28 && data.starts_with(b"TAPE") {
        (le32(data, 0x1C), 0x28)
    } else if len > 8 {
        (le32(data, 0), 4)
    } else {
        return len;
    };
    if rate <= 8000 || rate > 48000 {
        return len;
    }
    // 중간에 포기하면 원본이 남아야 하므로 먼저 쓰지 않고 한 번 돌려 본다 (쓰는 곳은 늘 읽는 곳 뒤라 두 번의 결과가 같음)
    let Some(wp) = regen_pass(data, off, rate, false) else { return len };
    let nbytes = wp.div_ceil(8) as usize;
    if nbytes < 16 {
        return len;
    }
    regen_pass(data, off, rate, true);
    for i in wp..nbytes as u64 * 8 {
        data[off + (i >> 3) as usize] &= !(0x80 >> (i & 7));
    }
    if off == 0x28 {
        data[0x1C..0x20].copy_from_slice(&8000u32.to_le_bytes());
        data[0x20..0x24].copy_from_slice(&(wp as u32).to_le_bytes());
    } else {
        data[..4].copy_from_slice(&8000u32.to_le_bytes());
    }
    off + nbytes
}

/// [`regen`] 의 한 번. 만든 비트 수 (파형이 읽는 곳을 앞지르면 `None`). `write` 가 거짓이면 `data` 를 바꾸지 않음
fn regen_pass(data: &mut [u8], off: usize, rate: u32, write: bool) -> Option<u64> {
    const QN: usize = 96;
    const WIN: usize = 64;
    let len = data.len();
    let mut r = RunReader { off, n: (len - off) as u64 * 8, pos: 0, rate, peek: None };
    let mut wp = 0u64;
    let mut ok = true;
    let mut put = |d: &mut [u8], read_pos: u64, v: bool, ok: &mut bool| {
        let i = wp;
        wp += 1;
        if (i >> 3) >= (read_pos >> 3) || (i >> 3) >= (len - off) as u64 {
            *ok = false;
        } else if *ok && write {
            let at = off + (i >> 3) as usize;
            if v {
                d[at] |= 0x80 >> (i & 7);
            } else {
                d[at] &= !(0x80 >> (i & 7));
            }
        }
    };
    let mut q = [0.0f64; QN];
    let (mut qh, mut qn, mut since) = (0usize, 0usize, 1u32 << 30);
    loop {
        while qn < QN {
            let Some(u) = r.clean(data) else { break };
            q[(qh + qn) % QN] = u;
            qn += 1;
        }
        if qn == 0 || !ok {
            break;
        }
        let u0 = q[qh];
        if u0 > 1500.0 {
            // 무음·긴 구간: 시간에 비례해 낮음으로
            let k = (u0 * 8000.0 / 1e6) as u64;
            for _ in 0..k {
                if !ok {
                    break;
                }
                put(data, r.pos, false, &mut ok);
            }
            qh = (qh + 1) % QN;
            qn -= 1;
            since = 1 << 30;
            continue;
        }
        if since >= 32 {
            // 정렬 점검: 짝의 두 폭이 더 비슷한 쪽
            let mut n = 0;
            while n < WIN && n < qn && q[(qh + n) % QN] <= 1500.0 {
                n += 1;
            }
            if n >= 8 {
                let (mut s0, mut s1) = (0.0f64, 0.0f64);
                for i in 0..n - 1 {
                    let mut d = q[(qh + i) % QN] - q[(qh + i + 1) % QN];
                    if d < 0.0 {
                        d = -d;
                    }
                    if i & 1 != 0 {
                        s1 += d;
                    } else {
                        s0 += d;
                    }
                }
                if s1 < s0 * 0.8 {
                    qh = (qh + 1) % QN;
                    qn -= 1;
                    since = 0;
                    continue;
                }
            }
            since = 0;
        }
        if qn < 2 {
            break;
        }
        let u1 = q[(qh + 1) % QN];
        let bit;
        if u1 > 1500.0 {
            bit = u0 > 190.0;
            qh = (qh + 1) % QN;
            qn -= 1;
        } else {
            bit = (u0 + u1) * 0.5 > 190.0;
            qh = (qh + 2) % QN;
            qn -= 2;
        }
        // 한 비트 = 낮음 w + 높음 w
        for level in [false, true] {
            put(data, r.pos, level, &mut ok);
            if bit {
                put(data, r.pos, level, &mut ok);
            }
        }
        since += 1;
    }
    ok.then_some(wp)
}

/// WAV(PCM 8·16비트) → X1 .tap('TAPE' 머리 + 8000 Hz 1비트 파형)을 `out` 에. 바이트 수 (못 읽으면 `None`)
pub fn wav_to_tap(d: &[u8], out: &mut [u8]) -> Option<usize> {
    let n = d.len();
    if n < 44 || &d[..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return None;
    }
    let le16 = |at: usize| u16::from_le_bytes([d[at], d[at + 1]]);
    let (mut pos, mut dlen, mut doff, mut rate) = (12usize, 0usize, 0usize, 0u32);
    let (mut ch, mut bits, mut fmt) = (0u16, 0u16, 0u16);
    while pos + 8 <= n {
        let sz = le32(d, pos + 4) as usize;
        if &d[pos..pos + 4] == b"fmt " && pos + 24 <= n {
            fmt = le16(pos + 8);
            ch = le16(pos + 10);
            rate = le32(d, pos + 12);
            bits = le16(pos + 22);
        } else if &d[pos..pos + 4] == b"data" {
            doff = pos + 8;
            dlen = sz.min(n - doff);
            break;
        }
        pos = pos.saturating_add(8 + sz + (sz & 1));
    }
    if fmt != 1 || ch < 1 || rate < 1000 || (bits != 8 && bits != 16) || doff == 0 {
        return None;
    }
    let ba = usize::from(ch) * usize::from(bits / 8);
    let nbits = (dlen / ba) as u64 * 8000 / u64::from(rate);
    let size = 0x28 + nbits.div_ceil(8) as usize;
    if size > out.len() || nbits < 64 {
        return None;
    }
    let out = &mut out[..size];
    out.fill(0);
    out[..4].copy_from_slice(b"TAPE");
    out[0x1C..0x20].copy_from_slice(&8000u32.to_le_bytes());
    out[0x20..0x24].copy_from_slice(&(nbits as u32).to_le_bytes());
    let mut level = false;
    let thr = if bits == 16 { 1638 } else { 6 };
    for k in 0..nbits {
        let at = doff + (k * u64::from(rate) / 8000) as usize * ba;
        let v = if bits == 16 { i32::from(le16(at) as i16) } else { i32::from(d[at]) - 128 };
        if v > thr {
            level = true;
        } else if v < -thr {
            level = false;
        }
        if level {
            out[0x28 + (k >> 3) as usize] |= 0x80 >> (k & 7);
        }
    }
    Some(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 다시 만든 파형이 읽는 곳을 앞지르면 포기하고 원본을 그대로 둠
    #[test]
    fn regen_giving_up_leaves_the_buffer() {
        let mut d = std::vec![0u8; 0x28 + 4096];
        d[..4].copy_from_slice(b"TAPE");
        d[0x1C..0x20].copy_from_slice(&8001u32.to_le_bytes());
        // 높음 2 + 낮음 13 (긴 구간): 만든 파형이 샘플 하나씩 길어진다
        for i in 0..4096 * 8 {
            if i % 15 < 2 {
                d[0x28 + i / 8] |= 0x80 >> (i % 8);
            }
        }
        let before = d.clone();
        assert_eq!(regen(&mut d), before.len());
        assert!(d == before, "원본이 바뀜");
    }
}
