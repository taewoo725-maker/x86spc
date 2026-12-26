// made in Kim.T.W. 수정일 : 2026-12-26
//! X86MSX 새 인터페이스 글꼴(Inter + Noto Sans KR, JetBrains Mono) — 원본 `uifont.rs`. 32 점 크기로 구운 4비트 알파 비트맵(`UIF1`)을
//! 그릴 때 필요한 크기로 면적 평균해 줄여 그린다. 파일은 원본의 `.uifz` 를 미리 풀어 둔 `.uif` (`tools/mkfonts.py`).
//!
//! `UIF1` 꼴: `"UIF1"` · em u16 · ascent u16 · line u16 · (2) · 글자 수 u32, 이어서 글자마다 16 바이트
//! `cp u32 · off u32 · w u8 · h u8 · left i8 · top i8 · adv u16(1/16 점) · (2)` (cp 오름차순), 그 뒤 비트맵.

use crate::canvas::{Canvas, Rgb, rgb};

/// 글꼴 갈래
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Regular,
    Semi,
    Bold,
    Mono,
}

/// USB 의 글꼴 파일 경로 ([`Fonts::load`] 의 인수 차례: 보통·중간 굵기·굵게·고정폭)
pub const FONT_PATHS: [&str; 4] = [
    "\\fonts\\ui400.uif",
    "\\fonts\\ui600.uif",
    "\\fonts\\ui700.uif",
    "\\fonts\\mono500.uif",
];

/// 글꼴을 쓸 수 없는 까닭
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontError {
    /// 보통 글꼴이 비어 있음 (파일 없음)
    Missing,
    /// 보통 글꼴이 `UIF1` 이 아니거나 잘림
    BadFormat,
}

const HEAD: usize = 16;
const REC: usize = 16;

