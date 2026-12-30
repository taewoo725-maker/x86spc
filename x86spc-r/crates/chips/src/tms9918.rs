//! TMS9918A. C 판 `x86spc1000/src/vdp.c` 의 TMS 경로만 옮김 (정답지). 출력은 256x192 팔레트 번호.

pub const W: usize = 256;
pub const H: usize = 192;
/// 칩 고유 색 (RGB) — C 판 `pal_tms`
pub const PALETTE: [u32; 16] = [
    0x000500, 0x000500, 0x3CC548, 0x73D97C, 0x5B60DF, 0x8282EE, 0xBD6950, 0x62E4EB,
    0xDD7059, 0xFE927C, 0xCCCC5C, 0xDDD886, 0x37AF40, 0xB970B5, 0xCAD3C9, 0xF9FFF8,
];
const REG_MASK: [u8; 8] = [0x03, 0xFB, 0x0F, 0xFF, 0x07, 0x7F, 0x07, 0xFF];

pub struct Tms9918 {
    pub vram: [u8; 16384],
    pub reg: [u8; 8],
    pub status: u8,
    addr: u16,
    latch: u8,
    latch_full: bool,
    read_buf: u8,
    pub fb: [u8; W * H],
}

impl Tms9918 {
    /// 큰 칸 안에서 0 으로 채운 뒤 `reset` 을 부르면 된다
    pub fn reset(&mut self) {
        self.reg = [0; 8];
        self.status = 0;
        self.addr = 0;
        self.latch_full = false;
        self.read_buf = 0;
        self.fb.fill(0);
    }

    pub fn state(&mut self, v: &mut dyn crate::state::Visit) {
        crate::items!(v; self.vram, self.reg, self.status, self.addr, self.latch, self.latch_full, self.read_buf, self.fb);
        self.addr &= 0x3FFF;
    }

    fn inc(&mut self) {
        self.addr = (self.addr + 1) & 0x3FFF;
    }

    pub fn read_data(&mut self) -> u8 {
        let r = self.read_buf;
        self.read_buf = self.vram[usize::from(self.addr)];
        self.inc();
        self.latch_full = false;
        r
    }

    pub fn write_data(&mut self, v: u8) {
        self.vram[usize::from(self.addr)] = v;
        self.read_buf = v;
        self.inc();
        self.latch_full = false;
    }

    pub fn read_status(&mut self) -> u8 {
        self.latch_full = false;
        let r = self.status;
        self.status &= 0x1F;
        r
    }

    pub fn write_ctrl(&mut self, v: u8) {
        if !self.latch_full {
            self.latch = v;
            self.latch_full = true;
            return;
        }
        self.latch_full = false;
        if v & 0x80 != 0 {
            let r = usize::from(v & 7);
            self.reg[r] = self.latch & REG_MASK[r];
        } else {
            self.addr = ((u16::from(v & 0x3F) << 8) | u16::from(self.latch)) & 0x3FFF;
            if v & 0x40 == 0 {
                self.read_buf = self.vram[usize::from(self.addr)];
                self.inc();
            }
        }
    }

    /// 표시 영역 끝: F 플래그
    pub fn frame_end(&mut self) {
        self.status |= 0x80;
    }

    pub fn backdrop(&self) -> u8 {
        self.reg[7] & 0x0F
    }

    fn vr(&self, a: usize) -> u8 {
        self.vram[a & 0x3FFF]
    }

    pub fn render_line(&mut self, y: usize) {
        if y >= H {
            return;
        }
        let bd = self.backdrop();
        let mut line = [bd; W];
        if self.reg[1] & 0x40 != 0 {
            self.draw(y, bd, &mut line);
        }
        self.fb[y * W..][..W].copy_from_slice(&line);
    }

