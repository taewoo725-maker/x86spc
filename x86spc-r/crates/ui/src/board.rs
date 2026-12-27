//! 본체 스위치·앞면 단추: SPC-1500 DIP, X1 turbo 하드 부팅 DIP·FM 보드·ROM 카드, X1 리셋·레코더 단추, 패드→키.
//! 설정 키는 C 판 `fe.c` 의 것 (`X1Fm` 만 새것).

use core::fmt::Write;

/// 메뉴에서 고른 본체 일
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardOp {
    Col80,
    Korean,
    Vres400,
    HdBoot,
    Fm,
    CartInsert,
    CartEject,
    Nmi,
    Ipl,
    /// 레코더 단추
    Play,
    Stop,
    Ff,
    Rew,
    /// 패드→키 0 끔 · 1 방향키 · 2 숫자패드
    PadKeys(u8),
}

/// 설정에 남는 스위치
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub col80: bool,
    pub korean: bool,
    pub vres400: bool,
    pub hd_boot: bool,
    pub fm: bool,
    pub pad_keys: u8,
}

impl Default for Board {
    fn default() -> Self {
        Self::new()
    }
}

impl Board {
    pub const fn new() -> Self {
        Self { col80: true, korean: true, vres400: true, hd_boot: true, fm: true, pad_keys: 0 }
    }

    /// 켜고 끄는 항목과 패드→키를 바꿈 (단추·ROM 카드는 부르는 쪽)
    pub fn toggle(&mut self, op: BoardOp) {
        let b = match op {
            BoardOp::Col80 => &mut self.col80,
            BoardOp::Korean => &mut self.korean,
            BoardOp::Vres400 => &mut self.vres400,
            BoardOp::HdBoot => &mut self.hd_boot,
            BoardOp::Fm => &mut self.fm,
            BoardOp::PadKeys(n) => return self.pad_keys = n.min(2),
            _ => return,
        };
        *b = !*b;
    }

    /// 설정 파일 줄. 이 모음의 키였으면 참
    pub fn parse(&mut self, k: &str, v: &str) -> bool {
        let on = v != "0";
        match k {
            "S15Col80" => self.col80 = on,
            "S15Korean" => self.korean = on,
            "S15Vres400" => self.vres400 = on,
            "X1HdBoot" => self.hd_boot = on,
            "X1Fm" => self.fm = on,
            "X1KeyMode" => self.pad_keys = v.parse().ok().filter(|&n| n <= 2).unwrap_or(self.pad_keys),
            _ => return false,
        }
        true
    }

    pub fn write(&self, w: &mut dyn Write) -> core::fmt::Result {
        let b = u8::from;
        write!(w, "S15Col80={}\r\nS15Korean={}\r\nS15Vres400={}\r\n", b(self.col80), b(self.korean), b(self.vres400))?;
        write!(w, "X1HdBoot={}\r\nX1Fm={}\r\nX1KeyMode={}\r\n", b(self.hd_boot), b(self.fm), self.pad_keys)
    }
}

/// 메뉴가 보여 줄 본체 상태
#[derive(Clone, Copy, Debug, Default)]
pub struct BoardState {
    pub set: Board,
    /// ROM 카드가 꽂혀 있음
    pub cart: bool,
    /// X1 레코더의 마지막 명령
    pub tape_cmd: u8,
}

impl BoardState {
    /// `kind` 0 SPC-1000 · 1 SPC-1500 · 2 X1 · 3 X1 turbo
    pub(crate) fn enabled(&self, op: BoardOp, kind: u8) -> bool {
        use BoardOp::*;
        match op {
            Col80 | Korean | Vres400 => kind == 1,
            HdBoot | Fm | CartInsert | Ipl => kind == 3,
            CartEject => kind == 3 && self.cart,
            Nmi | Play | Stop | Ff | Rew | PadKeys(_) => kind >= 2,
        }
    }

    pub(crate) fn checked(&self, op: BoardOp, kind: u8) -> bool {
        use BoardOp::*;
        self.enabled(op, kind)
            && match op {
                Col80 => self.set.col80,
                Korean => self.set.korean,
                Vres400 => self.set.vres400,
                HdBoot => self.set.hd_boot,
                Fm => self.set.fm,
                PadKeys(n) => n == self.set.pad_keys,
                Play => self.tape_cmd == 2,
                Stop => self.tape_cmd <= 1,
                Ff => matches!(self.tape_cmd, 3 | 5),
                Rew => matches!(self.tape_cmd, 4 | 6),
                _ => false,
            }
    }
}

/// 요일 (0 = 일)
pub fn weekday(year: i32, mon: i32, day: i32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if mon < 3 { year - 1 } else { year };
    (y + y / 4 - y / 100 + y / 400 + T[(mon.clamp(1, 12) - 1) as usize] + day).rem_euclid(7) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_round_trip() {
        struct S(String);
        let mut a = Board::new();
        a.toggle(BoardOp::Col80);
        a.toggle(BoardOp::HdBoot);
        a.toggle(BoardOp::PadKeys(2));
        let mut s = S(String::new());
        a.write(&mut s.0).unwrap();
        let mut b = Board::new();
        for (k, v) in s.0.lines().filter_map(|l| l.split_once('=')) {
            assert!(b.parse(k, v));
        }
        assert_eq!(a, b);
    }

    #[test]
    fn entries_follow_the_machine() {
        let s = BoardState::default();
        assert!(s.enabled(BoardOp::Col80, 1) && !s.enabled(BoardOp::Col80, 3));
        assert!(s.enabled(BoardOp::Nmi, 2) && !s.enabled(BoardOp::Ipl, 2) && s.enabled(BoardOp::Ipl, 3));
        assert!(!s.enabled(BoardOp::CartEject, 3));
    }

    #[test]
    fn weekdays() {
        assert_eq!(weekday(2026, 1, 1), 4);
        assert_eq!(weekday(2026, 12, 28), 1);
        assert_eq!(weekday(2000, 2, 29), 2);
    }
}
