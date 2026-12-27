//! 화면: MC6845 텍스트 + 한글 합성 + 그래픽 3면 + PCG + 팔레트. C 판 `spc1500vid.c` 를 그대로 옮김.
//! 640 x 400, 픽셀 0x00RRGGBB. 프레임 끝의 상태로 줄 단위로 그린다.

use crate::Hw;

pub const FB_W: usize = 640;
pub const FB_H: usize = 400;

/// 0 검정 1 파랑 2 빨강 3 마젠타 4 초록 5 시안 6 노랑 7 흰색
const PEN: [u32; 8] = [0x000000, 0x0000FF, 0xFF0000, 0xFF00FF, 0x00FF00, 0x00FFFF, 0xFFFF00, 0xFFFFFF];
const CHO: [u8; 30] = [1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 3, 5, 5, 0, 0, 5, 3, 3, 5, 5, 5, 0, 0, 3, 3, 5, 1];
const JONG: [u8; 30] = [0, 0, 0, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 2, 2, 2, 0, 0, 2, 2, 2, 2, 2, 2, 0, 0, 2, 2, 1, 1];

/// 위 8줄과 아래 8줄이 붙은 16점 (잉크 = 0)
fn row16(font: &[u8], at: i32) -> u16 {
    match usize::try_from(at) {
        Ok(i) if i + 16 < font.len() => u16::from(font[i]) << 8 | u16::from(font[i + 16]),
        _ => 0xFFFF,
    }
}

/// 조합형 두 바이트의 `n` 번째 줄 (0 = 잉크)
fn hangul_row(font: &[u8], a: u8, b: u8, n: usize) -> u16 {
    let h1 = i32::from((a >> 2) & 0x1F);
    let h2 = usize::from(((u16::from(a) << 3) | u16::from(b >> 5)) & 0x1F);
    let h3 = i32::from(b & 0x1F);
    let c = i32::from(CHO.get(h2).copied().unwrap_or(0));
    let j = i32::from(JONG.get(h2).copied().unwrap_or(0));
    let n = n as i32;
    let tail = i32::from(h3 != 0);
    let mut v = row16(font, 0x2000 + h1 * 32 + (c + tail - 1) * 1024 + n);
    v &= row16(font, 0x4000 + h2 as i32 * 32 + tail * 1024 + n);
    if j > 0 {
        v &= row16(font, 0x6000 + h3 * 32 + (j - 1) * 1024 + n);
    }
    v
}

pub(crate) fn render_line(s: &Hw, y: usize, line: &mut [u32; FB_W]) {
    line.fill(0);
    let cols = if s.crtc[1] != 0 { usize::from(s.crtc[1]).min(80) } else { 80 };
    let rows = if s.crtc[6] != 0 { usize::from(s.crtc[6]) } else { 25 };
    let ch = if s.crtc[9] < 15 { 8 } else { 16 }; // 문자 높이
    let start = (usize::from(s.crtc[12]) << 8 | usize::from(s.crtc[13])) & 0x7FF;
    let xscale = if cols <= 40 { 2 } else { 1 };
    let ph = rows * ch;
    let ydbl = if ph <= 200 { 2 } else { 1 };
    let sy = y / ydbl;
    if y >= FB_H || sy >= ph {
        return;
    }

    let ln400 = ch == 16 && s.crtc[4] > 20; // 400줄 모드: 팔레트 우회
    let pal_on = !ln400 && s.pal != [0; 3];
    let mut pt = [0u8; 8];
    for (j, p) in pt.iter_mut().enumerate() {
        *p = if pal_on {
            ((s.pal[0] >> j) & 1) | ((s.pal[1] >> j) & 1) << 1 | ((s.pal[2] >> j) & 1) << 2
        } else {
            j as u8
        };
    }

    let (vattr, vchar) = (&s.vram[..0x1000], &s.vram[0x1000..0x2000]);
    let (gb, gr, gg) = (&s.vram[0x2000..0x6000], &s.vram[0x6000..0xA000], &s.vram[0xA000..0xE000]);
    let (row, ra) = (sy / ch, sy % ch);
    let mut x = 0;
    let mut col = 0;
    while col < cols {
        let pos = (start + row * cols + col) & 0x7FF;
        let (attr, code) = (vattr[pos], vchar[pos]);
        let fg = attr & 7;
        let inv = attr & 0x08 != 0;
        let mut ink = 0u16; // 켜진 점 (위 비트가 왼쪽)
        let mut width = 8;
        let mut pcgv: Option<[u8; 8]> = None;
        let half = |f: u8| u16::from(!f ^ if inv { 0xFF } else { 0 }) << 8;
        if attr & 0x20 != 0 {
            let pi = (usize::from(code) * ch + ra) & 0x7FF;
            pcgv = Some(core::array::from_fn(|i| {
                let m = 0x80u8 >> i;
                u8::from(s.pcg[2][pi] & m != 0) << 2 | u8::from(s.pcg[1][pi] & m != 0) << 1 | u8::from(s.pcg[0][pi] & m != 0)
            }));
        } else if ch == 16 && code & 0x80 != 0 {
            // 한글: 두 칸
            let b = vchar[(pos + 1) & 0x7FF];
            let v = if code == 0xFA {
                let at = 0x6000 + usize::from(b) * 32 + ra;
                u16::from(s.font[at]) << 8 | u16::from(s.font[at + 16])
            } else {
                hangul_row(&s.font, code, b, ra)
            };
            ink = !v ^ if inv { 0xFFFF } else { 0 };
            width = 16;
        } else if ch == 16 {
            ink = half(s.font[0x1000 + usize::from(code) * 16 + ra]);
        } else {
            let bank = if attr & 0x40 != 0 { 0x800 } else { 0 };
            ink = half(s.font[bank + usize::from(code) * 16 + ra]);
        }
        for cell in 0..width / 8 {
            let p2 = (pos + cell) & 0x7FF;
            let goff = if ch == 16 { p2 + (ra & 7) * 0x800 + (ra >> 3) * 0x400 } else { p2 + ra * 0x800 } & 0x3FFF;
            let (bb, rr, ggn) = (gb[goff], gr[goff], gg[goff]);
            for i in 0..8 {
                let m = 0x80u8 >> i;
                let g = u8::from(ggn & m != 0) << 2 | u8::from(rr & m != 0) << 1 | u8::from(bb & m != 0);
                let (tlit, tcol) = match &pcgv {
                    Some(p) => (p[i] != 0, if p[i] == 7 { fg } else { p[i] }),
                    None => ((ink >> (15 - (cell * 8 + i))) & 1 != 0, fg),
                };
                let pen = if tlit && (s.prio >> g) & 1 == 0 { tcol } else { g };
                let rgb = PEN[usize::from(pt[usize::from(pen & 7)] & 7)];
                for _ in 0..xscale {
                    if x < FB_W {
                        line[x] = rgb;
                        x += 1;
                    }
                }
            }
        }
        col += width / 8;
    }
}