/// 읽어 둔 글꼴 네 벌
#[derive(Clone, Copy)]
pub struct Fonts {
    d: [&'static [u8]; 4],
}

fn valid(d: &[u8]) -> bool {
    d.len() >= HEAD
        && d.starts_with(b"UIF1")
        && le32(d, 12) != 0
        && (le32(d, 12) as usize) <= (d.len() - HEAD) / REC
}

fn le32(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

#[derive(Clone, Copy)]
struct Glyph {
    w: u32,
    h: u32,
    left: i32,
    top: i32,
    adv: u32,
    bits: &'static [u8],
}

#[derive(Clone, Copy)]
struct Src {
    d: &'static [u8],
    em: u32,
    line: u32,
    n: usize,
}

impl Src {
    fn new(d: &'static [u8]) -> Self {
        let le16 = |o: usize| u32::from(u16::from_le_bytes([d[o], d[o + 1]]));
        Self {
            d,
            em: le16(4).max(1),
            line: le16(8),
            n: le32(d, 12) as usize,
        }
    }

    fn find(&self, cp: u32) -> Option<Glyph> {
        let d = self.d;
        let (mut lo, mut hi) = (0, self.n);
        while lo < hi {
            let m = (lo + hi) / 2;
            let o = HEAD + m * REC;
            let c = le32(d, o);
            if c < cp {
                lo = m + 1;
            } else if c > cp {
                hi = m;
            } else {
                let (w, h) = (u32::from(d[o + 8]), u32::from(d[o + 9]));
                let at = (HEAD + self.n * REC).checked_add(le32(d, o + 4) as usize)?;
                let bits = d.get(at..at.checked_add((w.div_ceil(2) * h) as usize)?)?;
                return Some(Glyph {
                    w,
                    h,
                    left: i32::from(d[o + 10] as i8),
                    top: i32::from(d[o + 11] as i8),
                    adv: u32::from(u16::from_le_bytes([d[o + 12], d[o + 13]])),
                    bits,
                });
            }
        }
        None
    }
}

impl Fonts {
    /// 글꼴 파일 내용([`FONT_PATHS`] 차례). 보통 글꼴은 꼭 있어야 하고, 나머지는 비었거나 틀리면 보통 글꼴을 대신 쓴다.
    /// `Err` 면 창을 그릴 수 없다 (부르는 쪽이 알리거나 메뉴를 막는다)
    pub fn load(
        regular: &'static [u8],
        semi: &'static [u8],
        bold: &'static [u8],
        mono: &'static [u8],
    ) -> Result<Self, FontError> {
        if regular.is_empty() {
            return Err(FontError::Missing);
        }
        if !valid(regular) {
            return Err(FontError::BadFormat);
        }
        let or = |d: &'static [u8]| if valid(d) { d } else { regular };
        Ok(Self {
            d: [regular, or(semi), or(bold), or(mono)],
        })
    }

    fn src(&self, f: Face) -> Src {
        Src::new(self.d[f as usize])
    }

    /// 글자표에 없으면 보통 글꼴에서, 거기도 없으면 `?`
    fn glyph(&self, src: &Src, cp: u32) -> Option<(Glyph, u32)> {
        if let Some(g) = src.find(cp) {
            return Some((g, src.em));
        }
        let r = self.src(Face::Regular);
        if let Some(g) = r.find(cp) {
            return Some((g, r.em));
        }
        src.find(u32::from('?')).map(|g| (g, src.em))
    }

    /// 크기 `px`(글자 크기, 화면 점)로 그릴 때의 글 폭
    pub fn width(&self, face: Face, s: &str, px: u32) -> u32 {
        let src = self.src(face);
        let sum: u32 = s
            .chars()
            .filter_map(|ch| self.glyph(&src, u32::from(ch)))
            .map(|(g, em)| g.adv * px * 16 / em)
            .sum();
        sum.div_ceil(256)
    }

    /// 높이 `h` 인 칸(윗변 `y`) 안에서 세로 가운데로 글을 그린다. 폭이 `max` 를 넘으면 뒤를 `…` 로 줄인다. 그린 폭
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &self,
        c: &mut Canvas<'_>,
        face: Face,
        x: u32,
        y: u32,
        h: u32,
        s: &str,
        px: u32,
        color: Rgb,
        max: u32,
    ) -> u32 {
        let src = self.src(face);
        let fg = rgb(color);
        let k = i64::from(px) * 256 / i64::from(src.em);
        let base = i64::from(y) * 256 + (i64::from(h) * 256 - i64::from(src.line) * k) / 2;
        let cut = self.width(face, s, px) > max;
        let limit = if cut {
            max.saturating_sub(self.width(face, "…", px))
        } else {
            max
        };
        let mut pen = i64::from(x) * 256;
        let end = |pen: i64| ((pen - i64::from(x) * 256 + 255) / 256) as u32;
        for ch in s.chars() {
            let Some((g, em)) = self.glyph(&src, u32::from(ch)) else {
                continue;
            };
            let adv = i64::from(g.adv) * i64::from(px) * 16 / i64::from(em);
            if end(pen + adv) > limit {
                break;
            }
            blit(c, &g, pen, base, px, em, fg);
            pen += adv;
        }
        if cut && let Some((g, em)) = self.glyph(&src, u32::from('…')) {
            let adv = i64::from(g.adv) * i64::from(px) * 16 / i64::from(em);
            if end(pen + adv) <= max {
                blit(c, &g, pen, base, px, em, fg);
                pen += adv;
            }
        }
        end(pen)
    }
}

/// 원본 한 점의 진하기 0~15
fn alpha(g: &Glyph, x: u32, y: u32) -> u32 {
    let b = g.bits[(y * g.w.div_ceil(2) + x / 2) as usize];
    u32::from(if x & 1 == 0 { b >> 4 } else { b & 15 })
}

/// 글자 하나를 원본 → `px/em` 배로 면적 평균해 그린다. 좌표는 1/256 화면 점
fn blit(c: &mut Canvas<'_>, g: &Glyph, x256: i64, y256: i64, px: u32, em: u32, fg: u32) {
    let k = i64::from(px) * 256 / i64::from(em);
    if g.w == 0 || g.h == 0 || k <= 0 {
        return;
    }
    let (x0, y0) = (x256 + i64::from(g.left) * k, y256 + i64::from(g.top) * k);
    let (x1, y1) = (x0 + i64::from(g.w) * k, y0 + i64::from(g.h) * k);
    for ty in y0.div_euclid(256)..=(y1 - 1).div_euclid(256) {
        for tx in x0.div_euclid(256)..=(x1 - 1).div_euclid(256) {
            let (l, t) = (tx * 256, ty * 256);
            let mut sum = 0i64;
            let mut sy = ((t - y0).max(0)) / k;
            while sy < i64::from(g.h) && y0 + sy * k < t + 256 {
                let oy = (y0 + (sy + 1) * k).min(t + 256) - (y0 + sy * k).max(t);
                let mut sx = ((l - x0).max(0)) / k;
                while sx < i64::from(g.w) && x0 + sx * k < l + 256 {
                    let ox = (x0 + (sx + 1) * k).min(l + 256) - (x0 + sx * k).max(l);
                    sum += ox * oy * i64::from(alpha(g, sx as u32, sy as u32));
                    sx += 1;
                }
                sy += 1;
            }
            let a = (sum * 255 / (15 * 256 * 256)) as u32;
            if a != 0 && tx >= 0 && ty >= 0 {
                c.blend(tx as u32, ty as u32, a.min(255), fg);
            }
        }
    }
}
