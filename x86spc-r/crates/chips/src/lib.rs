//! SPC·X1 기계가 쓰는 칩. 기계를 모른다(버스·메모리는 호출자가 준다).
#![cfg_attr(not(test), no_std)]

pub mod mc6847;
pub mod psg;
pub mod state;
pub mod tms9918;
pub mod z80;
