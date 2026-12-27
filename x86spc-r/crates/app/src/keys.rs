//! PC 키(위치 기준) → SPC-1000 키 행렬. 표는 C 판 `kernel/keymap.c` `spc_layout` 그대로 (PS/2 세트 1, E0 키는 |80h).

const DEFAULT: &[(u8, u8, u8)] = &[
    (0x02, 1, 7), (0x03, 2, 7), (0x04, 3, 7), (0x05, 4, 7), (0x06, 5, 7), (0x07, 6, 7), (0x08, 7, 7), (0x09, 8, 7), (0x0A, 9, 7), (0x0B, 9, 3),
    (0x0C, 9, 2), (0x0D, 1, 0),
    (0x10, 1, 6), (0x11, 2, 6), (0x12, 3, 6), (0x13, 4, 6), (0x14, 5, 6), (0x15, 6, 6), (0x16, 7, 6), (0x17, 8, 6), (0x18, 9, 6), (0x19, 7, 3),
    (0x1A, 6, 2), (0x1B, 3, 3),
    (0x1E, 1, 5), (0x1F, 2, 5), (0x20, 3, 5), (0x21, 4, 5), (0x22, 5, 5), (0x23, 6, 5), (0x24, 7, 5), (0x25, 8, 5), (0x26, 9, 5),
    (0x27, 9, 4), (0x28, 8, 3), (0x2B, 5, 3),
    (0x2C, 2, 2), (0x2D, 6, 3), (0x2E, 1, 4), (0x2F, 2, 4), (0x30, 3, 4), (0x31, 4, 4), (0x32, 5, 4),
    (0x33, 6, 4), (0x34, 7, 4), (0x35, 8, 4),
    (0x39, 1, 2), (0x1C, 1, 3), (0x9C, 1, 3), (0x0E, 3, 0), (0x01, 3, 2),
    (0xCB, 5, 2), (0xCD, 4, 2), (0xC8, 7, 2), (0xD0, 8, 2),
    (0x3B, 5, 1), (0x3C, 6, 1), (0x3D, 7, 1), (0x3E, 8, 1), (0x3F, 9, 1),
    (0x29, 4, 3), (0x1D, 0, 2), (0x9D, 0, 2), (0x38, 0, 6), (0x46, 0, 4), (0xCF, 9, 0),
    (0x2A, 0, 1), (0x36, 0, 1),
];

/// SPC-1500·X1 배열 (C 판 `keymap.c` `spc15_layout`). 행 10·11 = X1 숫자패드
const OTHER: &[(u8, u8, u8)] = &[
    (0x02,1,7),(0x03,2,7),(0x04,3,7),(0x05,4,7),(0x06,5,7),(0x07,6,7),(0x08,7,7),(0x09,8,7),(0x0A,9,7),(0x0B,9,3),
    (0x0C,9,2),(0x0D,1,0),
    (0x10,1,6),(0x11,2,6),(0x12,3,6),(0x13,4,6),(0x14,5,6),(0x15,6,6),(0x16,7,6),(0x17,8,6),(0x18,9,6),(0x19,7,3),
    (0x1A,6,2),(0x1B,2,3),
    (0x1E,1,5),(0x1F,2,5),(0x20,3,5),(0x21,4,5),(0x22,5,5),(0x23,6,5),(0x24,7,5),(0x25,8,5),(0x26,9,5),
    (0x27,9,4),(0x28,8,3),(0x2B,0,5),(0x29,3,3),
    (0x2C,2,2),(0x2D,6,3),(0x2E,1,4),(0x2F,2,4),(0x30,3,4),(0x31,4,4),(0x32,5,4),
    (0x33,6,4),(0x34,7,4),(0x35,8,4),
    (0x39,1,2),(0x1C,1,3),(0x9C,1,3),(0x0E,3,0),(0x01,3,2),(0x0F,4,2),
    (0xCB,2,1),(0xCD,1,1),(0xC8,3,1),(0xD0,4,1),(0xC7,4,3),(0xD3,4,0),
    (0x3B,5,1),(0x3C,6,1),(0x3D,7,1),(0x3E,8,1),(0x3F,9,1),
    (0x3A,2,0),(0x1D,0,2),(0x9D,0,2),(0x38,0,6),(0x46,0,4),(0xB8,9,0),(0x2A,0,1),(0x36,0,1),
    (0x47,10,7),(0x4B,10,6),(0x4F,10,5),(0x48,10,4),(0x50,10,3),(0x49,10,2),(0x4D,10,1),(0x51,10,0),
    (0x52,11,0),(0x53,11,1),(0x4A,11,2),(0x4E,11,3),(0x37,11,4),(0xB5,11,5),(0x4C,11,7),
];

