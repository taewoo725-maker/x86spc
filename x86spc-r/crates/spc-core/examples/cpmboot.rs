//! CP/M 부팅 시험: 디스크를 꽂고 부팅 메뉴에서 `C`, 뜨면 명령을 차례로 쳐서 화면 글자를 찍는다.
//!
//! `cargo run --release -p spc-core --example cpmboot -- spcall.rom sd725a.bin 디스크.dsk [명령 ...]`
//! 디스크 이미지는 메모리에서만 쓴다 (원본 파일은 그대로, 끝에 바뀐 바이트 수를 알림).
//! 환경 변수: `CPMBOOT_KEY=B` 부팅 메뉴에서 C 대신 누를 키, `CPMBOOT_B=이미지` 드라이브 B, `CPMBOOT_OUT=파일` 끝난 뒤 드라이브 A 내용, `CPMBOOT_RAM=파일` 본체 RAM 64KB 저장.
use chips::mc6847::{self, Font};
use spc_core::{Fdd, Spc1000};

/// (글자, 행, 비트) — `app/src/keys.rs` `SPC_KEYS` 에서 이 시험에 쓰는 것
const KEYS: &[(char, usize, u32)] = &[
    ('A', 1, 5), ('B', 3, 4), ('C', 1, 4), ('D', 3, 5), ('E', 3, 6), ('F', 4, 5), ('G', 5, 5), ('H', 6, 5), ('I', 8, 6),
    ('J', 7, 5), ('K', 8, 5), ('L', 9, 5), ('M', 5, 4), ('N', 4, 4), ('O', 9, 6), ('P', 7, 3), ('Q', 1, 6), ('R', 4, 6),
    ('S', 2, 5), ('T', 5, 6), ('U', 7, 6), ('V', 2, 4), ('W', 2, 6), ('X', 6, 3), ('Y', 6, 6), ('Z', 2, 2),
    ('1', 1, 7), ('2', 2, 7), ('3', 3, 7), ('4', 4, 7), ('5', 5, 7), ('6', 6, 7), ('7', 7, 7), ('8', 8, 7), ('9', 9, 7), ('0', 9, 3),
    (':', 8, 3), ('.', 7, 4), ('-', 9, 2), (' ', 1, 2), ('\r', 1, 3),
];

fn screen(s: &Spc1000) -> Vec<String> {
    let page = usize::from((s.hw.gmode >> 4) & 3) * 0x200;
    (0..16)
        .map(|r| {
            (0..32)
                .map(|c| match s.hw.vram[(page + r * 32 + c) & 0x1FFF] {
                    b @ 0x20..=0x7E => char::from(b),
                    0 => ' ',
                    _ => '?',
                })
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

fn run(s: &mut Spc1000, frames: u32) {
    for _ in 0..frames {
        s.run_frame();
    }
}

fn press(s: &mut Spc1000, ch: char) {
    // '=' 는 SHIFT(0행 1) + '-'
    let (ch, shift) = if ch == '=' { ('-', true) } else { (ch.to_ascii_uppercase(), false) };
    let &(_, row, bit) = KEYS.iter().find(|k| k.0 == ch).expect("없는 키");
    s.key(0, 1, shift);
    run(s, 4);
    s.key(row, bit, true);
    run(s, 8);
    s.key(row, bit, false);
    s.key(0, 1, false);
    run(s, 8);
}

/// 화면이 `quiet` 프레임 동안 그대로이고 디스크 모터가 멈출 때까지
fn settle(s: &mut Spc1000, quiet: u32, limit: u32) {
    let (mut last, mut same) = (screen(s), 0);
    for _ in 0..limit / 10 {
        run(s, 10);
        let now = screen(s);
        same = if now == last { same + 10 } else { 0 };
        last = now;
        if same >= quiet {
            break;
        }
    }
}

/// 글자 화면이면 글자를 찍고, `CPMBOOT_SHOT` 폴더가 있으면 화면 그림(PPM)도 남긴다 (CP/M 은 그래픽 화면에 글자를 그림)
fn show(title: &str, s: &Spc1000) {
    println!("--- {title} (프레임 {}, pc={:04X}, 화면 모드 {:02X})", s.frame_count, s.cpu.pc, s.hw.gmode);
    if s.hw.gmode & 0x08 == 0 {
        for l in screen(s) {
            println!("|{l}");
        }
    }
    if let Ok(dir) = std::env::var("CPMBOOT_SHOT") {
        let mut fb = vec![0u32; mc6847::W * mc6847::H];
        mc6847::render(&Font::new(), &s.hw.vram, s.hw.gmode, &mut fb);
        let mut out = format!("P6 {} {} 255\n", mc6847::W, mc6847::H).into_bytes();
        out.extend(fb.iter().flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8]));
        std::fs::write(format!("{dir}/shot_{:05}.ppm", s.frame_count), out).unwrap();
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    assert!(a.len() >= 3, "사용법: cpmboot spcall.rom sd725a.bin 디스크.dsk [명령 ...]");
    let s = Spc1000::init_in(Box::leak(Box::new_uninit()));
    assert!(s.load_rom(&std::fs::read(&a[0]).unwrap()), "본체 ROM 크기");
    let f = Fdd::init_in(Box::leak(Box::new_uninit()));
    assert!(f.load_rom(&std::fs::read(&a[1]).unwrap()), "디스크 카드 ROM 크기");
    s.attach_fdd(f);
    s.reset();
    let original = std::fs::read(&a[2]).unwrap();
    let image: &'static mut [u8] = original.clone().leak();
    let ptr = image.as_ptr();
    let len = image.len();
    let fdd = s.hw.fdd.as_deref_mut().unwrap();
    let ok = if a[2].ends_with(".d88") { fdd.insert_d88(0, image) } else { fdd.insert(0, Some(image), false) };
    assert!(ok, "디스크 크기·형식");

    if let Ok(b) = std::env::var("CPMBOOT_B") {
        let b: &'static mut [u8] = std::fs::read(b).unwrap().leak();
        assert!(s.hw.fdd.as_deref_mut().unwrap().insert(1, Some(b), false), "디스크 B 크기");
    }

    run(s, 180);
    show("부팅 메뉴", s);
    let key = std::env::var("CPMBOOT_KEY").ok().and_then(|k| k.chars().next()).unwrap_or('C');
    press(s, key);
    settle(s, 600, 6000);
    show("메뉴 키를 누른 뒤", s);
    for cmd in &a[3..] {
        for ch in cmd.chars() {
            press(s, ch);
        }
        press(s, '\r');
        settle(s, 600, 6000);
        show(cmd, s);
    }
    if let Ok(out) = std::env::var("CPMBOOT_RAM") {
        std::fs::write(out, s.hw.ram).unwrap();
    }
    // SAFETY: 카드가 쥔 조각과 같은 영역이며, 이 뒤로 기계를 돌리지 않는다
    let now = unsafe { core::slice::from_raw_parts(ptr, len) };
    let changed = original.iter().zip(now).filter(|(x, y)| x != y).count();
    println!("--- 디스크에서 바뀐 바이트: {changed}");
    if let Ok(out) = std::env::var("CPMBOOT_OUT") {
        std::fs::write(out, now).unwrap();
    }
}
