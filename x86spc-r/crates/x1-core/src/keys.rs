//! 가상 키 매트릭스 → X1 키 코드 (C 판 `x1bridge.c` 의 `keys_to_x1`). 행 0~9 는 C 판의 SPC-1500 매트릭스와 같고,
//! X1 은 숫자패드 행 10·11 과 F6~F10 행 12 를 더한다. 비트가 **0 이면 눌림**.

/// 매트릭스 행 수
pub const ROWS: usize = 13;

/// (행, 비트, 그냥, SHIFT)
#[rustfmt::skip]
const CHARS: &[(u8, u8, u8, u8)] = &[
    (1,7,b'1',b'!'), (2,7,b'2',b'@'), (3,7,b'3',b'#'), (4,7,b'4',b'$'), (5,7,b'5',b'%'), (6,7,b'6',b'^'), (7,7,b'7',b'&'), (8,7,b'8',b'*'), (9,7,b'9',b'('), (9,3,b'0',b')'),
    (9,2,b'-',b'_'), (1,0,b'=',b'+'),
    (1,6,b'q',b'Q'), (2,6,b'w',b'W'), (3,6,b'e',b'E'), (4,6,b'r',b'R'), (5,6,b't',b'T'), (6,6,b'y',b'Y'), (7,6,b'u',b'U'), (8,6,b'i',b'I'), (9,6,b'o',b'O'), (7,3,b'p',b'P'),
    (1,5,b'a',b'A'), (2,5,b's',b'S'), (3,5,b'd',b'D'), (4,5,b'f',b'F'), (5,5,b'g',b'G'), (6,5,b'h',b'H'), (7,5,b'j',b'J'), (8,5,b'k',b'K'), (9,5,b'l',b'L'),
    (2,2,b'z',b'Z'), (6,3,b'x',b'X'), (1,4,b'c',b'C'), (2,4,b'v',b'V'), (3,4,b'b',b'B'), (4,4,b'n',b'N'), (5,4,b'm',b'M'),
    (6,2,b'[',b'{'), (2,3,b']',b'}'), (9,4,b';',b':'), (8,3,b'\'',b'"'), (0,5,b'\\',b'|'), (3,3,b'`',b'~'), (6,4,b',',b'<'), (7,4,b'.',b'>'), (8,4,b'/',b'?'),
    (1,2,b' ',b' '), (1,3,0x0D,0x0D), (3,0,0x08,0x08), (3,2,0x1B,0x1B), (4,2,0x09,0x09), (4,3,0x0B,0x0B), (4,0,0x7F,0x7F),
    (1,1,0x1C,0x1C), (2,1,0x1D,0x1D), (3,1,0x1E,0x1E), (4,1,0x1F,0x1F),
];

/// 숫자패드 (행, 비트, 코드) — 코드 bit8 = TEN
#[rustfmt::skip]
const PAD: &[(u8, u8, u8)] = &[
    (10,7,b'7'), (10,6,b'4'), (10,5,b'1'), (10,4,b'8'), (10,3,b'2'), (10,2,b'9'), (10,1,b'6'), (10,0,b'3'),
    (11,0,b'0'), (11,1,b'.'), (11,2,b'-'), (11,3,b'+'), (11,4,b'*'), (11,5,b'/'), (11,7,b'5'),
];

/// 매트릭스에서 읽은 것
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scan {
    /// 지금 눌린 키의 X1 코드 (0 = 없음), bit 8 = 숫자패드·기능 키
    pub code: u16,
    /// bit0 CTRL, 1 SHIFT, 2 KANA, 3 CAPS, 4 GRAPH
    pub mods: u8,
    /// E3 게임 키
    pub gamekey: [u8; 3],
}

/// CAPS 토글 상태
#[derive(Debug, Clone, Copy, Default)]
pub struct Caps {
    pub on: bool,
    prev: bool,
}

pub fn scan(kbd: &[u8; ROWS], caps_key: &mut Caps) -> Scan {
    let p = |r: u8, b: u8| kbd[usize::from(r)] & (1 << b) == 0;
    let (shift, ctrl, graph, caps) = (p(0, 1), p(0, 2), p(0, 6), p(2, 0));
    if caps && !caps_key.prev {
        caps_key.on ^= true;
    }
    caps_key.prev = caps;
    let mods = u8::from(ctrl) | u8::from(shift) << 1 | u8::from(caps_key.on) << 3 | u8::from(graph) << 4;
    let mut code = 0u16;
    if let Some(&(_, _, lo, hi)) = CHARS.iter().find(|&&(r, b, _, _)| p(r, b)) {
        let c = if lo.is_ascii_lowercase() {
            if ctrl {
                lo & 0x1F
            } else if shift ^ caps_key.on {
                hi
            } else {
                lo
            }
        } else if shift {
            hi
        } else {
            lo
        };
        code = u16::from(c);
    }
    if code == 0
        && let Some(&(_, _, c)) = PAD.iter().find(|&&(r, b, _)| p(r, b))
    {
        code = 0x100 | u16::from(c);
    }
    // F1~F5 (SHIFT = F6~F10)
    if code == 0
        && let Some(i) = (0..5u8).find(|&i| p(5 + i, 1))
    {
        code = 0x171 + u16::from(i) + if shift { 5 } else { 0 };
    }
    // F6~F10 전용 키
    if code == 0
        && let Some(i) = (0..5u8).find(|&i| p(12, i))
    {
        code = 0x176 + u16::from(i);
    }
    // 게임 키: QWEADZXC · 숫자패드(방향키는 8 2 4 6 과 겹침) · ESC 1 - + * TAB SPACE RET
    let mut g = [0u8; 3];
    for (i, &(r, b)) in [(1, 6), (2, 6), (3, 6), (1, 5), (3, 5), (2, 2), (6, 3), (1, 4)].iter().enumerate() {
        if p(r, b) {
            g[0] |= 0x80 >> i;
        }
    }
    for i in 0..8 {
        if p(10, 7 - i) {
            g[1] |= 0x80 >> i;
        }
    }
    for (r, b, m) in [(3, 1, 0x10), (4, 1, 0x08), (2, 1, 0x40), (1, 1, 0x02)] {
        if p(r, b) {
            g[1] |= m;
        }
    }
    for (r, b, m) in [(3, 2, 0x80), (1, 7, 0x40), (11, 2, 0x20), (11, 3, 0x10), (11, 4, 0x08), (4, 2, 0x04), (1, 2, 0x02), (1, 3, 0x01)] {
        if p(r, b) {
            g[2] |= m;
        }
    }
    Scan { code, mods, gamekey: g }
}
