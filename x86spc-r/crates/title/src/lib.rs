//! 부팅 타이틀: 불 꺼진 방에서 옛 모니터가 켜지고, 준비가 끝나면 모니터 속으로 들어가며 SPC-1000 으로 넘어간다.
//!
//! X86MSX(NEWmsx `shell::title`·`pngdec`·`msx-codec::gunzip`, 2026-12-27)에서 옮긴 것. 그림 계산만 하고
//! 화면 장치·시계·메모리는 앱(`titleboot`)이 맡는다. 방 그림은 `tools/title_room` 으로 굽는다.
#![cfg_attr(not(test), no_std)]

pub mod gunzip;
pub mod pngdec;
pub mod text;
mod title;

pub use title::*;
