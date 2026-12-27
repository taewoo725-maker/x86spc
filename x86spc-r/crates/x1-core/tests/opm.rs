//! YM2151(OPM) 이식 확인 — 같은 레지스터 쓰기를 원본 C(Nuked OPM)에 넣어 얻은 출력 해시와 맞는지 본다.

use x1_core::opm::Opm;

struct Run {
    chip: Opm,
    seed: u32,
    hash: u64,
}

impl Run {
    fn rnd(&mut self) -> u32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed
    }
    fn put(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.hash ^= u64::from(b);
            self.hash = self.hash.wrapping_mul(0x100_0000_01B3);
        }
    }
    fn clock(&mut self, n: u32) {
        for _ in 0..n {
            let o = self.chip.clock();
            self.put(o[0] as u32);
            self.put(o[1] as u32);
        }
    }
    fn reg(&mut self, a: u32, d: u32) {
        self.chip.write(0, a as u8);
        let n = 2 + self.rnd() % 40;
        self.clock(n);
        self.chip.write(1, d as u8);
        let n = 2 + self.rnd() % 90;
        self.clock(n);
        let s = self.chip.status();
        self.put(u32::from(s));
    }
}

#[test]
fn matches_nuked_opm() {
    const EXPECT: [u64; 8] = [
        0x818045b25d0e2d60,
        0x5a1285ba86b78695,
        0x9601007f79ebe04d,
        0x17554e5871e2c7b4,
        0x55922eb870d871e5,
        0xe50f413f88cd97b4,
        0x55a24a326982f1e3,
        0x74575d62b6d22b3a,
    ];
    let mut r = Run { chip: Opm::default(), seed: 0x1234_5678, hash: 0xcbf2_9ce4_8422_2325 };
    for (seed, &expect) in EXPECT.iter().enumerate() {
        r.chip.reset();
        for ch in 0..8 {
            let d = 0xC0 | (r.rnd() & 0x3F);
            r.reg(0x20 + ch, d);
        }
        for i in 0x40..0x100 {
            let d = if (0x80..0xA0).contains(&i) {
                0x1F
            } else if (0x60..0x80).contains(&i) {
                r.rnd() & 0x3F
            } else {
                r.rnd() & 0xFF
            };
            r.reg(i, d);
        }
        for _ in 0..1500 {
            let k = r.rnd() % 16;
            let mut d = r.rnd() & 0xFF;
            let a = if k < 4 {
                d &= 0x7F;
                0x08
            } else if k == 4 {
                0x10 + r.rnd() % 5
            } else if k == 5 {
                if r.rnd() & 1 != 0 { 0x0F } else { 0x18 + r.rnd() % 4 }
            } else if k == 6 && seed >= 6 {
                0x01
            } else if k == 6 {
                0x14
            } else {
                0x20 + r.rnd() % 0xE0
            };
            r.reg(a, d);
            let n = r.rnd() % 400;
            r.clock(n);
        }
        assert_eq!(r.hash, expect, "seed {seed}");
    }
}
