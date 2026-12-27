//! 타이틀의 글자: 내장 작은 점글꼴(Galmuri11, SIL OFL — `data/LICENSE-Galmuri-OFL.txt`)과 그리기.
//! X86MSX `shell::font`·`shell::overlay` 에서 타이틀이 쓰는 것만 옮김 (USB 글꼴·두 배 글꼴·바뀐 곳 기록은 없음).
//!
//! 글자표는 12바이트씩 `cp u32 · off u32 · adv u8 · bpr u8 · 0 · 0`(cp 오름차순), 비트맵은 `off` 에서 16줄 × `bpr` 바이트.

/// 글자 하나
#[derive(Clone, Copy)]
pub struct Glyph {
    pub adv: u8,
    bpr: u8,
    off: u32,
}

pub struct Font {
    tab: &'static [u8],
    bits: &'static [u8],
    /// 줄 높이
    pub height: u32,
}

const REC: usize = 12;

/// 내장 작은 글꼴 (줄 높이 16)
pub static SMALL: Font = Font { tab: include_bytes!("../data/font_small.tab"), bits: include_bytes!("../data/font_small.bits"), height: 16 };

impl Font {
    /// 코드 포인트 `cp` 의 글자 (이진 탐색)
    pub fn glyph(&self, cp: u32) -> Option<Glyph> {
        let (mut lo, mut hi) = (0usize, self.tab.len() / REC);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let r = &self.tab[mid * REC..mid * REC + REC];
            let c = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
            if c == cp {
                return Some(Glyph { off: u32::from_le_bytes([r[4], r[5], r[6], r[7]]), adv: r[8], bpr: r[9] });
            }
            if c < cp {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        None
    }

    /// 글자가 없으면 '?'
    pub fn glyph_or_q(&self, cp: u32) -> Option<Glyph> {
        self.glyph(cp).or_else(|| self.glyph(u32::from(b'?')))
    }

    fn pixel(&self, g: Glyph, r: u32, c: u32) -> bool {
        let at = g.off as usize + r as usize * usize::from(g.bpr) + (c >> 3) as usize;
        self.bits.get(at).is_some_and(|b| b & (0x80 >> (c & 7)) != 0)
    }

    /// 문자열의 가로 폭(점)
    pub fn text_width(&self, s: &str) -> u32 {
        s.chars().map(|ch| self.glyph_or_q(ch as u32).map_or(0, |g| u32::from(g.adv))).sum()
    }
}

/// 폭 `max` 에 드는 만큼만 (글자 경계에서 자름)
pub fn fit<'s>(f: &Font, s: &'s str, max: u32) -> &'s str {
    let mut w = 0;
    for (i, ch) in s.char_indices() {
        let a = f.glyph_or_q(ch as u32).map_or(0, |g| u32::from(g.adv));
        if w + a > max {
            return &s[..i];
        }
        w += a;
    }
    s
}

/// 그릴 자리 (색은 0x00RRGGBB 로 받고, `bgr` 이 아니면 빨강·파랑을 바꿔 넣는다)
pub struct Canvas<'a> {
    pub buf: &'a mut [u32],
    pub w: u32,
    pub h: u32,
    pub bgr: bool,
}

impl Canvas<'_> {
    fn px(&self, rgb: u32) -> u32 {
        if self.bgr { rgb } else { ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF) }
    }

    pub fn fill_rect(&mut self, x: u32, y: u32, w: u32, h: u32, rgb: u32) {
        let v = self.px(rgb);
        let (x1, y1) = (x.saturating_add(w).min(self.w), y.saturating_add(h).min(self.h));
        if x >= x1 {
            return;
        }
        for yy in y..y1 {
            self.buf[(yy * self.w + x) as usize..(yy * self.w + x1) as usize].fill(v);
        }
    }

    /// 배율 `sc` 로 글을 쓴다. 쓴 폭을 돌려준다.
    #[allow(clippy::too_many_arguments)]
    pub fn text_s(&mut self, f: &Font, x: u32, y: u32, s: &str, fg: u32, bg: Option<u32>, sc: u32) -> u32 {
        let mut w = 0;
        for ch in s.chars() {
            let Some(g) = f.glyph_or_q(ch as u32) else { continue };
            let gw = u32::from(g.adv) * sc;
            if let Some(b) = bg {
                self.fill_rect(x + w, y, gw, f.height * sc, b);
            }
            for r in 0..f.height {
                for c in 0..u32::from(g.adv) {
                    if f.pixel(g, r, c) {
                        self.fill_rect(x + w + c * sc, y + r * sc, sc, sc, fg);
                    }
                }
            }
            w += gw;
        }
        w
    }
}
