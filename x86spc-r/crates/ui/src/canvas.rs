// made in Kim.T.W. 수정일 : 2026-12-26
//! 그리기 바탕: 사각형·둥근 상자·선 그림·섞기와 X86MSX 새 인터페이스의 색·배율 (원본 `overlay.rs`·`status.rs` `rrect`·`browse_ui.rs`)

pub(crate) type Rgb = [u8; 3];

pub(crate) const CARD: Rgb = [0x1f, 0x26, 0x50];
pub(crate) const RAIL: Rgb = [0x1a, 0x1f, 0x46];
pub(crate) const HEADBG: Rgb = [0x2a, 0x32, 0x62];
pub(crate) const LINE: Rgb = [0x3d, 0x47, 0x80];
pub(crate) const TEXT: Rgb = [0xf4, 0xf6, 0xff];
pub(crate) const MUTED: Rgb = [0xaa, 0xb3, 0xe0];
pub(crate) const FAINT: Rgb = [0x87, 0x91, 0xc4];
pub(crate) const ACC: Rgb = [0xff, 0xb0, 0x2e];
pub(crate) const ON_ACC: Rgb = [0x1a, 0x12, 0x00];
pub(crate) const CHIP: Rgb = [0x31, 0x3a, 0x72];
pub(crate) const THUMB: Rgb = [0x68, 0x72, 0xb0];
pub(crate) const SHADOW: Rgb = [0x11, 0x12, 0x2c];
pub(crate) const FOLDER: Rgb = [0xff, 0xd2, 0x3f];
pub(crate) const FILE: Rgb = [0x6e, 0xa0, 0xff];
pub(crate) const OK: Rgb = [0x34, 0xd3, 0x99];
pub(crate) const BLUE: Rgb = [0x6e, 0xa0, 0xff];
pub(crate) const RED: Rgb = [0xff, 0x5a, 0x5f];
/// 머리의 네 색 줄
pub(crate) const STRIPES: [Rgb; 4] = [
    [0xff, 0x5a, 0x5f],
    [0xff, 0xd2, 0x3f],
    [0x46, 0xe3, 0x9a],
    [0x4b, 0x8b, 0xff],
];

pub(crate) fn rgb(c: Rgb) -> u32 {
    (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2])
}

/// 사각형
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    /// 두 사각형을 덮는 가장 작은 사각형
    pub fn union(self, o: Rect) -> Rect {
        if self.w == 0 || self.h == 0 {
            return o;
        }
        if o.w == 0 || o.h == 0 {
            return self;
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        let x1 = (self.x + self.w).max(o.x + o.w);
        let y1 = (self.y + self.h).max(o.y + o.h);
        Rect {
            x,
            y,
            w: x1 - x,
            h: y1 - y,
        }
    }
}

/// 그리기 면: 부르는 쪽의 `0x00RRGGBB` 버퍼
pub struct Canvas<'a> {
    buf: &'a mut [u32],
    w: u32,
    h: u32,
    stride: u32,
}

impl<'a> Canvas<'a> {
    /// `stride` = 한 줄의 화소 수. 버퍼가 모자라면 그만큼 아래를 자른다
    pub fn new(buf: &'a mut [u32], width: u32, height: u32, stride: u32) -> Self {
        let w = width.min(stride);
        let rows = if w == 0 || buf.len() < w as usize {
            0
        } else {
            ((buf.len() - w as usize) / stride as usize + 1).min(u32::MAX as usize) as u32
        };
        Self {
            buf,
            w,
            h: height.min(rows),
            stride,
        }
    }

    pub fn width(&self) -> u32 {
        self.w
    }

    pub fn height(&self) -> u32 {
        self.h
    }

    /// 사각형 채우기 (화면 밖은 잘림)
    pub(crate) fn fill(&mut self, x: u32, y: u32, w: u32, h: u32, c: Rgb) {
        let (x1, y1) = (
            x.saturating_add(w).min(self.w),
            y.saturating_add(h).min(self.h),
        );
        if x >= x1 || y >= y1 {
            return;
        }
        let v = rgb(c);
        for yy in y..y1 {
            let row = yy as usize * self.stride as usize;
            self.buf[row + x as usize..row + x1 as usize].fill(v);
        }
    }

