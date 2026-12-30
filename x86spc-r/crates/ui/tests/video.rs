//! 화면 설정·PNG·WAV

use ui::{VideoPrefs, png, wav_header};

#[test]
fn prefs_ini_roundtrip() {
    let mut a = VideoPrefs::new();
    for (k, v) in [("Monitor", "2"), ("Scanlines", "40"), ("Aspect", "1"), ("ShotFull", "0")] {
        assert!(a.parse(k, v));
    }
    assert_eq!((a.monitor, a.scanlines, a.aspect, a.shot_full), (2, 40, 0, false));
    let mut s = String::new();
    a.write(&mut s).unwrap();
    let mut b = VideoPrefs::new();
    for line in s.lines() {
        let (k, v) = line.split_once('=').unwrap();
        assert!(b.parse(k, v));
    }
    assert_eq!(a, b);
    assert!(!b.parse("Volume", "1"));
}

#[test]
fn tint_place_scanlines() {
    let mut v = VideoPrefs { aspect: ui::ASPECT_INT, ..VideoPrefs::new() };
    assert_eq!(v.place(1280, 800, 320, 240), (160, 40, 960, 720));
    v.aspect = ui::ASPECT_43;
    assert_eq!(v.place(1920, 1080, 640, 400), (240, 0, 1440, 1080));
    assert_eq!(v.place(1024, 1280, 320, 240), (0, 256, 1024, 768));
    v.aspect = ui::ASPECT_FULL;
    assert_eq!(v.place(1920, 1080, 320, 240), (0, 0, 1920, 1080));
    v.monitor = 3;
    assert_eq!(v.tint(0x00FF_FFFF), 0x00FF_B200);
    v.monitor = 0;
    v.scanlines = 50;
    let mut back = [0u32; 6 * 4];
    v.blit(&mut back, 6, (1, 0, 4, 4), &[0x0080_4020, 0x0020_4080], 2, 1);
    assert_eq!(back[..6], [0, 0x80_4020, 0x80_4020, 0x20_4080, 0x20_4080, 0]);
    assert_eq!(back[18..24], [0, 0x40_2010, 0x40_2010, 0x10_2040, 0x10_2040, 0]);
}

#[test]
fn png_decodes_back() {
    let (w, h) = (97, 61);
    let px = |x: usize, y: usize| if y < 30 { 0x0010_20F0 } else { ((x * 7 + y * 13) as u32).wrapping_mul(0x0001_0307) & 0x00FF_FFFF };
    let mut raw = vec![0u8; (w * 3 + 1) * h];
    let mut out = vec![0u8; 1 << 16];
    let n = png(w, h, px, &mut raw, &mut out).unwrap();
    let (mut idat, mut work) = (vec![0u8; 1 << 16], vec![0u8; 1 << 20]);
    let img = title::pngdec::decode(&out[..n], &mut idat, &mut work, w as u32, h as u32).expect("decode");
    for y in 0..h {
        for x in 0..w {
            let c = img.rgba(x as u32, y as u32);
            assert_eq!(((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32, px(x, y), "{x},{y}");
        }
    }
    assert!(png(w, h, px, &mut raw, &mut out[..80]).is_none());
}

#[test]
fn wav_sizes() {
    let h = wav_header(1000);
    assert_eq!(u32::from_le_bytes(h[4..8].try_into().unwrap()), 1036);
    assert_eq!(u32::from_le_bytes(h[24..28].try_into().unwrap()), 48_000);
    assert_eq!(u32::from_le_bytes(h[28..32].try_into().unwrap()), 96_000);
    assert_eq!(u32::from_le_bytes(h[40..44].try_into().unwrap()), 1000);
}
