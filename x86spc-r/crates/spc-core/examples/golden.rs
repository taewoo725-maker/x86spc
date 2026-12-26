//! 비교 실행기 (Rust 판). `tools/golden/golden.c` 와 같은 시나리오를 읽고 같은 줄을 낸다.
use chips::mc6847::{self, Font};
use chips::tms9918::Tms9918;
use spc_core::Fdd;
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
    let (mut vdp, mut fddrom, mut disk, mut d88, mut joys, mut reload) = (false, None, None::<Vec<u8>>, false, Vec::new(), Vec::new());
    for l in text.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w[0] {
            "rom" => rom = std::fs::read(w[1]).unwrap(),
            "font" => assert!(font.load(&std::fs::read(w[1]).unwrap())),
            "tape" => tape = Some(Box::leak(std::fs::read(w[1]).unwrap().into_boxed_slice())),
            "vdp" => vdp = true,
            "fdd" => fddrom = Some(std::fs::read(w[1]).unwrap()),
            "disk" => {
                d88 = w[1].ends_with(".d88");
                disk = Some(std::fs::read(w[1]).unwrap());
            }
            "joy" => joys.push((w[1].parse::<u64>().unwrap(), w[2].parse::<u8>().unwrap())),
            "reload" => reload.push(w[1].parse::<u64>().unwrap()),
            "end" => end = w[1].parse().unwrap(),
            "key" => keys.push((w[1].parse::<u64>().unwrap(), w[2].parse::<usize>().unwrap(), w[3].parse::<u32>().unwrap(), w[4] == "1")),
            _ => panic!("bad line {l}"),
        }
    }
    // `reload N`: N 프레임에서 상태를 저장해 새 기계에 불러와 이어 감 (C 판 출력과 계속 같아야 함)
    let make = |disk: Option<Vec<u8>>, rom: &[u8], fddrom: &Option<Vec<u8>>, tape: Option<&'static [u8]>| -> &'static mut Spc1000 {
        let s = Spc1000::init_in(Box::leak(Box::new_uninit()));
        assert!(s.load_rom(rom));
        if vdp {
            // SAFETY: 모든 칸이 0 이 올바른 값
            let v: &'static mut Tms9918 = Box::leak(unsafe { Box::<Tms9918>::new_zeroed().assume_init() });
            s.attach_vdp(v);
        }
        if let Some(r) = fddrom {
            let f = Fdd::init_in(Box::leak(Box::new_uninit()));
            assert!(f.load_rom(r));
            s.attach_fdd(f);
        }
        s.reset();
        if let (Some(d), Some(f)) = (disk, s.hw.fdd.as_deref_mut()) {
            let d = d.leak();
            assert!(if d88 { f.insert_d88(0, d) } else { f.insert(0, Some(d), false) });
        }
        if let Some(t) = tape {
            s.hw.tape.insert(t);
        }
        s
    };
    let tape: Option<&'static [u8]> = tape.map(|t: &'static mut [u8]| &*t);
    let dn = disk.as_ref().map_or(0, Vec::len);
    let mut s = make(disk, &rom, &fddrom, tape);
    let mut j = 0;
    let mut fb = vec![0u32; mc6847::W * mc6847::H];
    let mut out = std::io::BufWriter::new(std::io::stdout());
    let mut recorded = 0u64;
    let (mut rh, mut k) = (0xCBF2_9CE4_8422_2325u64, 0usize);
    for f in 0..end {
        while k < keys.len() && keys[k].0 <= f {
            s.key(keys[k].1, keys[k].2, keys[k].3);
            k += 1;
        }
        while j < joys.len() && joys[j].0 <= f {
            s.hw.joy = joys[j].1;
            j += 1;
        }
        if reload.contains(&f) {
            let mut st = vec![0u8; 1 << 20];
            let n = s.save_state(&mut st).expect("save");
            let disk = s.hw.fdd.as_deref().and_then(|x| x.card.drive[0].data.as_deref().map(<[u8]>::to_vec));
            let new = make(disk, &rom, &fddrom, tape);
            assert!(new.load_state(&st[..n]), "load");
            new.hw.kbd = s.hw.kbd;
            new.hw.joy = s.hw.joy;
            s = new;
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
        let (mut ch, mut dh) = (0xCBF2_9CE4_8422_2325u64, 0xCBF2_9CE4_8422_2325u64);
        if let Some(v) = s.hw.vdp.as_deref() {
            fnv(&mut ch, v.fb.iter().copied());
            fnv(&mut ch, v.reg.iter().copied().chain([v.status]));
            fnv(&mut ch, v.vram.iter().copied());
        }
        if dn > 0 && (f + 1 == end || f % 100 == 0)
            && let Some(d) = s.hw.fdd.as_deref().and_then(|x| x.card.drive[0].data.as_deref())
        {
            fnv(&mut dh, d.iter().copied());
        }
        write!(out, "card={ch:016X} disk={dh:016X} ").unwrap();
        writeln!(out, "{f} pc={:04X} t={} v={vh:016X} a={ah:016X} n={} tape={} rec={recorded}:{rh:016X}", s.cpu.pc, s.cpu.cycles, s.hw.psg.buf_n, s.hw.tape.bit).unwrap();
    }
}
