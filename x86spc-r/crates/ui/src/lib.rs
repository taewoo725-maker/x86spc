// made in Kim.T.W. 수정일 : 2026-12-26
//! X86SPC 의 메뉴·파일 고르기·정보 창 — X86MSX(NEWmsx `cb9bdfa7`, `shell` 의 `menubar.rs`·`menurail.rs`·`browse_ui.rs`·`uifont.rs`)의
//! 모양과 키 조작을 옮긴 것. 왼쪽 세로 레일 + 옆에 열리는 메뉴 칸.
//!
//! 화면은 부르는 쪽의 `0x00RRGGBB` 버퍼([`Canvas`]), 글꼴은 부르는 쪽이 읽어 온 `UIF1` 바이트([`Fonts`]). 힙을 쓰지 않는다.
#![cfg_attr(not(test), no_std)]

mod about;
mod board;
mod canvas;
mod disk;
mod font;
pub mod joyin;
mod input;
mod menu;
mod mixwin;
pub mod spkfx;
mod uimix;
mod video;
mod mswin;
mod picker;
mod sys;
mod tape;
mod window;

pub use about::{ABOUT_TEXT, About, HELP_TEXT};
pub use board::{Board, BoardOp, BoardState, weekday};
pub use canvas::{Canvas, Rect};
pub use disk::{DiskWin, Drive, Event as DiskEvent, RECENT as DISK_RECENT};
pub use input::{Env as InputEnv, InEvent, InputState, InputWin, Probe};
pub use mixwin::{Ch, MixEvent, Mixer, MixerWin, meter_db};
pub use mswin::Txt;
pub use tape::{Event as TapeEvent, RECENT as TAPE_RECENT, State as TapeState, TapeWin, draw_running};
pub use font::{Face, FontError, Fonts, FONT_PATHS};
pub use menu::{Action, MenuBar, MenuEvent, MenuState};
pub use video::{ASPECT_43, ASPECT_CROP, ASPECT_FULL, ASPECT_INT, VideoPrefs, draw_toast, png, wav_header};
pub use picker::{Entry, PickEvent, Picker, PickerView, sort_entries};
pub use sys::{IoRow, Perf, Series, draw_sys, ROWS as SYS_ROWS, WORKERS as SYS_WORKERS};

/// 설정 파일의 줄. UTF-8 이 아닌 줄만 버림(메모장이 다른 글자표로 저장해도 나머지는 남게), 첫머리 BOM 은 뺌
pub fn ini_lines(data: &[u8]) -> impl Iterator<Item = &str> {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    data.split(|&b| b == b'\n').filter_map(|l| core::str::from_utf8(l).ok())
}

/// 창이 받는 키 (부르는 쪽이 HID 를 바꿔 넘긴다 — [`Key::from_hid`])
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Esc,
    Backspace,
    PageUp,
    PageDown,
    Home,
    End,
    /// F1~F5 (카세트·디스크 창)
    F(u8),
    /// 글자·숫자 (ASCII)
    Char(u8),
}

impl Key {
    /// USB HID 사용 번호(키보드 보고의 키 칸) → 키
    pub fn from_hid(usage: u8) -> Option<Key> {
        Some(match usage {
            0x04..=0x1D => Key::Char(b'a' + (usage - 0x04)),
            0x1E..=0x26 => Key::Char(b'1' + (usage - 0x1E)),
            0x27 => Key::Char(b'0'),
            0x28 | 0x58 => Key::Enter,
            0x2B => Key::Char(b'\t'),
            0x2C => Key::Char(b' '),
            0x2F => Key::Char(b'['),
            0x30 => Key::Char(b']'),
            0x31 => Key::Char(b'\\'),
            0x3A..=0x3E => Key::F(usage - 0x39),
            0x29 => Key::Esc,
            0x2A => Key::Backspace,
            0x4A => Key::Home,
            0x4B => Key::PageUp,
            0x4D => Key::End,
            0x4E => Key::PageDown,
            0x4F => Key::Right,
            0x50 => Key::Left,
            0x51 => Key::Down,
            0x52 => Key::Up,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ini_keeps_readable_lines() {
        // 둘째 줄은 CP949 (UTF-8 아님)
        let d = b"\xEF\xBB\xBFVolume=50\r\nTapeDir=\xC5\xD7\r\nSpeed=200\r\n";
        let v: [&str; 2] = {
            let mut it = super::ini_lines(d).map(str::trim).filter(|l| !l.is_empty());
            [it.next().unwrap(), it.next().unwrap()]
        };
        assert_eq!(v, ["Volume=50", "Speed=200"]);
    }
}
