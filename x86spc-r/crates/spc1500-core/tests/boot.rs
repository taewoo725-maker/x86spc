//! 실제 ROM 부팅 시험. C 판 `tests/spc1500_boot_test.sh` 를 옮김 (화면 해시는 C 판 정답값).
//! ROM 폴더: 환경 변수 `SPC1500_ROMS`, `usb/Machines/SPC-1500`, C 판 `machines/SPC-1500`. 없으면 건너뜀.

use std::path::PathBuf;

use spc1500_core::{FB_H, FB_W, Fdd, Spc1500, key};

struct Roms {
    ipl: Vec<u8>,
    basic: Vec<u8>,
    font: [Vec<u8>; 4],
}

fn roms() -> Option<Roms> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut dirs: Vec<PathBuf> = std::env::var_os("SPC1500_ROMS").map(PathBuf::from).into_iter().collect();
    for d in ["x86spc-r/usb", "X86SPC 0.0.0/x86spc1000", "x86spc1000"] {
        let base = root.join(d);
        dirs.push(base.join(if d.ends_with("usb") { "Machines/SPC-1500" } else { "machines/SPC-1500" }));
    }
    let found = dirs.iter().find_map(|d| {
        let read = |n: &str| std::fs::read(d.join(n)).ok();
        Some(Roms {
            ipl: read("ipl.rom")?,
            basic: read("basic.rom")?,
            font: [read("ss150fnt.bin")?, read("ss151fnt.bin")?, read("ss152fnt.bin")?, read("ss153fnt.bin")?],
        })
    });
    if found.is_none() {
        eprintln!("SKIP: SPC-1500 ROM 없음");
    }
    found
}

fn machine(r: &Roms) -> &'static mut Spc1500 {
    let s = Spc1500::init_in(Box::leak(Box::new_uninit()));
    assert!(s.load_ipl(&r.ipl) && s.load_basic(&r.basic));
    for (i, f) in r.font.iter().enumerate() {
        assert!(s.load_font(i, f));
    }
    s.reset();
    s
}

/// `frames` 프레임. 400 프레임에 (행, 비트) `menu` 를 6프레임 누르고, 1000 프레임부터 `text` 를 친다 (C 판 시험기와 같은 때)
fn run(s: &mut Spc1500, frames: u32, menu: Option<(usize, u32)>, text: &str) -> Vec<u8> {
    let text = text.as_bytes();
    let (mut at, mut next, mut down) = (0, 1000, None);
    let mut recorded = Vec::new();
    for f in 0..frames {
        if let Some((r, b)) = menu {
            if f == 400 {
                s.key(r, b, true);
            }
            if f == 406 {
                s.key(r, b, false);
            }
        }
        if f >= next {
            if let Some((r, b, shift)) = down.take() {
                s.key(r, b, false);
                if shift {
                    s.key(key::SHIFT.0, key::SHIFT.1, false);
                }
                at += 1;
                next = f + 6;
            } else if at < text.len() {
                if let Some((r, b, shift)) = key::ascii_key(text[at]) {
                    if shift {
                        s.key(key::SHIFT.0, key::SHIFT.1, true);
                    }
                    s.key(r, b, true);
                    down = Some((r, b, shift));
                    next = f + 6;
                } else {
                    at += 1;
                    next = f;
                }
            }
        }
        s.run_frame();
        let mut tmp = [0; 256];
        loop {
            let n = s.hw.tape.take_recorded(&mut tmp);
            if n == 0 {
                break;
            }
            recorded.extend_from_slice(&tmp[..n]);
        }
    }
    recorded
}

/// 글자 화면 (줄 끝 빈칸 뺌)
fn screen(s: &Spc1500) -> Vec<String> {
    let c = &s.hw.crtc;
    let cols = if c[1] != 0 { usize::from(c[1]) } else { 80 };
    let rows = if c[6] != 0 { usize::from(c[6]) } else { 25 };
    let start = usize::from(c[12]) << 8 | usize::from(c[13]);
    (0..rows.min(50))
        .map(|r| {
            let line: String = (0..cols)
                .map(|x| match s.hw.vram[0x1000 + ((start + r * cols + x) & 0x7FF)] {
                    ch @ 0x20..0x7F => ch as char,
                    0 => ' ',
                    _ => '.',
                })
                .collect();
            line.trim_end().to_string()
        })
        .collect()
}

fn hash(s: &Spc1500) -> u32 {
    let mut fb = vec![0u32; FB_W * FB_H];
    s.render(&mut fb);
    fb.iter().flat_map(|p| p.to_le_bytes()).fold(2_166_136_261u32, |h, b| (h ^ u32::from(b)).wrapping_mul(16_777_619))
}

const R: Option<(usize, u32)> = Some((4, 6));
const F: Option<(usize, u32)> = Some((4, 5));