    fn draw(&mut self, y: usize, bd: u8, l: &mut [u8; W]) {
        let color = |c: u8| if c != 0 { c } else { bd };
        let reg = self.reg.map(usize::from);
        let (row, yy) = (y >> 3, y & 7);
        let m1 = reg[1] & 0x10 != 0;
        let m2 = reg[1] & 0x08 != 0;
        let m3 = reg[0] & 0x02 != 0;
        let nt = (reg[2] & 0x0F) << 10;
        if m1 {
            // 글자 모드 40x24 (스프라이트 없음)
            let (fg, bg) = (color((reg[7] >> 4) as u8), color((reg[7] & 0x0F) as u8));
            let pg = (reg[4] & 7) << 11;
            l.fill(bg);
            for c in 0..40 {
                let p = self.vr(pg + usize::from(self.vr(nt + row * 40 + c)) * 8 + yy);
                for b in 0..6 {
                    l[8 + c * 6 + b] = if p & (0x80 >> b) != 0 { fg } else { bg };
                }
            }
            return;
        }
        if m2 {
            // 멀티컬러
            let pg = (reg[4] & 7) << 11;
            for c in 0..32 {
                let cb = self.vr(pg + usize::from(self.vr(nt + row * 32 + c)) * 8 + ((row & 3) << 1) + ((y >> 2) & 1));
                l[c * 8..c * 8 + 4].fill(color(cb >> 4));
                l[c * 8 + 4..c * 8 + 8].fill(color(cb & 15));
            }
        } else {
            for c in 0..32 {
                let name = usize::from(self.vr(nt + row * 32 + c));
                let (pattern, cb) = if m3 {
                    // 그래픽 II
                    let pg = (reg[4] & 0x04) << 11;
                    let ct = (reg[3] & 0x80) << 6;
                    let pmask = ((reg[4] & 3) << 8) | 0xFF;
                    let cmask = ((reg[3] & 0x7F) << 3) | 7;
                    let ch = name + ((y >> 6) << 8);
                    (self.vr(pg + ((ch & pmask) << 3) + yy), self.vr(ct + ((ch & cmask) << 3) + yy))
                } else {
                    // 그래픽 I
                    let pg = (reg[4] & 7) << 11;
                    let ct = reg[3] << 6;
                    (self.vr(pg + name * 8 + yy), self.vr(ct + (name >> 3)))
                };
                let (f, b) = (color(cb >> 4), color(cb & 15));
                for k in 0..8 {
                    l[c * 8 + k] = if pattern & (0x80 >> k) != 0 { f } else { b };
                }
            }
        }
        self.sprites(y, l);
    }

