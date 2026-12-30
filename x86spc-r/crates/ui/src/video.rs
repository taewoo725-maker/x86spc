//! 화면 모양 (모니터 색·스캔라인·가로 비율) 과 화면 저장(PNG)·소리 저장(WAV) 꼴.
//! 모니터 색·스캔라인·PNG 압축·WAV 머리는 C 판 `fe.c` `monitor_tint`·`fe_state.inc` 를 옮긴 것.

use core::fmt::Write;

use crate::canvas::*;
use crate::font::{Face, Fonts};

/// 가로 비율 (INI `Aspect`, C 판과 같은 번호. 3 정수배는 이 판에만)
pub const ASPECT_43: u8 = 0;
pub const ASPECT_FULL: u8 = 2;
pub const ASPECT_INT: u8 = 3;
/// 테두리를 잘라 내고 글자·그림 자리만 정수배로 크게 (처음 값, 이 판에만)
pub const ASPECT_CROP: u8 = 4;

/// 화면 설정
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoPrefs {
    /// 0 컬러, 1 흑백, 2 녹색, 3 호박색
    pub monitor: u8,
    /// 스캔라인 세기 0~100 % (0 = 끔)
    pub scanlines: u8,
    pub aspect: u8,
    /// 참 = 화면 저장이 보이는 화면 그대로, 거짓 = 기계 화면만
    pub shot_full: bool,
}

impl Default for VideoPrefs {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoPrefs {
    pub const fn new() -> Self {
        Self { monitor: 0, scanlines: 0, aspect: ASPECT_CROP, shot_full: true }
    }

    /// INI 한 줄. 이 설정의 것이면 참
    pub fn parse(&mut self, k: &str, v: &str) -> bool {
        let n = v.parse::<u8>().ok();
        match k {
            "Monitor" => self.monitor = n.filter(|&n| n <= 3).unwrap_or(self.monitor),
            "Scanlines" => self.scanlines = n.map_or(self.scanlines, |n| n.min(100)),
            // 1 은 C 판의 옛 "TV" (지금은 4:3 과 같음)
            "Aspect" => self.aspect = n.filter(|&n| n <= 4).map_or(self.aspect, |n| if n == 1 { ASPECT_43 } else { n }),
            "ShotFull" => self.shot_full = v != "0",
            _ => return false,
        }
        true
    }

    pub fn write(&self, w: &mut impl Write) -> core::fmt::Result {
        write!(w, "Monitor={}\r\nScanlines={}\r\nAspect={}\r\nShotFull={}\r\n", self.monitor, self.scanlines, self.aspect, u8::from(self.shot_full))
    }

    /// `0x00RRGGBB` 에 모니터 색을 입힘
    pub fn tint(&self, c: u32) -> u32 {
        if self.monitor == 0 {
            return c & 0x00FF_FFFF;
        }
        let l = (((c >> 16) & 255) * 30 + ((c >> 8) & 255) * 59 + (c & 255) * 11) / 100;
        match self.monitor {
            1 => l << 16 | l << 8 | l,
            2 => (l * 20 / 100) << 16 | l << 8 | (l * 30 / 100),
            _ => l << 16 | (l * 70 / 100) << 8,
        }
    }

    /// 그림 `sw`×`sh` 에서 보여 줄 부분 (x, y, 폭, 높이). 320×240(SPC-1000·VDP-UNIT)만 테두리가 있어 자름
    pub fn view(&self, sw: usize, sh: usize) -> (usize, usize, usize, usize) {
        if self.aspect == ASPECT_CROP && (sw, sh) == (320, 240) { (32, 24, 256, 192) } else { (0, 0, sw, sh) }
    }

    /// `mw`×`mh` 화면에서 `sw`×`sh` 그림이 놓일 자리 (x, y, 폭, 높이)
    pub fn place(&self, mw: usize, mh: usize, sw: usize, sh: usize) -> (usize, usize, usize, usize) {
        let (w, h) = match self.aspect {
            ASPECT_FULL => (mw, mh),
            ASPECT_43 if mh * 4 / 3 <= mw => (mh * 4 / 3, mh),
            ASPECT_43 => (mw, mw * 3 / 4),
            // 정수배. "테두리 없이" 는 잘라 낸 크기로 배수를 정함 (1920x1080: 256x192 의 5배 = 1280x960)
            _ => {
                let (_, _, cw, ch) = self.view(sw, sh);
                let s = (mw / cw).min(mh / ch);
                (cw * s, ch * s)
            }
        };
        ((mw - w) / 2, (mh - h) / 2, w, h)
    }

