//! 키보드 매트릭스: 행 0~9 x 비트 0~7, 눌림 = 1. C 판 `spc1500key.c` 를 그대로 옮김.
//! 글자·기호·F1~F5·Shift·한글은 ROM 으로 확정, Ctrl·Break·Graph·커서·Esc·Tab·Caps 는 MAME 순서를 따른 추정.

/// (행, 비트)
pub const SHIFT: (usize, u32) = (0, 1);
pub const HANGUL: (usize, u32) = (9, 0);

/// 칸: 이름(없는 자리는 ""), Shift 없이 나오는 글자, Shift 와 함께 나오는 글자 (0 = 없음)
type Cell = (&'static str, u8, u8);
const NONE: Cell = ("", 0, 0);
const fn n(name: &'static str) -> Cell {
    (name, 0, 0)
}

#[rustfmt::skip]
const MATRIX: [[Cell; 8]; 10] = [
    [NONE, n("Shift"), n("Ctrl"), NONE, n("Break"), ("\\", b'\\', b'|'), n("Graph"), NONE],
    [("=", b'=', b'+'), n("Right"), ("Space", b' ', b' '), ("Return", b'\r', b'\r'), ("C", b'c', b'C'), ("A", b'a', b'A'), ("Q", b'q', b'Q'), ("1", b'1', b'!')],
    [n("Caps"), n("Left"), ("Z", b'z', b'Z'), ("]", b']', b'}'), ("V", b'v', b'V'), ("S", b's', b'S'), ("W", b'w', b'W'), ("2", b'2', b'@')],
    [("BS", 8, 8), n("Up"), n("Esc"), ("`", b'`', b'~'), ("B", b'b', b'B'), ("D", b'd', b'D'), ("E", b'e', b'E'), ("3", b'3', b'#')],
    [n("Del"), n("Down"), n("Tab"), n("Home"), ("N", b'n', b'N'), ("F", b'f', b'F'), ("R", b'r', b'R'), ("4", b'4', b'$')],
    [NONE, n("F1"), NONE, NONE, ("M", b'm', b'M'), ("G", b'g', b'G'), ("T", b't', b'T'), ("5", b'5', b'%')],
    [NONE, n("F2"), ("[", b'[', b'{'), ("X", b'x', b'X'), (",", b',', b'<'), ("H", b'h', b'H'), ("Y", b'y', b'Y'), ("6", b'6', b'^')],
    [NONE, n("F3"), NONE, ("P", b'p', b'P'), (".", b'.', b'>'), ("J", b'j', b'J'), ("U", b'u', b'U'), ("7", b'7', b'&')],
    [NONE, n("F4"), NONE, ("'", b'\'', b'"'), ("/", b'/', b'?'), ("K", b'k', b'K'), ("I", b'i', b'I'), ("8", b'8', b'*')],
    [n("Hangul"), n("F5"), ("-", b'-', b'_'), ("0", b'0', b')'), (";", b';', b':'), ("L", b'l', b'L'), ("O", b'o', b'O'), ("9", b'9', b'(')],
];

/// ASCII 글자 하나를 누르는 (행, 비트, Shift 필요). `\n`·`\r` = Return, 8 = BS
pub fn ascii_key(ch: u8) -> Option<(usize, u32, bool)> {
    let ch = if ch == b'\n' { b'\r' } else { ch };
    if ch == 0 {
        return None;
    }
    let find = |shift: bool| {
        MATRIX.iter().enumerate().find_map(|(r, row)| {
            row.iter()
                .position(|c| if shift { c.2 == ch && c.2 != c.1 } else { c.1 == ch })
                .map(|b| (r, b as u32, shift))
        })
    };
    find(false).or_else(|| find(true))
}

/// (행, 비트) 키의 이름. 키가 없는 자리는 `None`
pub fn key_name(row: usize, bit: u32) -> Option<&'static str> {
    MATRIX.get(row)?.get(bit as usize).map(|c| c.0).filter(|s| !s.is_empty())
}
