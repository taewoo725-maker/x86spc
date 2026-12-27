//! LZMA · LZMA2 풀기 (7z 용). 규격은 LZMA SDK 의 LzmaSpec (공개 도메인). 사전 = 출력 버퍼 자체.

/// 확률표 칸 수 (lc + lp ≤ 4)
pub const PROBS: usize = LIT + (0x300 << 4);

const IS_MATCH: usize = 0;
const IS_REP: usize = 192;
const G0: usize = 204;
const G1: usize = 216;
const G2: usize = 228;
const REP0_LONG: usize = 240;
const POS_SLOT: usize = 432;
const POS_DEC: usize = 688;
const ALIGN: usize = 803;
const LEN: usize = 819;
const REP_LEN: usize = 1333;
const LIT: usize = 1847;

struct Rc<'a> {
    src: &'a [u8],
    pos: usize,
    range: u32,
    code: u32,
}

impl<'a> Rc<'a> {
    fn new(src: &'a [u8]) -> Option<Self> {
        let head = src.get(..5)?;
        let code = u32::from_be_bytes([head[1], head[2], head[3], head[4]]);
        (head[0] == 0).then_some(Self { src, pos: 5, range: u32::MAX, code })
    }

    fn normalize(&mut self) {
        if self.range < 1 << 24 {
            self.range <<= 8;
            // 끝을 넘으면 0 (깨진 것은 CRC 에서 걸림)
            self.code = self.code << 8 | u32::from(self.src.get(self.pos).copied().unwrap_or(0));
            self.pos += 1;
        }
    }

    fn bit(&mut self, p: &mut u16) -> u32 {
        let bound = (self.range >> 11) * u32::from(*p);
        let b = if self.code < bound {
            self.range = bound;
            *p += (2048 - *p) >> 5;
            0
        } else {
            self.range -= bound;
            self.code -= bound;
            *p -= *p >> 5;
            1
        };
        self.normalize();
        b
    }

    fn tree(&mut self, p: &mut [u16], bits: u32) -> u32 {
        let mut m = 1;
        for _ in 0..bits {
            m = m << 1 | self.bit(&mut p[m as usize]);
        }
        m - (1 << bits)
    }

    fn reverse(&mut self, p: &mut [u16], base: usize, bits: u32) -> u32 {
        let (mut m, mut v) = (1usize, 0);
        for i in 0..bits {
            let b = self.bit(&mut p[base + m]);
            m = m << 1 | b as usize;
            v |= b << i;
        }
        v
    }

    fn direct(&mut self, bits: u32) -> u32 {
        let mut v = 0u32;
        for _ in 0..bits {
            self.range >>= 1;
            self.code = self.code.wrapping_sub(self.range);
            let t = 0u32.wrapping_sub(self.code >> 31);
            self.code = self.code.wrapping_add(self.range & t);
            self.normalize();
            v = (v << 1).wrapping_add(t.wrapping_add(1));
        }
        v
    }

    fn len(&mut self, p: &mut [u16], pos_state: usize) -> u32 {
        if self.bit(&mut p[0]) == 0 {
            self.tree(&mut p[2 + pos_state * 8..][..8], 3)
        } else if self.bit(&mut p[1]) == 0 {
            8 + self.tree(&mut p[130 + pos_state * 8..][..8], 3)
        } else {
            16 + self.tree(&mut p[258..514], 8)
        }
    }
}

struct Dec {
    lc: u32,
    lp: u32,
    pb: u32,
    state: usize,
    rep: [u32; 4],
}

impl Dec {
    const fn new() -> Self {
        Self { lc: 0, lp: 0, pb: 0, state: 0, rep: [0; 4] }
    }

    fn props(&mut self, d: u8) -> Option<()> {
        let d = u32::from(d);
        if d >= 9 * 5 * 5 {
            return None;
        }
        (self.lc, self.lp, self.pb) = (d % 9, d / 9 % 5, d / 45);
        (self.lc + self.lp <= 4).then_some(())
    }

    fn reset(&mut self, probs: &mut [u16]) {
        probs.fill(1024);
        (self.state, self.rep) = (0, [0; 4]);
    }

