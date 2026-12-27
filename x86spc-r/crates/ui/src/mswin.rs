//! 카세트·디스크 창(`tape`·`disk`)이 쓰는 X86MSX 식 도움 함수: 창 틀(왼쪽 위로 비껴 깔 수 있음)·짧은 글·그리기 이름

use crate::canvas::{self, Canvas, Rgb, SHADOW as SH};
use crate::font::{Face, Fonts};

pub(crate) use crate::canvas::{ACC, CARD, HEADBG, LINE, MUTED, OK, ON_ACC, STRIPES, Scale, TEXT, THUMB};

pub(crate) const WARNTXT: Rgb = [0xff, 0xd0, 0x7a];
/// 파일 고르기 창 뒤에 깔 때 비끼는 만큼
pub(crate) const CASCADE: (u32, u32) = (20, 30);

/// 화면 글은 한국어만
pub(crate) fn pick<'a>(ko: &'a str, _en: &'a str, _ja: &'a str) -> &'a str {
    ko
}

pub(crate) fn rect(c: &mut Canvas<'_>, x: u32, y: u32, w: u32, h: u32, col: Rgb) {
    c.fill(x, y, w, h, col);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn rrect(c: &mut Canvas<'_>, x: u32, y: u32, w: u32, h: u32, r: u32, col: Rgb) {
    c.rrect(x, y, w, h, r, col);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn boxed(c: &mut Canvas<'_>, x: u32, y: u32, w: u32, h: u32, r: u32, t: u32, line: canvas::Rgb, fill: Rgb) {
    c.boxed(x, y, w, h, r, t, line, fill);
}

/// 힙 없는 짧은 글 (넘치면 글자 경계에서 자름)
#[derive(Clone, Copy)]
pub struct Txt<const N: usize> {
    b: [u8; N],
    n: usize,
}

impl<const N: usize> Default for Txt<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Txt<N> {
    pub const fn new() -> Self {
        Self { b: [0; N], n: 0 }
    }

    pub fn push(&mut self, s: &str) -> &mut Self {
        for ch in s.chars() {
            let l = ch.len_utf8();
            if self.n + l > N {
                break;
            }
            ch.encode_utf8(&mut self.b[self.n..self.n + l]);
            self.n += l;
        }
        self
    }

    pub fn num(&mut self, mut v: u64) -> &mut Self {
        let mut d = [0u8; 20];
        let mut i = d.len();
        loop {
            i -= 1;
            d[i] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        self.push(core::str::from_utf8(&d[i..]).unwrap_or(""))
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
}

pub(crate) struct Win {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub title_end: u32,
}

/// 창 틀: `size` 는 1280×800 기준, `shift` 만큼 왼쪽 위로 비낌. 아래에 키 칩 줄
pub(crate) fn window(c: &mut Canvas<'_>, f: &Fonts, k: Scale, size: (u32, u32), shift: (u32, u32), title: &str, hints: &[(&str, &str)]) -> Win {
    let p = |v: u32| k.p(v);
    let t = k.line();
    let (w, h) = (p(size.0).min(c.width()), p(size.1).min(c.height()));
    let (x, y) = (((c.width() - w) / 2).saturating_sub(p(shift.0)), ((c.height() - h) / 2).saturating_sub(p(shift.1)));
    c.rrect(x + p(6), y + p(12), w, h, p(14), SH);
    c.boxed(x, y, w, h, p(14), t, LINE, CARD);
    let hh = p(52);
    for (i, col) in STRIPES.iter().enumerate() {
        c.rrect(x + p(24) + p(6 * i as u32), y + (hh - p(28)) / 2, p(4), p(28), p(2), *col);
    }
    let (lx, lw) = (x + p(24), w.saturating_sub(p(48)));
    let tx = x + p(24 + 22 + 12);
    let tw = f.draw(c, Face::Bold, tx, y, hh, title, p(17), TEXT, lw);
    c.fill(lx, y + hh, lw, t, LINE);
    let kh = p(28);
    let cmd_y = (y + h).saturating_sub(kh + p(18));
    c.fill(lx, cmd_y, lw, t, LINE);
    let mut kx = lx;
    let ky = cmd_y + p(9);
    for (key, desc) in hints {
        let kw = f.width(Face::Mono, key, p(11)) + p(16);
        let bh = p(20);
        c.rrect(kx, ky + (kh - bh) / 2, kw, bh, p(6), HEADBG);
        f.draw(c, Face::Mono, kx + p(8), ky + (kh - bh) / 2, bh, key, p(11), MUTED, kw);
        kx += kw + p(6);
        let room = (lx + lw).saturating_sub(kx);
        kx += f.draw(c, Face::Regular, kx, ky, kh, desc, p(12), MUTED, room) + p(16);
    }
    Win { x, y, w, h, title_end: tx + tw }
}
