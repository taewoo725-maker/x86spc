//! 화면 (HD6845 텍스트 + 속성 + PCG + 그래픽 3면 + 팔레트 + 우선순위). C 판 `x1vid.c`.
//! 640 x 400, 픽셀 = `u32` 0x00RRGGBB. 200줄 모드는 줄을 두 번, 40열 모드는 가로 두 배.
//!
//! - 글자 RAM: 속성·글자 코드 주소 = (R12:R13 + 행*열수 + 열) & 0x7FF
//! - 속성: bit0 파랑 1 빨강 2 초록(글자색), 3 반전, 4 깜박임, 5 PCG, 6 세로 두 배, 7 가로 두 배
//! - 그래픽 색 번호 g = G<<2|R<<1|B → 팔레트 레지스터(B 1000, R 1100, G 1200)의 bit g
//! - 우선순위(1300): 색 번호 g 의 bit 가 서 있으면 그래픽이 글자 위

use crate::{Hw, Model, ROM_ANK16, ROM_KANJI};

pub const WIDTH: usize = 640;
pub const HEIGHT: usize = 400;

/// 0 검정 1 파랑 2 빨강 3 마젠타 4 초록 5 시안 6 노랑 7 흰색
const PEN: [u32; 8] = [0x000000, 0x0000FF, 0xFF0000, 0xFF00FF, 0x00FF00, 0x00FFFF, 0xFFFF00, 0xFFFFFF];

/// 화면 한 줄 (`y` = 0~399)
pub(crate) fn render_line(x: &Hw, y: usize, line: &mut [u32; WIDTH]) {
    let cols = if x.crtc[1] != 0 { usize::from(x.crtc[1]).min(80) } else { 80 };
    let rows = if x.crtc[6] != 0 { usize::from(x.crtc[6]) } else { 25 };
    let ch = usize::from(x.crtc[9]) + 1;
    let start = (usize::from(x.crtc[12]) << 8 | usize::from(x.crtc[13])) & 0x7FF;
    let xscale = if cols <= 40 { 2 } else { 1 };
    let ph = rows * ch;
    let ydbl = if ph <= 200 { 2 } else { 1 };
    let pal_on = (x.pal[0] | x.pal[1] | x.pal[2]) != 0;
    let pt: [u8; 8] = core::array::from_fn(|j| {
        if pal_on { ((x.pal[0] >> j) & 1) | (((x.pal[1] >> j) & 1) << 1) | (((x.pal[2] >> j) & 1) << 2) } else { j as u8 }
    });
    let sy = y / ydbl;
    if y >= HEIGHT || sy >= ph {
        line.fill(0);
        return;
    }
    let (row, ra) = (sy / ch, sy % ch);
    let fl = ra.min(7);
    let mut px = 0;
    // 400줄(문자 16줄)은 8x16 글꼴 ROM, 없으면 8줄 글꼴을 두 배로
    let use16 = ch > 8 && x.roms_loaded & ROM_ANK16 != 0;
    let blink_off = (x.frame_count >> 4) & 1 != 0;
    let bank = usize::from((x.scrn >> 3) & 1);
    let [gb, gr, gg] = &x.gram[bank];
    // 그래픽은 200줄: 문자 높이가 16줄이면 그래픽 한 줄을 두 줄에
    let gl = (ra * 8 / ch) & 7;
    let kanji_on = x.model == Model::X1Turbo && x.roms_loaded & ROM_KANJI == ROM_KANJI;
    let (mut pattr, mut pcode) = (0u8, 0u8);
    let mut second = false;
    for col in 0..cols {
        let pos = (start + row * cols + col) & 0x7FF;
        let (mut attr, mut code) = (x.avram[pos], x.tvram[pos]);
        // 가로 두 배의 둘째 칸: 글자·속성은 첫 칸 것, 그래픽만 이 칸 것
        if second {
            attr = pattr;
            code = pcode;
        }
        let fg = attr & 7;
        let inv = attr & 0x08 != 0;
        let wide = attr & 0x80 != 0;
        let goff = (pos + gl * 0x800) & 0x3FFF;
        let (bb, rr, gn) = (gb[goff], gr[goff], gg[goff]);
        let use_pcg = attr & 0x20 != 0;
        let hide = attr & 0x10 != 0 && blink_off;
        let dh = attr & 0x40 != 0;
        let cl = if dh { ((row & 1) * 4 + ra / 2) & 7 } else { fl };
        let code_u = usize::from(code);
        let pi = (code_u * 8 + cl) & 0x7FF;
        let kj = kanji_on && x.kvram[pos] & 0x80 != 0;
        let mut glyph = 0u8;
        if kj {
            // kvram bit7 한자, bit6 오른쪽 칸, 하위 4비트 + tvram = 글자 번호
            let kv = x.kvram[pos];
            let n = (code_u | usize::from(kv) << 8) & 0xFFF;
            let l = if ch >= 16 { ra & 15 } else { (ra * 2) & 15 };
            glyph = x.kanji[(n * 32 + if kv & 0x40 != 0 { 16 } else { 0 } + l) & 0x1FFFF];
        } else if !use_pcg {
            glyph = if use16 && !dh {
                x.ank16[(code_u * 16 + (ra & 15)) & 0xFFF]
            } else if use16 {
                x.ank16[(code_u * 16 + ((row & 1) * 8 + ra / 2) % 16) & 0xFFF]
            } else if ch > 8 {
                x.ank8[(code_u * 8 + if dh { cl } else { (ra / 2) & 7 }) & 0x7FF]
            } else {
                x.ank8[pi]
            };
        }
        for i in 0..8 {
            let m = 0x80u8 >> i;
            let g = u8::from(gn & m != 0) << 2 | u8::from(rr & m != 0) << 1 | u8::from(bb & m != 0);
            let gi = if wide { usize::from(second) * 4 + i / 2 } else { i };
            let tm = 0x80u8 >> gi;
            let mut tcol = fg;
            let mut tlit;
            if use_pcg && !kj {
                let pv = u8::from(x.pcg[2][pi] & tm != 0) << 2 | u8::from(x.pcg[1][pi] & tm != 0) << 1 | u8::from(x.pcg[0][pi] & tm != 0);
                tlit = pv != 0;
                tcol = pv;
                if inv {
                    tlit = true;
                }
            } else {
                tlit = (glyph & tm != 0) != inv;
            }
            if hide {
                tlit = false;
            }
            let pen = if tlit && (x.pri >> g) & 1 == 0 { tcol } else { pt[usize::from(g)] };
            let rgb = PEN[usize::from(pen & 7)];
            for _ in 0..xscale {
                if px < WIDTH {
                    line[px] = rgb;
                    px += 1;
                }
            }
        }
        if second {
            second = false;
        } else if wide && col + 1 < cols {
            second = true;
            pattr = attr;
            pcode = code;
        }
    }
    line[px..].fill(0);
}
