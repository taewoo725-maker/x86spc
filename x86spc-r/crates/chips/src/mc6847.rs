//! Motorola MC6847 VDG 렌더러. C 판 `x86spc1000/src/mc6847.c` 를 그대로 옮김 (팔레트·모드 규칙은 MAME 기준).

/// 256 + 좌우 보더 32
pub const W: usize = 320;
/// 192 + 상하 보더 24
pub const H: usize = 240;
const ACTIVE_W: usize = 256;
const ACTIVE_H: usize = 192;
const BX: usize = (W - ACTIVE_W) / 2;
const BY: usize = (H - ACTIVE_H) / 2;

const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    0xFF00_0000 | (r << 16) | (g << 8) | b
}
const GREEN: usize = 0;
const BUFF: usize = 4;
const BLACK: usize = 8;
const PAL: [u32; 9] = [
    rgb(0x30, 0xD2, 0x00), rgb(0xC1, 0xE5, 0x00), rgb(0x4C, 0x3A, 0xB4), rgb(0x9A, 0x32, 0x36),
    rgb(0xBF, 0xC8, 0xAD), rgb(0x41, 0xAF, 0x71), rgb(0xC8, 0x4E, 0xF0), rgb(0xD4, 0x7F, 0x00),
    rgb(0x26, 0x30, 0x16),
];
const TEXT_BG: [u32; 2] = [rgb(0x00, 0x7C, 0x00), rgb(0x6B, 0x27, 0x00)];
const TEXT_FG: [u32; 2] = [rgb(0x30, 0xD2, 0x00), rgb(0xFF, 0xB7, 0x00)];
/// CSS=0 / CSS=1 색 묶음
const SETS: [[usize; 4]; 2] = [[0, 1, 2, 3], [4, 5, 6, 7]];

pub struct Font {
    pub data: [u8; 512],
    pub loaded: bool,
    /// 8행 글리프 중 글자가 시작하는 행 (MC6847.ROM = 1)
    first_row: usize,
}

impl Default for Font {
    fn default() -> Self {
        Self::new()
    }
}

impl Font {
    pub const fn new() -> Self {
        Self { data: [0; 512], loaded: false, first_row: 0 }
    }
    /// 512바이트 문자 ROM. 크기가 다르면 거짓
    pub fn load(&mut self, d: &[u8]) -> bool {
        if d.len() != 512 {
            return false;
        }
        self.data.copy_from_slice(d);
        self.first_row = usize::from(self.data[8] == 0 && self.data[15] != 0);
        self.loaded = true;
        true
    }
}

fn text(font: &Font, vram: &[u8; 8192], gmode: u8, fb: &mut [u32]) {
    let page = usize::from((gmode >> 4) & 3) * 0x200;
    for row in 0..16 {
        for col in 0..32 {
            let off = row * 32 + col;
            let ch = usize::from(vram[(page + off) & 0x1FFF]);
            let attr = vram[(page + off + 0x800) & 0x1FFF];
            let (inv, css, sg, ext) = (attr & 1 != 0, usize::from((attr >> 1) & 1), attr & 4 != 0, attr & 8 != 0);
            for line in 0..12 {
                for px in 0..8 {
                    let c = if !sg {
                        let bits = if ext {
                            vram[(0x1000 + (ch & 0x7F) * 16 + line) & 0x1FFF]
                        } else if font.loaded && (3..10).contains(&line) {
                            font.data[(ch & 0x3F) * 8 + font.first_row + (line - 3)]
                        } else {
                            0
                        };
                        let on = ((bits >> (7 - px)) & 1 != 0) != inv;
                        if on { TEXT_FG[css] } else { TEXT_BG[css] }
                    } else if !ext {
                        let bit = if line < 6 { if px < 4 { 3 } else { 2 } } else if px < 4 { 1 } else { 0 };
                        if (ch >> bit) & 1 != 0 { PAL[(ch >> 4) & 7] } else { PAL[BLACK] }
                    } else {
                        let bit = (2 - line / 4) * 2 + usize::from(px < 4);
                        if (ch >> bit) & 1 != 0 { PAL[SETS[css][(ch >> 6) & 3]] } else { PAL[BLACK] }
                    };
                    fb[(row * 12 + line + BY) * W + col * 8 + px + BX] = c;
                }
            }
        }
    }
}

fn graphics(vram: &[u8; 8192], gmode: u8, fb: &mut [u32]) {
    let mode = (((gmode >> 1) & 1) << 1) | ((gmode >> 2) & 1);
    let css = usize::from((gmode >> 7) & 1);
    let fg2 = if css != 0 { PAL[BUFF] } else { PAL[GREEN] };
    let (wpix, hpix, bpp) = match mode {
        0 => (128, 96, 2),
        1 => (128, 192, 1),
        2 => (128, 192, 2),
        _ => (256, 192, 1),
    };
    let row_bytes = wpix * bpp / 8;
    for y in 0..ACTIVE_H {
        let sy = y * hpix / ACTIVE_H;
        for x in 0..ACTIVE_W {
            let sx = x * wpix / ACTIVE_W;
            let b = vram[(sy * row_bytes + (sx * bpp) / 8) & 0x1FFF];
            let c = if bpp == 2 {
                PAL[SETS[css][usize::from((b >> (6 - (sx & 3) * 2)) & 3)]]
            } else if (b >> (7 - (sx & 7))) & 1 != 0 {
                fg2
            } else {
                PAL[BLACK]
            };
            fb[(y + BY) * W + x + BX] = c;
        }
    }
}

/// `fb`: W * H 개
pub fn render(font: &Font, vram: &[u8; 8192], gmode: u8, fb: &mut [u32]) {
    let ag = gmode & 0x08 != 0;
    let border = if ag { if gmode & 0x80 != 0 { PAL[BUFF] } else { PAL[GREEN] } } else { PAL[BLACK] };
    fb[..W * H].fill(border);
    if ag {
        graphics(vram, gmode, fb);
    } else {
        text(font, vram, gmode, fb);
    }
}
