// made in Kim.T.W. 수정일 : 2026-12-26
//! 진짜 글꼴(`usb/fonts`)로 그려 `target/ui/*.ppm` 을 남긴다. 글꼴이 없으면 건너뜀 (`python -I crates/ui/tools/mkfonts.py`).

use std::io::Write;
use std::path::PathBuf;
use ui::*;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fonts() -> Option<Fonts> {
    let mut d: [&'static [u8]; 4] = [&[]; 4];
    for (slot, p) in d.iter_mut().zip(FONT_PATHS) {
        let path = root().join("usb").join(p.trim_start_matches('\\').replace('\\', "/"));
        *slot = Box::leak(std::fs::read(path).ok()?.into_boxed_slice());
    }
    Some(Fonts::load(d[0], d[1], d[2], d[3]).unwrap())
}

/// 에뮬레이터 화면 흉내 바탕 위에 그려 저장. 버퍼 밖(stride 여백)은 건드리지 않는지도 본다
fn save(name: &str, w: u32, h: u32, draw: impl FnOnce(&mut Canvas<'_>)) {
    let stride = w + 13;
    let mut buf = vec![0x00FF_00FFu32; (stride * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let inside = x > w / 10 && x < w * 9 / 10 && y > h / 12 && y < h * 11 / 12;
            buf[(y * stride + x) as usize] = if inside { 0x0000_6000 } else { 0 };
        }
    }
    draw(&mut Canvas::new(&mut buf, w, h, stride));
    for row in buf.chunks(stride as usize) {
        assert!(row[w as usize..].iter().all(|&v| v == 0x00FF_00FF));
    }
    let dir = root().join("target/ui");
    std::fs::create_dir_all(&dir).unwrap();
    let mut out = std::fs::File::create(dir.join(format!("{name}.ppm"))).unwrap();
    write!(out, "P6\n{w} {h}\n255\n").unwrap();
    let px: Vec<u8> = buf
        .chunks(stride as usize)
        .flat_map(|r| &r[..w as usize])
        .flat_map(|&v| [(v >> 16) as u8, (v >> 8) as u8, v as u8])
        .collect();
    out.write_all(&px).unwrap();
}

#[test]
fn render_windows() {
    let Some(f) = fonts() else {
        eprintln!("usb/fonts 없음 - 건너뜀");
        return;
    };
    let shortcuts = [(Action::Reset, "F12"), (Action::Pause, "Pause")];
    let disabled = [Action::Disk];
    let st = MenuState {
        volume: 75,
        vdp_unit: true,
        tape: Some("한글 게임 모음집 제1권.tap"),
        disk: [Some("SD725_SYSTEM.d88"), None],
        disk_busy: [true, false],
        shortcuts: &shortcuts,
        disabled: &disabled,
        machine: "삼성 SPC-1000",
        ..MenuState::default()
    };
    let open = |keys: &[Key]| {
        let mut mb = MenuBar::new();
        mb.show(&st);
        for &k in keys {
            mb.key(k, &st);
        }
        mb
    };
    let tape = open(&[Key::Enter, Key::Right]);
    let vol = open(&[Key::Down, Key::Down, Key::Enter, Key::Down, Key::Enter]);
    let run = open(&[Key::Down, Key::Enter]);
    for (name, w, h, mb) in [
        ("menu_tape_1280x800", 1280, 800, tape),
        ("menu_tape_3840x2160", 3840, 2160, tape),
        ("menu_tape_640x480", 640, 480, tape),
        ("menu_volume_1280x800", 1280, 800, vol),
        ("menu_run_1920x1080", 1920, 1080, run),
    ] {
        save(name, w, h, |c| {
            let r = mb.draw(c, &f, &st);
            assert!(r.x + r.w <= w && r.y + r.h <= h);
        });
    }

    let names = [
        ("게임", true, 0),
        ("BASIC", true, 0),
        ("갤러그.tap", false, 18_432),
        ("아주 아주 긴 이름의 카세트 테이프 파일 - 한글과 영문이 섞여서 칸을 넘어가는 경우를 확인합니다 (1984).tap", false, 65_536),
        ("demo.cas", false, 800),
    ];
    let mut entries: Vec<Entry> = names
        .iter()
        .map(|&(name, is_dir, size)| Entry { name, is_dir, size })
        .collect();
    let more: Vec<String> = (1..30).map(|i| format!("tape{i:02}.tap")).collect();
    entries.extend(more.iter().map(|n| Entry {
        name: n,
        is_dir: false,
        size: 4096,
    }));
    let mut order = [0u16; 64];
    let n = sort_entries(&entries, &mut order);
    let view = PickerView {
        title: "테이프 넣기",
        path: "TAPE\\한글 게임",
        entries: &entries,
        order: &order[..n],
        has_parent: true,
        empty: "(폴더나 카세트 테이프가 없습니다)",
    };
    for (name, w, h) in [("picker_1280x800", 1280, 800), ("picker_640x480", 640, 480)] {
        let mut p = Picker::new();
        p.select(&view, names[3].0);
        save(name, w, h, |c| {
            p.draw(c, &f, &view);
        });
    }
    let empty = PickerView {
        title: "디스크 A",
        path: "",
        entries: &[],
        order: &[],
        has_parent: false,
        empty: "(폴더나 디스크 이미지가 없습니다)",
    };
    save("picker_empty_1280x800", 1280, 800, |c| {
        Picker::new().draw(c, &f, &empty);
    });
    save("about_1280x800", 1280, 800, |c| {
        About::new().draw(c, &f, "버전 0.0.1", ABOUT_TEXT);
    });
    // 아주 작은 화면에서도 죽지 않음
    for (w, h) in [(1, 1), (40, 30), (320, 200)] {
        let mut buf = vec![0u32; w * h];
        let mut c = Canvas::new(&mut buf, w as u32, h as u32, w as u32);
        tape.draw(&mut c, &f, &st);
        Picker::new().draw(&mut c, &f, &view);
        About::new().draw(&mut c, &f, "1", ABOUT_TEXT);
    }
}

#[test]
fn render_media_windows() {
    let Some(f) = fonts() else {
        eprintln!("usb/fonts 없음 - 건너뜀");
        return;
    };
    let mut st = TapeState {
        present: true,
        size_kb: 40,
        pos_kb: 12,
        motor: false,
        recent_n: 3,
        ..TapeState::default()
    };
    st.name.push("galaga.tap");
    for (i, n) in ["galaga.tap", "자동차 경주.cas", "block.tap"].iter().enumerate() {
        st.recent[i].push(n);
    }
    for (w, h) in [(1280, 800), (1024, 768), (1920, 1080), (640, 480)] {
        let mut tape = TapeWin::new(&st);
        save(&format!("tape_{w}x{h}"), w, h, |c| {
            tape.draw(c, &f);
        });
        let mut drives = [Drive { n: 0, present: true, set: (1, 1), ..Drive::default() }, Drive { n: 1, set: (1, 1), ..Drive::default() }];
        drives[0].name.push("SPC_DOS.d88");
        let mut disk = DiskWin::new(&drives);
        disk.add_recent("SPC_DOS.d88");
        save(&format!("disk_{w}x{h}"), w, h, |c| {
            disk.draw(c, &f);
        });
        save(&format!("running_{w}x{h}"), w, h, |c| {
            draw_running(c, &f, "galaga.tap", 12, 40, 0);
        });
    }
    // 넣는 움직임 중간: 카세트가 날아가고, 디스크가 들어간다
    let mut tape = TapeWin::new(&st);
    tape.inserted();
    tape.step(0);
    tape.step(500);
    save("tape_loading_1280x800", 1280, 800, |c| {
        tape.draw(c, &f);
    });
    let mut d = Drive { n: 0, present: true, set: (2, 3), ..Drive::default() };
    d.name.push("game2.d88");
    let mut disk = DiskWin::new(&[d, Drive { n: 1, set: (1, 1), ..Drive::default() }]);
    disk.focus(0, true);
    disk.step(0);
    disk.step(700);
    save("disk_loading_1280x800", 1280, 800, |c| {
        disk.draw(c, &f);
    });
    // 아주 작은 화면에서도 죽지 않음
    for (w, h) in [(1, 1), (40, 30), (320, 200)] {
        let mut buf = vec![0u32; w * h];
        let mut c = Canvas::new(&mut buf, w as u32, h as u32, w as u32);
        tape.draw(&mut c, &f);
        disk.draw(&mut c, &f);
        draw_running(&mut c, &f, "a", 1, 0, 0);
    }
}

#[test]
fn missing_or_broken_font_is_reported() {
    assert_eq!(Fonts::load(&[], &[], &[], &[]).err(), Some(FontError::Missing));
    assert_eq!(
        Fonts::load(b"X8F1 not this one...", &[], &[], &[]).err(),
        Some(FontError::BadFormat)
    );
    assert_eq!(
        Fonts::load(b"UIF1\x20\0\x1f\0\x27\0\0\0\xff\xff\xff\xff", &[], &[], &[]).err(),
        Some(FontError::BadFormat)
    );
}