const F11: u8 = 0x57;
const F12: u8 = 0x58;

/// HID 키 번호(부트 보고) → 세트 1 코드 (0 = 없음)
fn hid_to_set1(u: u8) -> u8 {
    const LETTERS: [u8; 26] = [0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C];
    match u {
        0x04..=0x1D => LETTERS[usize::from(u - 0x04)],
        0x1E..=0x27 => u - 0x1E + 0x02,
        0x28 => 0x1C,
        0x29 => 0x01,
        0x2A => 0x0E,
        0x2C => 0x39,
        0x2D => 0x0C,
        0x2E => 0x0D,
        0x2F => 0x1A,
        0x30 => 0x1B,
        0x31 => 0x2B,
        0x33 => 0x27,
        0x34 => 0x28,
        0x35 => 0x29,
        0x36..=0x38 => u - 0x36 + 0x33,
        0x3A..=0x43 => u - 0x3A + 0x3B,
        0x44 => F11,
        0x45 => F12,
        0x46 => 0xB7, // PrtSc (화면 저장)
        0x47 => 0x46,
        0x4D => 0xCF,
        0x4F => 0xCD,
        0x50 => 0xCB,
        0x51 => 0xD0,
        0x52 => 0xC8,
        0x58 => 0x9C,
        // SPC-1500·X1 에서 쓰는 키: Tab, CapsLock, Home, Delete, 숫자패드
        0x2B => 0x0F,
        0x39 => 0x3A,
        0x4A => 0xC7,
        0x4C => 0xD3,
        0x54 => 0xB5,
        0x55 => 0x37,
        0x56 => 0x4A,
        0x57 => 0x4E,
        0x59 => 0x4F,
        0x5A => 0x50,
        0x5B => 0x51,
        0x5C => 0x4B,
        0x5D => 0x4C,
        0x5E => 0x4D,
        0x5F => 0x47,
        0x60 => 0x48,
        0x61 => 0x49,
        0x62 => 0x52,
        0x63 => 0x53,
        _ => 0,
    }
}

/// SPC-1000 키 (이름, 행, 비트) — 키 편집 목록 차례
pub const SPC_KEYS: &[(&str, u8, u8)] = &[
    ("A", 1, 5), ("B", 3, 4), ("C", 1, 4), ("D", 3, 5), ("E", 3, 6), ("F", 4, 5), ("G", 5, 5), ("H", 6, 5), ("I", 8, 6), ("J", 7, 5),
    ("K", 8, 5), ("L", 9, 5), ("M", 5, 4), ("N", 4, 4), ("O", 9, 6), ("P", 7, 3), ("Q", 1, 6), ("R", 4, 6), ("S", 2, 5), ("T", 5, 6),
    ("U", 7, 6), ("V", 2, 4), ("W", 2, 6), ("X", 6, 3), ("Y", 6, 6), ("Z", 2, 2),
    ("1", 1, 7), ("2", 2, 7), ("3", 3, 7), ("4", 4, 7), ("5", 5, 7), ("6", 6, 7), ("7", 7, 7), ("8", 8, 7), ("9", 9, 7), ("0", 9, 3),
    ("-", 9, 2), ("^", 1, 0), ("@", 6, 2), ("[", 3, 3), ("]", 5, 3), (";", 9, 4), (":", 8, 3), (",", 6, 4), (".", 7, 4), ("/", 8, 4),
    ("SPACE", 1, 2), ("RETURN", 1, 3), ("BS", 3, 0), ("ESC", 3, 2), ("SHIFT", 0, 1), ("CTRL", 0, 2), ("GRAPH", 0, 6), ("BREAK", 0, 4),
    ("IPL", 9, 0), ("LEFT", 5, 2), ("RIGHT", 4, 2), ("UP", 7, 2), ("DOWN", 8, 2), ("F1", 5, 1), ("F2", 6, 1), ("F3", 7, 1), ("F4", 8, 1), ("F5", 9, 1),
];

/// PC 키(세트 1) → SPC 행·비트. 키 편집기가 바꾼다
pub struct Keymap {
    map: [(u8, u8, u8); 128],
    n: usize,
    /// SPC-1000 이 아닌 기종 (고정 배열, 키 편집 안 함)
    pub other: bool,
}

impl Keymap {
    pub const fn new() -> Self {
        let mut map = [(0u8, 0u8, 0u8); 128];
        let mut i = 0;
        while i < DEFAULT.len() {
            map[i] = DEFAULT[i];
            i += 1;
        }
        Self { map, n: DEFAULT.len(), other: false }
    }