#[test]
fn boot_menu_and_basic() {
    let Some(roms) = roms() else { return };
    let s = machine(&roms);
    run(s, 300, None, "");
    assert!(screen(s).iter().any(|l| l.contains("[F, R,")), "{:#?}", screen(s));
    assert_eq!(hash(s), 0xDE53_F7AC, "부팅 메뉴 화면");
    let s = machine(&roms);
    run(s, 900, R, "");
    let text = screen(s);
    assert!(text.iter().any(|l| l.contains("Bytes free")) && text.iter().any(|l| l.starts_with("OK")), "{text:#?}");
    assert_eq!(hash(s), 0x5CF2_870C, "BASIC 화면");
}

#[test]
fn typing_runs_basic() {
    let Some(roms) = roms() else { return };
    let s = machine(&roms);
    run(s, 3200, R, "print \"AB\";2*3+(4-1)/3\n");
    assert!(screen(s).iter().any(|l| l == "AB 7"), "{:#?}", screen(s));
    let s = machine(&roms);
    run(s, 4500, R, "10 for i=1 to 3\n20 print i;\n30 next\nrun\n");
    assert!(screen(s).iter().any(|l| l == " 1  2  3"), "{:#?}", screen(s));
}

#[test]
fn graphics_match_c() {
    let Some(roms) = roms() else { return };
    for (vres400, want) in [(false, 0x6732_8465u32), (true, 0x9F0A_C1BC)] {
        let s = machine(&roms);
        s.set_dip(true, true, vres400);
        run(s, 6000, R, "cls\nline(0,0)-(100,100)\ncircle(320,100),80\n");
        assert_eq!(hash(s), want, "vres400={vres400}");
    }
}

/// C 판 `tools/mkfd15test.py` 와 같은 부팅 시험 디스크
fn boot_disk() -> &'static mut [u8] {
    let msg = b"FDD BOOT OK\0";
    let mut code = vec![0x01, 0x00, 0x30, 0x21, 0, 0, 0x7E, 0xB7, 0x28, 0x06, 0xED, 0x79, 0x23, 0x03, 0x18, 0xF6, 0x18, 0xFE];
    let at = 0x2000 + code.len() as u16;
    code[4..6].copy_from_slice(&at.to_le_bytes());
    code.extend_from_slice(msg);
    let mut img = vec![0xE5; 40 * 2 * 16 * 256];
    img[..256].fill(0);
    img[0] = 1;
    img[0x0E..0x11].copy_from_slice(b"SYS");
    for (p, v) in [(0x12, code.len() as u16), (0x14, 0x2000), (0x16, 0x2000), (0x1E, 1)] {
        img[p..p + 2].copy_from_slice(&v.to_le_bytes());
    }
    img[256..256 + code.len()].copy_from_slice(&code);
    img.leak()
}

#[test]
fn floppy_boot_and_drive_select() {
    let Some(roms) = roms() else { return };
    for (a, b, booted) in [(true, false, true), (false, true, false), (true, true, true)] {
        let s = machine(&roms);
        let f = Fdd::init_in(Box::leak(Box::new_uninit()));
        if a {
            assert!(f.insert(0, Some(boot_disk()), false));
        }
        if b {
            assert!(f.insert(1, Some(boot_disk()), false));
        }
        s.attach_fdd(f);
        run(s, 1500, F, "");
        let text = screen(s);
        assert_eq!(text.iter().any(|l| l.starts_with("FDD BOOT OK")), booted, "A={a} B={b} {text:#?}");
        if !booted {
            assert!(text.iter().any(|l| l.ends_with(" BASIC")), "빈 드라이브 A 는 메뉴로: {text:#?}");
        }
    }
}

#[test]
fn cassette_round_trip() {
    let Some(roms) = roms() else { return };
    let mut tape = b"SPC-1000.CASfmt\0".to_vec();
    let s = machine(&roms);
    tape.extend(run(s, 9000, R, "10 print 12345\nsave \"a\"\n"));
    s.hw.tape.motor = false;
    let mut tmp = [0; 1024];
    let n = s.hw.tape.take_recorded(&mut tmp);
    tape.extend_from_slice(&tmp[..n]);
    assert!(tape.len() > 1000, "녹음된 것이 없음: {}", tape.len());
    let s = machine(&roms);
    s.hw.tape.insert(tape.leak());
    // LOAD 가 끝날 때까지 빈 줄로 기다림
    let text = format!("load \"a\"{}list\nrun\n", "\n".repeat(250));
    run(s, 24000, R, &text);
    let text = screen(s);
    assert!(text.iter().any(|l| l == "10 PRINT 12345") && text.iter().any(|l| l == " 12345"), "{text:#?}");
}
