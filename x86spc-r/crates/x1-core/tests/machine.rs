//! 기계 시험. 부팅 시험은 ROM(저장소에 없음)이 있을 때만 돌고, 없으면 건너뛴다.

use std::path::PathBuf;
use x1_core::{FRAME_CYCLES, HEIGHT, Model, Rom, WIDTH, X1, d88_is_2hd, is_d88, raw2d_to_d88};

fn machine(model: Model) -> Box<X1> {
    let mut slot = Box::new_uninit();
    X1::init_in(&mut slot, model);
    // SAFETY: init_in 이 모두 채움
    unsafe { slot.assume_init() }
}

fn rom_dir(name: &str) -> Option<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    ["../../usb/Machines", "../../../X86SPC 0.0.0/x86spc1000/machines", "../../../x86spc1000/machines"]
        .iter()
        .map(|d| root.join(d).join(name))
        .find(|d| d.join("ipl.rom").is_file())
}

fn load_roms(x: &mut X1, dir: &std::path::Path) {
    let roms = [
        ("ipl", Rom::Ipl),
        ("ank8", Rom::Ank8),
        ("ank16", Rom::Ank16),
        ("kanji1", Rom::Kanji(1)),
        ("kanji2", Rom::Kanji(2)),
        ("kanji3", Rom::Kanji(3)),
        ("kanji4", Rom::Kanji(4)),
    ];
    for (name, which) in roms {
        if let Ok(d) = std::fs::read(dir.join(format!("{name}.rom"))) {
            assert!(x.load_rom(which, &d), "{name}.rom");
        }
    }
    x.reset();
}

fn boots(model: Model, folder: &str) {
    let Some(dir) = rom_dir(folder) else {
        eprintln!("건너뜀: {folder} ROM 없음");
        return;
    };
    let mut x = machine(model);
    load_roms(&mut x, &dir);
    for _ in 0..600 {
        x.run_frame();
    }
    // IPL 이 부팅 장치를 고르는 화면: "F:Floppy"
    assert!(x.hw.tvram.windows(6).any(|w| w == b"Floppy"), "IPL 안내 글이 없음");
    let mut fb = vec![0u32; WIDTH * HEIGHT];
    x.render(&mut fb);
    let lit = fb.iter().filter(|&&p| p != 0).count();
    assert!((2000..40_000).contains(&lit), "켜진 점 {lit}");
}

#[test]
fn x1_boots() {
    boots(Model::X1, "X1");
}

#[test]
fn x1turbo_boots() {
    boots(Model::X1Turbo, "X1turbo");
}

/// ROM 없이: 문자 VRAM 3000h 에 'A' 를 쓰고 RAM 카운터를 올리는 작은 IPL
fn tiny(model: Model) -> Box<X1> {
    let mut x = machine(model);
    let prog = [
        0x31, 0x00, 0xF0, // ld sp,F000
        0x01, 0x00, 0x30, // ld bc,3000
        0x3E, 0x41, // ld a,'A'
        0xED, 0x79, // out (c),a
        0x21, 0x00, 0xC0, // ld hl,C000
        0x34, // inc (hl)
        0x18, 0xFD, // jr -3
    ];
    let mut ipl = [0u8; 4096];
    ipl[..prog.len()].copy_from_slice(&prog);
    assert!(x.load_rom(Rom::Ipl, &ipl));
    x.reset();
    x
}

#[test]
fn runs_one_frame() {
    let mut x = tiny(Model::X1);
    x.run_frame();
    assert_eq!(x.hw.tvram[0], b'A');
    assert!(x.cpu.cycles >= u64::from(FRAME_CYCLES));
    assert!((799..=801).contains(&x.audio_n), "표본 {}", x.audio_n);
}

#[test]
fn state_round_trip() {
    for model in [Model::X1, Model::X1Turbo] {
        let mut x = tiny(model);
        for _ in 0..3 {
            x.run_frame();
        }
        let mut a = vec![0u8; x.state_size()];
        assert_eq!(x.save_state(&mut a), Some(a.len()));
        assert_eq!(X1::state_model(&a), Some(model));
        for _ in 0..5 {
            x.run_frame();
        }
        let mut later = vec![0u8; a.len()];
        x.save_state(&mut later).unwrap();
        assert_ne!(a, later);
        assert!(x.load_state(&a));
        for _ in 0..5 {
            x.run_frame();
        }
        let mut again = vec![0u8; a.len()];
        x.save_state(&mut again).unwrap();
        assert!(again == later, "{model:?}: 불러온 뒤 같은 결과가 아님");
        a[100] ^= 1;
        assert!(!x.load_state(&a), "깨진 상태를 받음");
    }
}

#[test]
fn raw_disk_to_d88() {
    let raw: Vec<u8> = (0..4096 * 80).map(|i| (i / 256) as u8).collect();
    let mut out = vec![0u8; x1_core::RAW2D_D88_MAX];
    let n = raw2d_to_d88(&raw, &mut out).unwrap();
    out.truncate(n);
    assert!(is_d88(&out));
    assert!(!d88_is_2hd(&out));
    assert!(raw2d_to_d88(&raw[..100], &mut [0; 8192]).is_none());
    let mut x = machine(Model::X1);
    assert!(x.insert_d88(0, out.leak(), true).is_ok());
    assert!(x.insert_d88(1, vec![0u8; 100].leak(), false).is_err());
    assert_eq!(x.eject_disk(0).map(|d| d.len()), Some(n));
}

#[test]
fn turbo_only_hard_disk() {
    assert!(!machine(Model::X1).insert_hd(0, vec![0u8; 4096].leak()));
    assert!(machine(Model::X1Turbo).insert_hd(0, vec![0u8; 4096].leak()));
    assert!(!machine(Model::X1).fm_present());
    assert!(machine(Model::X1Turbo).fm_present());
}
