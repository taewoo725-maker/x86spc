//! 화면 없이 돌려 보기 (C 판과 대조용):
//! `cargo run --release -p x1-core --example x1run -- <0|1> <ROM 폴더> <프레임> <디스크.d88|-> <프레임:코드,...|-> [화면.ppm]`
use std::io::Write as _;
use x1_core::{Model, Rom, WIDTH, X1};

fn fnv(h: u64, b: &[u8]) -> u64 {
    b.iter().fold(h, |h, &v| (h ^ u64::from(v)).wrapping_mul(0x0100_0000_01B3))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let model = if a[0] == "0" { Model::X1 } else { Model::X1Turbo };
    let frames: u32 = a[2].parse().unwrap();
    let mut slot = Box::new_uninit();
    let x = X1::init_in(&mut slot, model);
    let roms = [("ipl", Rom::Ipl), ("ank8", Rom::Ank8), ("ank16", Rom::Ank16), ("kanji1", Rom::Kanji(1)), ("kanji2", Rom::Kanji(2)), ("kanji3", Rom::Kanji(3)), ("kanji4", Rom::Kanji(4))];
    for (name, which) in roms.into_iter().take(if model == Model::X1 { 3 } else { 7 }) {
        if let Ok(d) = std::fs::read(format!("{}/{name}.rom", a[1])) {
            x.load_rom(which, &d);
        }
    }
    x.reset();
    x.set_time(2026, 11, 19, 4, 12, 0, 0);
    if a[3] != "-" {
        x.insert_d88(0, std::fs::read(&a[3]).unwrap().leak(), false).map_err(|_| "D88 아님").unwrap();
    }
    let keys: Vec<(u32, u16)> = a[4].split(',').filter_map(|k| k.split_once(':')).map(|(f, c)| (f.parse().unwrap(), c.parse().unwrap())).collect();
    let mut audio = 0xcbf2_9ce4_8422_2325u64;
    let mut fb = vec![0u32; WIDTH * x1_core::HEIGHT];
    let seed = 0xcbf2_9ce4_8422_2325u64;
    for f in 1..=frames {
        for &(at, code) in &keys {
            if f == at {
                x.key_code(code, true);
            }
            if f == at + 6 {
                x.key_code(code, false);
            }
        }
        // run_frame 은 빈 매트릭스의 게임 키를 넣으므로 C 판 구동기와 같음
        x.run_frame();
        for i in 0..x.audio_n {
            audio = fnv(audio, &x.audio_l[i].to_le_bytes());
            audio = fnv(audio, &x.audio_r[i].to_le_bytes());
        }
        if f % 60 == 0 || f == frames {
            x.render(&mut fb);
            let fbh = fb.iter().fold(seed, |h, p| fnv(h, &p.to_le_bytes()));
            println!("f={f} pc={:04x} sp={:04x} cyc={} fb={fbh:016x} ram={:016x} au={audio:016x}", x.cpu.pc, x.cpu.sp, x.cpu.cycles, fnv(seed, &x.hw.ram));
        }
    }
    if let Some(path) = a.get(5) {
        let mut o = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        writeln!(o, "P6 640 400 255").unwrap();
        for p in &fb {
            o.write_all(&p.to_be_bytes()[1..]).unwrap();
        }
    }
}
