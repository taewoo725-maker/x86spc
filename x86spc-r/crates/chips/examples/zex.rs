// made in Kim.T.W. 수정일 : 2026-12-07
//! ZEXDOC/ZEXALL 을 새 Z80 코어(`msx_core::z80`)로 — 9.0.23 `tests/zextest.c`와 같은 규칙.
//! 사용: cargo run --release -p chips --example zex -- <file.com>

use chips::z80::{Bus, Z80};
use std::io::Write;
use std::time::Instant;

struct Flat {
    mem: Box<[u8; 65536]>,
}

impl Bus for Flat {
    #[inline(always)]
    fn read(&mut self, a: u16) -> u8 {
        self.mem[a as usize]
    }
    #[inline(always)]
    fn write(&mut self, a: u16, v: u8) {
        self.mem[a as usize] = v;
    }
    fn input(&mut self, _p: u16) -> u8 {
        0xFF
    }
    fn output(&mut self, _p: u16, _v: u8) {}
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("usage: zex-new <file.com> [m1wait]");
    let prog = std::fs::read(path).expect("read .com");
    let mut bus = Flat { mem: Box::new([0u8; 65536]) };
    bus.mem[0x100..0x100 + prog.len()].copy_from_slice(&prog);
    bus.mem[0x0000] = 0x76;
    bus.mem[0x0005] = 0xC9;
    bus.mem[0x0006] = 0x00;
    bus.mem[0x0007] = 0xF0;

    let mut z = Z80::new();
    z.m1_wait = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    z.pc = 0x0100;
    z.sp = 0xF000;
    println!("loaded {} bytes, m1_wait={} (chips z80)", prog.len(), z.m1_wait);

    let out = std::io::stdout();
    let mut out = out.lock();
    let mut line = Vec::<u8>::new();
    let mut fails = 0u32;
    let mut instr = 0u64;
    let t0 = Instant::now();
    let mut emit = |ch: u8, out: &mut std::io::StdoutLock| {
        let _ = out.write_all(&[ch]);
        line.push(ch);
        if ch == b'\n' {
            if line.windows(5).any(|w| w == b"ERROR") {
                fails += 1;
            }
            line.clear();
            let _ = out.flush();
        }
    };
    loop {
        if z.pc == 0x0005 {
            match z.bc as u8 {
                2 => emit(z.de as u8, &mut out),
                9 => {
                    let mut a = z.de;
                    while bus.mem[a as usize] != b'$' {
                        emit(bus.mem[a as usize], &mut out);
                        a = a.wrapping_add(1);
                    }
                }
                _ => {}
            }
        }
        if z.halted && z.pc == 0x0001 {
            break;
        }
        z.step(&mut bus);
        instr += 1;
    }
    let sec = t0.elapsed().as_secs_f64();
    let _ = writeln!(
        out,
        "\n--- done: {} instructions, {} T-states, {:.1} s ({:.0} MHz equiv), ERROR lines: {}",
        instr,
        z.cycles,
        sec,
        if sec > 0.0 { z.cycles as f64 / sec / 1e6 } else { 0.0 },
        fails
    );
    std::process::exit(i32::from(fails > 0));
}
