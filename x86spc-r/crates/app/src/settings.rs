//! 설정 (`\X86SPC.INI`): 음량·VDP-UNIT·마지막 폴더·바꾼 키. 메뉴가 닫힐 때 바뀌었으면 저장.

use core::fmt::Write;

use crate::keys::{Keymap, LAYOUTS, keys_of};

/// 바꾼 키의 설정 이름 (배열마다). 첫 것은 전부터 쓰던 SPC-1000
const KEY_PREFIX: [&str; LAYOUTS] = ["Key", "Key15", "KeyX1", "KeyX1t"];

pub const PATH: &str = "X86SPC.INI";
pub const CAP: usize = 8192;
pub const RECENT: usize = 8;

/// 최근에 넣은 파일 경로 (맨 앞이 가장 최근)
#[derive(Clone, Copy)]
pub struct Recent {
    pub list: [Text; RECENT],
    pub n: usize,
}

impl Recent {
    pub const EMPTY: Self = Self { list: [Text::EMPTY; RECENT], n: 0 };

    /// 맨 앞에 넣음 (같은 것은 옮김)
    pub fn add(&mut self, path: &str) {
        let t = Text::from_str(path);
        if t.n == 0 {
            return;
        }
        let at = self.list[..self.n].iter().position(|x| x.as_str() == path).unwrap_or_else(|| {
            self.n = (self.n + 1).min(RECENT);
            self.n - 1
        });
        self.list.copy_within(0..at, 1);
        self.list[0] = t;
    }

    fn push_back(&mut self, v: &str) {
        let t = Text::from_str(v);
        if t.n > 0 && self.n < RECENT {
            self.list[self.n] = t;
            self.n += 1;
        }
    }
}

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
    /// 속도 % (100·200·400, 0 = 최대)
    pub speed: u16,
    /// 테이프·디스크 모터가 도는 동안 제한 없이 (테이프는 읽는 소리를 들을 수 있게 처음에는 끔)
    pub tape_fast: bool,
    pub disk_fast: bool,
    pub tape_dir: Text,
    pub disk_dir: Text,
    /// X1 turbo 에 넣어 둔 하드디스크 파일
    pub hd: Text,
    /// X1 turbo 에 꽂아 둔 ROM 카드 파일
    pub cart: Text,
    /// 본체 스위치
    pub board: ui::Board,
    pub tape_recent: Recent,
    pub disk_recent: Recent,
    /// 기종 번호 (`machine::Kind`)
    pub machine: usize,
    /// 입력 장치 (조이스틱 포트·키, 마우스)
    pub input: ui::InputState,
    /// 믹서 (마스터 음량은 `volume`)
    pub mixer: ui::Mixer,
    /// 화면 (모니터 색·스캔라인·비율)
    pub video: ui::VideoPrefs,
}

impl Settings {
    pub const fn new() -> Self {
        Self { volume: 100, vdp_unit: true, speed: 100, tape_fast: false, disk_fast: false, tape_dir: Text::EMPTY, disk_dir: Text::EMPTY, hd: Text::EMPTY, cart: Text::EMPTY, board: ui::Board::new(), tape_recent: Recent::EMPTY, disk_recent: Recent::EMPTY, machine: 0, input: ui::InputState::new(), mixer: ui::Mixer::new(), video: ui::VideoPrefs::new() }
    }

    pub fn parse(&mut self, data: &[u8], map: &mut Keymap) {
        let text = core::str::from_utf8(data).unwrap_or("");
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "Volume" => self.volume = v.parse().ok().filter(|&n| n <= 100).unwrap_or(self.volume),
                "VdpUnit" => self.vdp_unit = v != "0",
                "Speed" => self.speed = v.parse().ok().filter(|n| [0, 100, 200, 400].contains(n)).unwrap_or(100),
                "TapeFast" => self.tape_fast = v != "0",
                "DiskAccel" => self.disk_fast = v != "0",
                "TapeDir" => self.tape_dir = Text::from_str(v),
                "HardDisk" => self.hd = Text::from_str(v),
                "CartPath" => self.cart = Text::from_str(v),
                _ if self.board.parse(k, v) => {}
                "DiskDir" => self.disk_dir = Text::from_str(v),
                "Machine" => self.machine = crate::machine::Kind::ALL.iter().position(|k| k.key() == v).unwrap_or(0),
                "TapeRecent" => self.tape_recent.push_back(v),
                "DiskRecent" => self.disk_recent.push_back(v),
                _ if self.input.parse(k, v) => {}
                _ if self.mixer.parse(k, v) => {}
                _ if self.video.parse(k, v) => {}
                _ => {
                    // Key.<행>.<비트>=<코드 16진>,... (Key15·KeyX1·KeyX1t = 다른 기종)
                    let mut p = k.split('.');
                    let head = p.next().unwrap_or("");
                    let Some(kind) = KEY_PREFIX.iter().position(|&x| x == head) else { continue };
                    let (Some(Ok(row)), Some(Ok(bit))) = (p.next().map(str::parse::<u8>), p.next().map(str::parse::<u8>)) else { continue };
                    if !keys_of(kind).iter().any(|e| e.1 == row && e.2 == bit) {
                        continue;
                    }
                    let mut codes = [0u8; 4];
                    let mut n = 0;
                    for c in v.split(',').filter_map(|c| u8::from_str_radix(c.trim(), 16).ok()).take(4) {
                        codes[n] = c;
                        n += 1;
                    }
                    let now = core::mem::replace(&mut map.kind, kind);
                    map.assign(row, bit, &codes[..n]);
                    map.kind = now;
                }
            }
        }
    }

    /// `out` 에 INI 글. 쓴 바이트 수
    pub fn write(&self, map: &mut Keymap, out: &mut [u8]) -> usize {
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
        let _ = write!(w, "HardDisk={}\r\nCartPath={}\r\n", self.hd.as_str(), self.cart.as_str());
        let _ = self.board.write(&mut w);
        let _ = write!(w, "Speed={}\r\nTapeFast={}\r\nDiskAccel={}\r\n", self.speed, u8::from(self.tape_fast), u8::from(self.disk_fast));
        let _ = write!(w, "Machine={}\r\n", crate::machine::Kind::from_index(self.machine).key());
        let _ = self.input.write(&mut w);
        let _ = self.mixer.write(&mut w);
        let _ = self.video.write(&mut w);
        for (key, r) in [("TapeRecent", &self.tape_recent), ("DiskRecent", &self.disk_recent)] {
            for t in &r.list[..r.n] {
                let _ = write!(w, "{key}={}\r\n", t.as_str());
            }
        }
        let now = map.kind;
        for (kind, prefix) in KEY_PREFIX.iter().enumerate() {
            map.kind = kind;
            for &(_, row, bit) in keys_of(kind) {
                if map.changed(row, bit) {
                    let _ = write!(w, "{prefix}.{row}.{bit}=");
                    for (i, c) in map.codes(row, bit).enumerate() {
                        let _ = write!(w, "{}{c:02X}", if i > 0 { "," } else { "" });
                    }
                    let _ = w.write_str("\r\n");
                }
            }
        }
        map.kind = now;
        w.1
    }
}