    /// `out[*at..end]` 를 채움. `base` = 사전이 시작하는 자리
    fn run(&mut self, rc: &mut Rc<'_>, p: &mut [u16], out: &mut [u8], base: usize, at: &mut usize, end: usize) -> Option<()> {
        while *at < end {
            let pos = *at - base;
            let ps = pos & ((1 << self.pb) - 1);
            let st = self.state;
            if rc.bit(&mut p[IS_MATCH + (st << 4) + ps]) == 0 {
                let prev = if pos > 0 { u32::from(out[*at - 1]) } else { 0 };
                let lit = (((pos as u32 & ((1 << self.lp) - 1)) << self.lc) + (prev >> (8 - self.lc))) as usize;
                let lp = &mut p[LIT + 0x300 * lit..][..0x300];
                let mut sym = 1usize;
                if st >= 7 {
                    let dist = self.rep[0] as usize + 1;
                    if dist > pos {
                        return None;
                    }
                    let mut mb = u32::from(out[*at - dist]);
                    while sym < 0x100 {
                        let m = (mb >> 7) & 1;
                        mb <<= 1;
                        let b = rc.bit(&mut lp[((1 + m as usize) << 8) + sym]);
                        sym = sym << 1 | b as usize;
                        if m != b {
                            break;
                        }
                    }
                }
                while sym < 0x100 {
                    sym = sym << 1 | rc.bit(&mut lp[sym]) as usize;
                }
                out[*at] = sym as u8;
                *at += 1;
                self.state = if st < 4 { 0 } else if st < 10 { st - 3 } else { st - 6 };
                continue;
            }
            let len;
            if rc.bit(&mut p[IS_REP + st]) != 0 {
                if rc.bit(&mut p[G0 + st]) == 0 {
                    if rc.bit(&mut p[REP0_LONG + (st << 4) + ps]) == 0 {
                        let dist = self.rep[0] as usize + 1;
                        if dist > pos {
                            return None;
                        }
                        out[*at] = out[*at - dist];
                        *at += 1;
                        self.state = if st < 7 { 9 } else { 11 };
                        continue;
                    }
                } else {
                    let d;
                    if rc.bit(&mut p[G1 + st]) == 0 {
                        d = self.rep[1];
                    } else {
                        if rc.bit(&mut p[G2 + st]) == 0 {
                            d = self.rep[2];
                        } else {
                            d = self.rep[3];
                            self.rep[3] = self.rep[2];
                        }
                        self.rep[2] = self.rep[1];
                    }
                    self.rep[1] = self.rep[0];
                    self.rep[0] = d;
                }
                len = rc.len(&mut p[REP_LEN..LIT], ps);
                self.state = if st < 7 { 8 } else { 11 };
            } else {
                len = rc.len(&mut p[LEN..REP_LEN], ps);
                self.state = if st < 7 { 7 } else { 10 };
                let slot = rc.tree(&mut p[POS_SLOT + (len.min(3) as usize) * 64..][..64], 6);
                let d = if slot < 4 {
                    slot
                } else {
                    let n = (slot >> 1) - 1;
                    let mut d = (2 | (slot & 1)) << n;
                    if slot < 14 {
                        d += rc.reverse(p, POS_DEC + (d - slot) as usize, n);
                    } else {
                        d = d.wrapping_add(rc.direct(n - 4) << 4);
                        d = d.wrapping_add(rc.reverse(p, ALIGN, 4));
                    }
                    d
                };
                self.rep = [d, self.rep[0], self.rep[1], self.rep[2]];
            }
            let dist = (self.rep[0] as usize).wrapping_add(1);
            if dist == 0 || dist > *at - base {
                return None;
            }
            // 7z 는 끝 표시 없이 크기로 끝남: 넘치면 깨진 것
            let n = len as usize + 2;
            if n > end - *at {
                return None;
            }
            for i in *at..*at + n {
                out[i] = out[i - dist];
            }
            *at += n;
        }
        Some(())
    }
}

/// LZMA 한 줄기: `props` 5 바이트, `out` 전체를 채움
pub fn lzma(src: &[u8], props: &[u8], out: &mut [u8], probs: &mut [u16]) -> Option<()> {
    let probs = probs.get_mut(..PROBS)?;
    let mut d = Dec::new();
    d.props(*props.first()?)?;
    d.reset(probs);
    let end = out.len();
    d.run(&mut Rc::new(src)?, probs, out, 0, &mut 0, end)
}

pub fn lzma2(src: &[u8], out: &mut [u8], probs: &mut [u16]) -> Option<()> {
    let probs = probs.get_mut(..PROBS)?;
    let mut d = Dec::new();
    let (mut p, mut at, mut base, mut have_props) = (0usize, 0usize, 0usize, false);
    let be16 = |p: usize| Some(usize::from(u16::from_be_bytes([*src.get(p)?, *src.get(p + 1)?])));
    loop {
        let c = *src.get(p)?;
        p += 1;
        if c == 0 {
            return (at == out.len()).then_some(());
        }
        if c < 0x80 {
            if c > 2 {
                return None;
            }
            if c == 1 {
                base = at;
            }
            let n = be16(p)? + 1;
            p += 2;
            out.get_mut(at..at + n)?.copy_from_slice(src.get(p..p + n)?);
            (p, at) = (p + n, at + n);
            continue;
        }
        let un = (usize::from(c & 0x1F) << 16) + be16(p)? + 1;
        let pn = be16(p + 2)? + 1;
        p += 4;
        let mode = (c >> 5) & 3;
        if mode == 3 {
            base = at;
        }
        if mode >= 2 {
            d.props(*src.get(p)?)?;
            p += 1;
            have_props = true;
        }
        if !have_props {
            return None;
        }
        if mode >= 1 {
            d.reset(probs);
        }
        let end = at + un;
        if end > out.len() {
            return None;
        }
        d.run(&mut Rc::new(src.get(p..p + pn)?)?, probs, out, base, &mut at, end)?;
        p += pn;
    }
}
