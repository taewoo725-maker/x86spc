//! 설정 (`\X86SPC.INI`): 음량·VDP-UNIT·마지막 폴더·바꾼 키. 메뉴가 닫힐 때 바뀌었으면 저장.

use core::fmt::Write;

use crate::keys::{Keymap, SPC_KEYS};

pub const PATH: &str = "X86SPC.INI";
pub const CAP: usize = 8192;

#[derive(Clone, Copy)]
pub struct Text {
    pub b: [u8; 256],
    pub n: usize,
}

impl Text {
    pub const EMPTY: Self = Self { b: [0; 256], n: 0 };
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
    pub fn from_str(s: &str) -> Self {
        let mut t = Self::EMPTY;
        if s.len() <= t.b.len() {
            t.b[..s.len()].copy_from_slice(s.as_bytes());
            t.n = s.len();
        }
        t
    }
}

#[derive(Clone, Copy)]
pub struct Settings {
    pub volume: u8,
    pub vdp_unit: bool,
    pub tape_dir: Text,
    pub disk_dir: Text,
}

impl Settings {
    pub const fn new() -> Self {
        Self { volume: 100, vdp_unit: true, tape_dir: Text::EMPTY, disk_dir: Text::EMPTY }
    }

    pub fn parse(&mut self, data: &[u8], map: &mut Keymap) {
        let text = core::str::from_utf8(data).unwrap_or("");
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "Volume" => self.volume = v.parse().ok().filter(|&n| n <= 100).unwrap_or(self.volume),
                "VdpUnit" => self.vdp_unit = v != "0",
                "TapeDir" => self.tape_dir = Text::from_str(v),
                "DiskDir" => self.disk_dir = Text::from_str(v),
                _ => {
                    // Key.<행>.<비트>=<코드 16진>,...
                    let mut p = k.split('.');
                    if p.next() != Some("Key") {
                        continue;
                    }
                    let (Some(Ok(row)), Some(Ok(bit))) = (p.next().map(str::parse::<u8>), p.next().map(str::parse::<u8>)) else { continue };
                    if !SPC_KEYS.iter().any(|e| e.1 == row && e.2 == bit) {
                        continue;
                    }
                    let mut codes = [0u8; 4];
                    let mut n = 0;
                    for c in v.split(',').filter_map(|c| u8::from_str_radix(c.trim(), 16).ok()).take(4) {
                        codes[n] = c;
                        n += 1;
                    }
                    map.assign(row, bit, &codes[..n]);
                }
            }
        }
    }

    /// `out` 에 INI 글. 쓴 바이트 수
    pub fn write(&self, map: &Keymap, out: &mut [u8]) -> usize {
        struct W<'a>(&'a mut [u8], usize);
        impl Write for W<'_> {
            fn write_str(&mut self, s: &str) -> core::fmt::Result {
                let e = self.1 + s.len();
                self.0.get_mut(self.1..e).ok_or(core::fmt::Error)?.copy_from_slice(s.as_bytes());
                self.1 = e;
                Ok(())
            }
        }
        let mut w = W(out, 0);
        let _ = write!(w, "Volume={}\r\nVdpUnit={}\r\nTapeDir={}\r\nDiskDir={}\r\n", self.volume, u8::from(self.vdp_unit), self.tape_dir.as_str(), self.disk_dir.as_str());
        for &(_, row, bit) in SPC_KEYS {
            if map.changed(row, bit) {
                let _ = write!(w, "Key.{row}.{bit}=");
                for (i, c) in map.codes(row, bit).enumerate() {
                    let _ = write!(w, "{}{c:02X}", if i > 0 { "," } else { "" });
                }
                let _ = w.write_str("\r\n");
            }
        }
        w.1
    }
}
