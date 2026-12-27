//! ROM 파일 없이 도는 시험: 망가진 입력에 죽지 않는가, 상태 저장, 화면, 키 표.

use spc1500_core::{FB_H, FB_W, Fdd, Spc1500, joy_from_pad, key};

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

fn machine(r: &mut Rng) -> &'static mut Spc1500 {
    let s = Spc1500::init_in(Box::leak(Box::new_uninit()));
    assert!(s.load_ipl(&r.bytes(32768)));
    assert!(s.load_basic(&r.bytes(32768)));
    for b in 0..4 {
        assert!(s.load_font(b, &r.bytes(8192)));
    }
    assert!(!s.load_font(4, &r.bytes(8192)) && !s.load_ipl(&[0; 100]));
    let f = Fdd::init_in(Box::leak(Box::new_uninit()));
    assert!(f.insert(0, Some(r.bytes(327_680).leak()), false));
    s.attach_fdd(f);
    s.reset();
    s
}

fn run(s: &mut Spc1500, r: &mut Rng, frames: u32) {
    for _ in 0..frames {
        s.hw.kbd[r.below(10)] = r.next() as u8;
        s.run_frame();
    }
}

#[test]
fn random_programs_and_screens() {
    let mut r = Rng(0x1234_5678_9ABC_DEF1);
    let mut fb = vec![0u32; FB_W * FB_H];
    for _ in 0..40 {
        let s = machine(&mut r);
        r.fill(&mut s.hw.ram);
        r.fill(&mut s.hw.vram);
        r.fill(&mut s.hw.crtc);
        r.fill(&mut s.hw.pal);
        let tape: &'static [u8] = r.bytes(20000).leak();
        s.hw.tape.insert(tape);
        s.hw.ram_sel = r.below(2) != 0;
        s.cpu.pc = r.next() as u16;
        run(s, &mut r, 30);
        s.render(&mut fb);
        for _ in 0..20 {
            r.fill(&mut s.hw.crtc);
            s.hw.crtc[9] = if r.below(2) != 0 { 15 } else { 7 };
            s.render(&mut fb);
        }
    }
}

#[test]
fn state_round_trip_and_corruption() {
    let mut r = Rng(0x0BAD_5EED_1234_5678);
    let s = machine(&mut r);
    run(s, &mut r, 30);
    let mut good = vec![0; s.state_size()];
    assert_eq!(s.save_state(&mut good), Some(good.len()));
    run(s, &mut r, 10);
    assert!(s.load_state(&good));
    let mut again = vec![0; good.len()];
    s.save_state(&mut again).unwrap();
    assert_eq!(again, good);
    for _ in 0..200 {
        let mut bad = good.clone();
        let i = r.below(bad.len());
        bad[i] ^= 1 << r.below(8);
        assert!(!s.load_state(&bad));
    }
    assert!(!s.load_state(&good[..good.len() - 1]));
    s.hw.fdd = None;
    assert!(!s.load_state(&good), "디스크 카드 구성이 다르면 거절");
}

#[test]
fn keys_and_pad() {
    assert_eq!(key::ascii_key(b'r'), Some((4, 6, false)));
    assert_eq!(key::ascii_key(b'R'), Some((4, 6, false)).map(|(a, b, _)| (a, b, true)));
    assert_eq!(key::ascii_key(b'\n'), Some((1, 3, false)));
    assert_eq!(key::ascii_key(b'"'), Some((8, 3, true)));
    assert_eq!(key::ascii_key(0), None);
    assert_eq!(key::key_name(key::SHIFT.0, key::SHIFT.1), Some("Shift"));
    assert_eq!(key::key_name(key::HANGUL.0, key::HANGUL.1), Some("Hangul"));
    assert_eq!(key::key_name(0, 0), None);
    assert_eq!([joy_from_pad(1), joy_from_pad(8), joy_from_pad(16), joy_from_pad(32), joy_from_pad(0xC0)], [1, 8, 0x20, 0x40, 0]);
}