    pub fn set(&self, m: &mut Matrix, code: u8, down: bool) {
        let table: &[(u8, u8, u8)] = if self.other { OTHER } else { &self.map[..self.n] };
        for &(sc, row, bit) in table {
            if sc == code {
                if down {
                    m.0[usize::from(row)] &= !(1 << bit);
                } else {
                    m.0[usize::from(row)] |= 1 << bit;
                }
            }
        }
    }

    /// 이 SPC 키에 걸린 PC 키들
    pub fn codes(&self, row: u8, bit: u8) -> impl Iterator<Item = u8> + '_ {
        self.map[..self.n].iter().filter(move |e| e.1 == row && e.2 == bit).map(|e| e.0)
    }

    fn retain(&mut self, keep: impl Fn(&(u8, u8, u8)) -> bool) {
        let mut j = 0;
        for i in 0..self.n {
            if keep(&self.map[i]) {
                self.map[j] = self.map[i];
                j += 1;
            }
        }
        self.n = j;
    }

    fn push(&mut self, e: (u8, u8, u8)) {
        if self.n < self.map.len() {
            self.map[self.n] = e;
            self.n += 1;
        }
    }

    /// SPC 키 하나를 PC 키 `codes` 로만 (그 PC 키들은 다른 SPC 키에서 뺌)
    pub fn assign(&mut self, row: u8, bit: u8, codes: &[u8]) {
        self.retain(|e| !(e.1 == row && e.2 == bit) && !codes.contains(&e.0));
        for &c in codes {
            self.push((c, row, bit));
        }
    }

    /// 그 SPC 키를 처음 배열로
    pub fn restore(&mut self, row: u8, bit: u8) {
        let mut codes = [0u8; 4];
        let mut n = 0;
        for e in DEFAULT.iter().filter(|e| e.1 == row && e.2 == bit).take(4) {
            codes[n] = e.0;
            n += 1;
        }
        self.assign(row, bit, &codes[..n]);
    }

    /// 처음 배열과 다른가
    pub fn changed(&self, row: u8, bit: u8) -> bool {
        let def = || DEFAULT.iter().filter(move |e| e.1 == row && e.2 == bit).map(|e| e.0);
        self.codes(row, bit).count() != def().count() || def().any(|c| !self.codes(row, bit).any(|d| d == c))
    }
}

/// PC 키 이름 (세트 1)
pub fn pc_name(code: u8) -> &'static str {
    const NAMES: [&str; 0x46] = [
        "?", "Esc", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=", "Backspace", "Tab",
        "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "[", "]", "Enter", "왼 Ctrl", "A", "S",
        "D", "F", "G", "H", "J", "K", "L", ";", "'", "`", "왼 Shift", "\\", "Z", "X", "C", "V",
        "B", "N", "M", ",", ".", "/", "오른 Shift", "KP *", "왼 Alt", "Space", "CapsLock", "F1", "F2", "F3", "F4", "F5",
        "F6", "F7", "F8", "F9", "F10", "NumLock",
    ];
    match code {
        0..=0x45 => NAMES[usize::from(code)],
        0x46 => "ScrollLock",
        0x9C => "KP Enter",
        0x9D => "오른 Ctrl",
        0xB8 => "오른 Alt",
        0xC8 => "↑",
        0xCB => "←",
        0xCD => "→",
        0xCF => "End",
        0xD0 => "↓",
        _ => "?",
    }
}

/// 키 행렬 (눌림 = 0)
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Matrix(pub [u8; 13]);

impl Matrix {
    pub const NONE: Self = Self([0xFF; 13]);
}

/// 세트 1 코드 → HID 키 번호 (0 = 없음) — PS/2 키보드에서 메뉴 키를 알아보려고
pub fn set1_to_hid(code: u8) -> u8 {
    (4..=0x63u8).find(|&u| hid_to_set1(u) == code).unwrap_or(0)
}

/// HID 키 번호 → 세트 1 코드 (0 = 없음)
pub fn set1_of_hid(u: u8) -> u8 {
    hid_to_set1(u)
}

/// HID 부트 보고 하나를 행렬로
pub fn hid_report(map: &Keymap, r: &[u8; 8]) -> Matrix {
    let mut m = Matrix::NONE;
    for (bit, code) in [0x1D, 0x2A, 0x38, 0, 0x9D, 0x36, 0xB8, 0].into_iter().enumerate() {
        if r[0] & (1 << bit) != 0 && code != 0 {
            map.set(&mut m, code, true);
        }
    }
    for &u in &r[2..] {
        let c = hid_to_set1(u);
        if c != 0 {
            map.set(&mut m, c, true);
        }
    }
    m
}