    fn sprites(&mut self, y: usize, l: &mut [u8; W]) {
        let big = self.reg[1] & 0x02 != 0;
        let mag = u32::from(self.reg[1] & 0x01);
        let size = (if big { 16 } else { 8 }) << mag;
        let sat = usize::from(self.reg[5] & 0x7F) << 7;
        let spg = (usize::from(self.reg[6]) << 11) & 0x3800;
        let mut list = [0usize; 4];
        let (mut n, mut over) = (0, false);
        for i in 0..32 {
            let sy = self.vr(sat + i * 4);
            if sy == 208 {
                break;
            }
            let row = (y as u32).wrapping_sub(u32::from(sy) + 1) & 0xFF;
            if row >= size {
                continue;
            }
            if n >= 4 {
                if self.status & 0x40 == 0 {
                    self.status = (self.status & 0xE0) | 0x40 | i as u8;
                }
                over = true;
                break;
            }
            list[n] = i;
            n += 1;
        }
        if !over && self.status & 0x40 == 0 {
            self.status = (self.status & 0xE0) | if n > 0 { list[n - 1] as u8 } else { 0 };
        }
        let mut occupied = [false; W];
        let mut shown = [false; W];
        for &i in &list[..n] {
            let sy = self.vr(sat + i * 4);
            let mut x = i32::from(self.vr(sat + i * 4 + 1));
            let mut pat = usize::from(self.vr(sat + i * 4 + 2));
            let attr = self.vr(sat + i * 4 + 3);
            let row = (((y as u32).wrapping_sub(u32::from(sy) + 1) & 0xFF) >> mag) as usize;
            let col = attr & 0x0F;
            if attr & 0x80 != 0 {
                x -= 32;
            }
            if big {
                pat &= 0xFC;
            }
            let pa = spg + pat * 8 + row;
            let mut bits = u16::from(self.vr(pa)) << 8;
            if big {
                bits |= u16::from(self.vr(pa + 16));
            }
            for px in 0..size {
                if bits & (0x8000 >> (px >> mag)) == 0 {
                    continue;
                }
                let sx = x + px as i32;
                if !(0..256).contains(&sx) {
                    continue;
                }
                let sx = sx as usize;
                if occupied[sx] {
                    self.status |= 0x20;
                }
                occupied[sx] = true;
                if !shown[sx] && col != 0 {
                    shown[sx] = true;
                    l[sx] = col;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip() -> Box<Tms9918> {
        // SAFETY: 모든 칸이 0 이 올바른 값
        let mut v = unsafe { Box::<Tms9918>::new_zeroed().assume_init() };
        v.reset();
        v
    }
    fn reg(v: &mut Tms9918, r: u8, d: u8) {
        v.write_ctrl(d);
        v.write_ctrl(0x80 | r);
    }
    fn poke(v: &mut Tms9918, a: u16, d: &[u8]) {
        v.write_ctrl(a as u8);
        v.write_ctrl(0x40 | (a >> 8) as u8);
        for &b in d {
            v.write_data(b);
        }
    }
    fn px(v: &Tms9918, x: usize, y: usize) -> u8 {
        v.fb[y * W + x]
    }
    fn frame(v: &mut Tms9918) {
        for y in 0..H {
            v.render_line(y);
        }
        v.frame_end();
    }
    /// 그래픽 I: 이름표 1800, 무늬 0000, 색 2000, 속성 1B00, 스프라이트 무늬 3800
    fn gfx1() -> Box<Tms9918> {
        let mut v = chip();
        for (r, d) in [(1, 0xC0), (2, 0x06), (3, 0x80), (4, 0x00), (5, 0x36), (6, 0x07), (7, 0x04)] {
            reg(&mut v, r, d);
        }
        poke(&mut v, 0x1B00, &[208]);
        v
    }

    #[test]
    fn vram_read_ahead_and_latch_reset() {
        let mut v = chip();
        poke(&mut v, 0x0100, &[1, 2, 3]);
        v.write_ctrl(0x00);
        v.write_ctrl(0x01); // 읽기 주소 0100
        assert_eq!((v.read_data(), v.read_data(), v.read_data()), (1, 2, 3));
        v.write_ctrl(0x55); // 반만 쓴 것은 상태 읽기가 버림
        v.read_status();
        reg(&mut v, 7, 0x09);
        assert_eq!(v.backdrop(), 9);
    }

    #[test]
    fn graphics1_colors_transparency_and_blank() {
        let mut v = gfx1();
        poke(&mut v, 0x0008, &[0x80]); // 글자 1: 왼쪽 끝 점
        poke(&mut v, 0x2000, &[0x60]); // 앞 6, 뒤 0(투명)
        poke(&mut v, 0x1800, &[1]);
        frame(&mut v);
        assert_eq!((px(&v, 0, 0), px(&v, 1, 0)), (6, 4));
        assert_eq!(v.read_status() & 0x80, 0x80);
        assert_eq!(v.read_status() & 0x80, 0);
        reg(&mut v, 1, 0x80); // 표시 끔
        frame(&mut v);
        assert_eq!(px(&v, 0, 0), 4);
    }

    #[test]
    fn text_and_multicolor() {
        let mut v = gfx1();
        reg(&mut v, 7, 0xF4);
        reg(&mut v, 1, 0xD0); // 글자 40x24
        poke(&mut v, 0x0008, &[0x80]);
        poke(&mut v, 0x1800, &[1]);
        frame(&mut v);
        assert_eq!((px(&v, 0, 0), px(&v, 8, 0), px(&v, 9, 0)), (4, 15, 4));
        reg(&mut v, 1, 0xC8); // 멀티컬러
        poke(&mut v, 0x0008, &[0x23, 0x45]);
        frame(&mut v);
        assert_eq!((px(&v, 0, 0), px(&v, 4, 0), px(&v, 0, 4), px(&v, 4, 4)), (2, 3, 4, 5));
    }

    #[test]
    fn graphics2_thirds_use_their_own_patterns() {
        let mut v = chip();
        // R0=02, 무늬 0000, 색 2000, 이름 3800
        for (r, d) in [(0, 0x02), (1, 0xC0), (2, 0x0E), (3, 0xFF), (4, 0x03), (7, 0x01), (5, 0x36)] {
            reg(&mut v, r, d);
        }
        poke(&mut v, 0x1B00, &[208]);
        for third in 0..3u16 {
            poke(&mut v, third * 0x800, &[0x80]);
            poke(&mut v, 0x2000 + third * 0x800, &[((third as u8 + 2) << 4) | 1]);
        }
        frame(&mut v);
        assert_eq!((px(&v, 0, 0), px(&v, 0, 64), px(&v, 0, 128)), (2, 3, 4));
    }

    #[test]
    fn sprites_position_size_early_clock_priority() {
        let mut v = gfx1();
        poke(&mut v, 0x3800, &[0x80; 32]);
        poke(&mut v, 0x1B00, &[9, 100, 0, 15, 9, 100, 0, 8, 255, 40, 0, 0x8A, 208]);
        frame(&mut v);
        assert_eq!((px(&v, 100, 10), px(&v, 100, 9)), (15, 4)); // Y+1 줄부터, 앞 번호가 위
        assert_eq!(px(&v, 8, 0), 10); // early clock: 32 왼쪽, Y=255 → 첫 줄
        assert_eq!(v.read_status() & 0x20, 0x20); // 겹침
        reg(&mut v, 1, 0xC3); // 16x16 + 확대
        frame(&mut v);
        assert_eq!((px(&v, 101, 41), px(&v, 116, 10)), (15, 15));
    }

    #[test]
    fn fifth_sprite_is_flagged_and_not_drawn() {
        let mut v = gfx1();
        poke(&mut v, 0x3800, &[0xFF; 8]);
        let mut sat = Vec::new();
        for i in 0..5u8 {
            sat.extend([50, i * 20, 0, 15]);
        }
        sat.push(208);
        poke(&mut v, 0x1B00, &sat);
        frame(&mut v);
        assert_eq!((px(&v, 60, 51), px(&v, 80, 51)), (15, 4));
        assert_eq!(v.read_status() & 0x5F, 0x40 | 4);
        assert_eq!(v.read_status() & 0x60, 0);
    }
}
