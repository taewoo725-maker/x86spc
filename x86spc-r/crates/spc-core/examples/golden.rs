//! 비교 실행기 (Rust 판). `tools/golden/golden.c` 와 같은 시나리오를 읽고 같은 줄을 낸다.
use chips::mc6847::{self, Font};
use spc_core::Spc1000;
use std::io::Write;

fn fnv(h: &mut u64, d: impl Iterator<Item = u8>) {
    for b in d {
        *h = (*h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3);
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("scenario");
    let text = std::fs::read_to_string(path).unwrap();
    let (mut rom, mut font, mut tape, mut end, mut keys) = (Vec::new(), Font::new(), None, 0u64, Vec::new());
    for l in text.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w[0] {
            "rom" => rom = std::fs::read(w[1]).unwrap(),
            "font" => assert!(font.load(&std::fs::read(w[1]).unwrap())),
            "tape" => tape = Some(Box::leak(std::fs::read(w[1]).unwrap().into_boxed_slice())),
            "end" => end = w[1].parse().unwrap(),
            "key" => keys.push((w[1].parse::<u64>().unwrap(), w[2].parse::<usize>().unwrap(), w[3].parse::<u32>().unwrap(), w[4] == "1")),
            _ => panic!("bad line {l}"),
        }
    }
    let mut slot = Box::new_uninit();
    let s = Spc1000::init_in(&mut slot);
    assert!(s.load_rom(&rom));
    s.reset();
    if let Some(t) = tape {
        s.hw.tape.insert(t);
    }
    let mut fb = vec![0u32; mc6847::W * mc6847::H];
    let mut out = std::io::BufWriter::new(std::io::stdout());
    let mut recorded = 0u64;
    let (mut rh, mut k) = (0xCBF2_9CE4_8422_2325u64, 0usize);
    for f in 0..end {
        while k < keys.len() && keys[k].0 <= f {
            s.key(keys[k].1, keys[k].2, keys[k].3);
            k += 1;
        }
        s.run_frame();
        let (mut vh, mut ah) = (0xCBF2_9CE4_8422_2325u64, 0xCBF2_9CE4_8422_2325u64);
        mc6847::render(&font, &s.hw.vram, s.hw.gmode, &mut fb);
        fnv(&mut vh, fb.iter().flat_map(|p| p.to_le_bytes()));
        fnv(&mut ah, s.hw.psg.buf[..s.hw.psg.buf_n].iter().flat_map(|v| v.to_le_bytes()));
        let mut tmp = [0u8; 256];
        loop {
            let n = s.hw.tape.take_recorded(&mut tmp);
            if n == 0 {
                break;
            }
            recorded += n as u64;
            fnv(&mut rh, tmp[..n].iter().copied());
        }
        writeln!(out, "{f} pc={:04X} t={} v={vh:016X} a={ah:016X} n={} tape={} rec={recorded}:{rh:016X}", s.cpu.pc, s.cpu.cycles, s.hw.psg.buf_n, s.hw.tape.bit).unwrap();
    }
}