    /// 그림 `fb`(`sw`×`sh`) 를 `back`(한 줄 `stride`) 의 `r` 자리에 늘려 그림
    pub fn blit(&self, back: &mut [u32], stride: usize, r: (usize, usize, usize, usize), fb: &[u32], sw: usize, sh: usize) {
        let (x, y, w, h) = r;
        let keep = u32::from(100 - self.scanlines.min(100)) * 256 / 100;
        let (cx, cy, cw, ch) = self.view(sw, sh);
        for sy in 0..ch {
            let (top, end) = (y + sy * h / ch, y + (sy + 1) * h / ch);
            if end == top {
                continue;
            }
            let first = top * stride + x;
            let mut left = 0;
            for (sx, &px) in fb[(cy + sy) * sw + cx..][..cw].iter().enumerate() {
                let right = (sx + 1) * w / cw;
                back[first + left..first + right].fill(self.tint(px));
                left = right;
            }
            for k in 1..end - top {
                back.copy_within(first..first + w, first + k * stride);
            }
            // 스캔라인: 원본 한 줄의 마지막 출력 줄을 세기만큼 어둡게
            if self.scanlines > 0 && end - top >= 2 {
                for p in &mut back[first + (end - top - 1) * stride..][..w] {
                    *p = ((((*p & 0x00FF_00FF) * keep) >> 8) & 0x00FF_00FF) | ((((*p & 0x0000_FF00) * keep) >> 8) & 0x0000_FF00);
                }
            }
        }
    }
}

/// 화면 아래 가운데의 잠깐 알림
pub fn draw_toast(c: &mut Canvas<'_>, f: &Fonts, text: &str) {
    let k = Scale::of(c.width(), c.height());
    let p = |v: u32| k.p(v);
    let w = (f.width(Face::Regular, text, p(14)) + p(32)).min(c.width());
    let h = p(36).min(c.height());
    let (x, y) = ((c.width() - w) / 2, c.height().saturating_sub(h + p(20)));
    c.boxed(x, y, w, h, p(10), k.line(), LINE, CARD);
    f.draw(c, Face::Regular, x + p(16), y, h, text, p(14), TEXT, w.saturating_sub(p(24)));
}

// ---- PNG (8비트 RGB, zlib 고정 허프만 — LZ77 은 앞 점·윗줄만 찾음) ----

struct Bits<'a> {
    out: &'a mut [u8],
    n: usize,
    bits: u32,
    nb: u32,
    full: bool,
}

impl Bits<'_> {
    fn byte(&mut self, b: u8) {
        match self.out.get_mut(self.n) {
            Some(o) => {
                *o = b;
                self.n += 1;
            }
            None => self.full = true,
        }
    }
    /// 아래 비트부터
    fn put(&mut self, v: u32, n: u32) {
        self.bits |= v << self.nb;
        self.nb += n;
        while self.nb >= 8 {
            self.byte(self.bits as u8);
            self.bits >>= 8;
            self.nb -= 8;
        }
    }
    /// 허프만 부호는 위 비트부터
    fn huff(&mut self, code: u32, len: u32) {
        self.put(code.reverse_bits() >> (32 - len), len);
    }
    fn lit(&mut self, v: u32) {
        match v {
            0..=143 => self.huff(0x30 + v, 8),
            144..=255 => self.huff(0x190 + v - 144, 9),
            256..=279 => self.huff(v - 256, 7),
            _ => self.huff(0xC0 + v - 280, 8),
        }
    }
    fn matched(&mut self, len: u32, dist: u32) {
        const LB: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
        const LE: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
        const DB: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
        let li = LB.iter().rposition(|&b| u32::from(b) <= len).unwrap_or(0);
        self.lit(257 + li as u32);
        self.put(len - u32::from(LB[li]), u32::from(LE[li]));
        let di = DB.iter().rposition(|&b| u32::from(b) <= dist).unwrap_or(0);
        self.huff(di as u32, 5);
        let extra = if di < 4 { 0 } else { di as u32 / 2 - 1 };
        self.put(dist - u32::from(DB[di]), extra);
    }
}

fn crc32(d: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in d {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
        }
    }
    !c
}