    /// 한 점을 진하기 `a`(0~255)만큼 섞는다
    pub(crate) fn blend(&mut self, x: u32, y: u32, a: u32, fg: u32) {
        if a == 0 || x >= self.w || y >= self.h {
            return;
        }
        let at = y as usize * self.stride as usize + x as usize;
        let o = self.buf[at];
        let mix = |sh: u32| (((o >> sh) & 255) * (255 - a) + ((fg >> sh) & 255) * a) / 255;
        self.buf[at] = (mix(16) << 16) | (mix(8) << 8) | mix(0);
    }

    /// 둥근 사각형 (반지름 `r`)
    pub(crate) fn rrect(&mut self, x: u32, y: u32, w: u32, h: u32, r: u32, c: Rgb) {
        if w == 0 || h == 0 {
            return;
        }
        let r = r.min(h / 2).min(w / 2);
        for i in 0..r {
            let dy = r - i;
            let mut inn = r;
            for k in (0..=r).rev() {
                if k * k + dy * dy <= r * r + r {
                    inn = r - k;
                    break;
                }
            }
            self.fill(x + inn, y + i, w - 2 * inn, 1, c);
            self.fill(x + inn, y + h - 1 - i, w - 2 * inn, 1, c);
        }
        self.fill(x, y + r, w, h - 2 * r, c);
    }

    /// 테두리(두께 `t`) 있는 둥근 상자
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn boxed(
        &mut self,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        r: u32,
        t: u32,
        line: Rgb,
        fill: Rgb,
    ) {
        self.rrect(x, y, w, h, r, line);
        self.rrect(
            x + t,
            y + t,
            w.saturating_sub(2 * t),
            h.saturating_sub(2 * t),
            r.saturating_sub(t),
            fill,
        );
    }

    /// 선 그림 (24×24 칸의 선분들, 선 두께 1.8): 점에서 선분까지 거리로 부드럽게
    pub(crate) fn icon(&mut self, x: u32, y: u32, size: u32, segs: &[[i32; 4]], color: Rgb) {
        let fg = rgb(color);
        let size_i = i64::from(size.max(1));
        let to = |v: i32| i64::from(v) * size_i * 256 / 24;
        let half = 18 * size_i * 256 / (24 * 20);
        for py in 0..size {
            for px in 0..size {
                let (cx, cy) = (i64::from(px) * 256 + 128, i64::from(py) * 256 + 128);
                let mut best = i64::MAX;
                for s in segs {
                    let (ax, ay, bx, by) = (to(s[0]), to(s[1]), to(s[2]), to(s[3]));
                    let (dx, dy) = (bx - ax, by - ay);
                    let len2 = dx * dx + dy * dy;
                    let t = if len2 == 0 {
                        0
                    } else {
                        (((cx - ax) * dx + (cy - ay) * dy) * 256 / len2).clamp(0, 256)
                    };
                    let (ex, ey) = (cx - ax - dx * t / 256, cy - ay - dy * t / 256);
                    best = best.min(ex * ex + ey * ey);
                }
                let dist = (best as u64).isqrt() as i64;
                let a = (half + 128 - dist).clamp(0, 256);
                if a > 0 {
                    self.blend(x + px, y + py, (a * 255 / 256) as u32, fg);
                }
            }
        }
    }
}

/// 1280×800 기준 점을 화면 점으로
#[derive(Clone, Copy)]
pub(crate) struct Scale {
    num: u32,
    den: u32,
}

impl Scale {
    /// 높이 800 이 화면 높이가 되게. 폭이 좁으면(창 1040 + 여백) 폭에 맞춘다
    pub(crate) fn of(w: u32, h: u32) -> Self {
        if u64::from(w) * 800 < u64::from(h) * 1080 {
            Self { num: w, den: 1080 }
        } else {
            Self { num: h, den: 800 }
        }
    }

    pub(crate) fn p(self, v: u32) -> u32 {
        (v * self.num + self.den / 2) / self.den
    }

    /// 선 두께 (1 점 이상)
    pub(crate) fn line(self) -> u32 {
        self.p(1).max(1)
    }
}
