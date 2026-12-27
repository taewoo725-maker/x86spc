//! 망가진 입력(상태 파일·디스크·테이프·무작위 프로그램)에 죽지 않는가. ROM 파일 없이 돈다.

use chips::tms9918::Tms9918;
use spc_core::{Fdd, Spc1000};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn fill(&mut self, b: &mut [u8]) {
        for x in b {
            *x = self.next() as u8;
        }
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        let mut v = vec![0; n];
        self.fill(&mut v);
        v
    }
}

fn machine(r: &mut Rng) -> &'static mut Spc1000 {
    let s = Spc1000::init_in(Box::leak(Box::new_uninit()));
    assert!(s.load_rom(&r.bytes(32768)));
    // SAFETY: 모든 칸이 0 이 올바른 값
    let v: &'static mut Tms9918 = Box::leak(unsafe { Box::<Tms9918>::new_zeroed().assume_init() });
    s.attach_vdp(v);
    let f = Fdd::init_in(Box::leak(Box::new_uninit()));
    assert!(f.load_rom(&r.bytes(4096)));
    s.attach_fdd(f);
    s.reset();
    s
}

fn run(s: &mut Spc1000, r: &mut Rng, frames: u32) {
    for _ in 0..frames {
        s.hw.kbd[r.below(10)] = r.next() as u8;
        s.run_frame();
    }
}

#[test]
fn random_programs() {
    let mut r = Rng(0x1234_5678_9ABC_DEF1);
    for _ in 0..40 {
        let s = machine(&mut r);
        r.fill(&mut s.hw.ram);
        let tape: &'static [u8] = r.bytes(20000).leak();
        s.hw.tape.insert(tape);
        s.hw.ipl = r.below(2) != 0;
        s.cpu.pc = r.next() as u16;
        run(s, &mut r, 60);
    }
}

#[test]
fn pad_bits_match_c_front_end() {
    let j = spc_core::joy_from_pad;
    assert_eq!([j(0), j(1), j(2), j(4), j(8), j(16), j(32)], [0, 0x08, 0x10, 0x04, 0x02, 0x01, 0x20]);
    assert_eq!(j(0xC0), 0); // Start·Select 는 조이스틱에 안 들어감
    assert_eq!(j(0x3F), 0x3F);
}

/// 한 바이트라도 깨진 상태 파일은 거절하고 기계를 건드리지 않음
#[test]
fn corrupted_state_files_are_refused() {
    let mut r = Rng(0x0BAD_5EED_1234_5678);
    let s = machine(&mut r);
    run(s, &mut r, 30);
    let mut good = vec![0; s.state_size()];
    s.save_state(&mut good).unwrap();
    for i in 0..300 {
        let mut bad = good.clone();
        if i % 3 == 0 {
            r.fill(&mut bad[16..]);
        } else {
            for _ in 0..1 + r.below(20) {
                let at = 16 + r.below(bad.len() - 16);
                bad[at] ^= 1 + r.below(255) as u8;
            }
        }
        if bad == good {
            continue;
        }
        assert!(!s.load_state(&bad), "case {i}");
        let mut after = vec![0; good.len()];
        s.save_state(&mut after).unwrap();
        assert!(after == good, "machine changed by refused file, case {i}");
    }
}

#[test]
fn wrong_state_files_are_refused() {
    let mut r = Rng(7);
    let s = machine(&mut r);
    let mut good = vec![0; s.state_size()];
    s.save_state(&mut good).unwrap();
    assert!(s.load_state(&good));
    assert!(!s.load_state(&good[..good.len() - 1]));
    assert!(!s.load_state(&[]));
    assert!(!s.load_state(&good[..16]));
    let mut other = good.clone();
    other[8] ^= 1; // 다른 판
    assert!(!s.load_state(&other));
    for n in 0..64 {
        let junk = r.bytes(n);
        assert!(!s.load_state(&junk));
    }
}

#[test]
fn broken_disk_images() {
    let mut r = Rng(0xD15C_D15C_D15C_D15C);
    for i in 0..400 {
        let s = machine(&mut r);
        let n = [0, 1, 255, 688, 689, 4096, 163_840, 327_680, 400_000][r.below(9)];
        let mut img = r.bytes(n);
        // D88 머리를 그럴듯하게: 크기와 트랙 위치
        if n > 700 && i % 2 == 0 {
            img[0x1C..0x20].copy_from_slice(&(n as u32).to_le_bytes());
            for t in 0..164 {
                let off = if r.below(4) == 0 { r.next() as u32 } else { (688 + r.below(n - 688)) as u32 };
                img[0x20 + t * 4..][..4].copy_from_slice(&off.to_le_bytes());
            }
        }
        let f = s.hw.fdd.as_deref_mut().unwrap();
        let d = r.below(2);
        if i % 2 == 0 {
            f.insert_d88(d, img.leak());
        } else {
            f.insert(d, Some(img.leak()), r.below(2) != 0);
        }
        r.fill(&mut s.hw.ram);
        s.hw.ipl = false;
        // 디스크 카드 포트를 마구 두드리는 프로그램
        for (at, pair) in s.hw.ram.chunks_mut(8).enumerate().take(4000) {
            let _ = at;
            // LD BC,C000h+n / LD A,x / OUT (C),A / IN A,(C)
            pair.copy_from_slice(&[0x01, r.below(4) as u8, 0xC0, 0x3E, r.next() as u8, 0xED, 0x79, 0x00]);
        }
        s.cpu.pc = 0;
        run(s, &mut r, 8);
    }
}