/// `raw` 를 zlib 흐름으로. 모자라면 `None`
fn zlib(raw: &[u8], row: usize, out: &mut [u8]) -> Option<usize> {
    let mut z = Bits { out, n: 0, bits: 0, nb: 0, full: false };
    z.put(0x78, 8);
    z.put(0x01, 8);
    z.put(1, 1); // 마지막 블록
    z.put(1, 2); // 고정 허프만
    let mut i = 0;
    while i < raw.len() {
        let (mut best, mut dist) = (0, 0);
        for d in [3, row] {
            if d > i || d > 32768 {
                continue;
            }
            let lim = (raw.len() - i).min(258);
            let mut m = 0;
            while m < lim && raw[i + m] == raw[i + m - d] {
                m += 1;
            }
            if m > best {
                (best, dist) = (m, d);
            }
        }
        if best >= 3 {
            z.matched(best as u32, dist as u32);
            i += best;
        } else {
            z.lit(u32::from(raw[i]));
            i += 1;
        }
        if z.full {
            return None;
        }
    }
    z.lit(256);
    if z.nb != 0 {
        z.put(0, 8 - z.nb);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for part in raw.chunks(5000) {
        for &v in part {
            a += u32::from(v);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    for v in (b << 16 | a).to_be_bytes() {
        z.byte(v);
    }
    (!z.full).then_some(z.n)
}

/// `w`×`h` 그림(`pixel(x, y)` = `0x00RRGGBB`)을 PNG 로 `out` 에. `raw` 는 `(w*3+1)*h` 바이트 이상의 작업 자리. 돌려줌 = 파일 길이
pub fn png(w: usize, h: usize, pixel: impl Fn(usize, usize) -> u32, raw: &mut [u8], out: &mut [u8]) -> Option<usize> {
    let row = w * 3 + 1;
    let raw = raw.get_mut(..row * h)?;
    for (y, line) in raw.chunks_mut(row).enumerate() {
        line[0] = 0;
        for (x, o) in line[1..].chunks_mut(3).enumerate() {
            o.copy_from_slice(&pixel(x, y).to_be_bytes()[1..]);
        }
    }
    // 머리 8 + IHDR 25 + IDAT 머리 8, 뒤에 IDAT CRC 4 + IEND 12
    if out.len() < 57 {
        return None;
    }
    out[..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 13, 10, 26, 10]);
    let chunk = |out: &mut [u8], at: usize, kind: &[u8; 4], len: usize| {
        out[at..at + 4].copy_from_slice(&(len as u32).to_be_bytes());
        out[at + 4..at + 8].copy_from_slice(kind);
        let crc = crc32(&out[at + 4..at + 8 + len]);
        out[at + 8 + len..at + 12 + len].copy_from_slice(&crc.to_be_bytes());
        at + 12 + len
    };
    out[16..20].copy_from_slice(&(w as u32).to_be_bytes());
    out[20..24].copy_from_slice(&(h as u32).to_be_bytes());
    out[24..29].copy_from_slice(&[8, 2, 0, 0, 0]);
    let at = chunk(out, 8, b"IHDR", 13);
    let room = out.len() - at - 8 - 16;
    let n = zlib(raw, row, &mut out[at + 8..at + 8 + room])?;
    let at = chunk(out, at, b"IDAT", n);
    Some(chunk(out, at, b"IEND", 0))
}

/// WAV 머리(44 바이트): 48 kHz 16비트 모노, 표본 바이트 수 `data`
pub fn wav_header(data: u32) -> [u8; 44] {
    let mut h = *b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xBB\0\0\0\x77\x01\0\x02\0\x10\0data\0\0\0\0";
    h[4..8].copy_from_slice(&(data + 36).to_le_bytes());
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

#[cfg(test)]
mod crop_tests {
    use super::*;

    #[test]
    fn borderless_uses_whole_multiples_of_the_picture_area() {
        let v = VideoPrefs { aspect: ASPECT_CROP, ..VideoPrefs::new() };
        assert_eq!(v.view(320, 240), (32, 24, 256, 192));
        assert_eq!(v.place(1920, 1080, 320, 240), (320, 60, 1280, 960));
        assert_eq!(v.place(1366, 768, 320, 240), (171, 0, 1024, 768));
        // 테두리가 없는 그림(SPC-1500·X1)은 정수배 그대로
        assert_eq!(v.view(640, 400), (0, 0, 640, 400));
        assert_eq!(v.place(1920, 1080, 640, 400), (320, 140, 1280, 800));
    }
}
