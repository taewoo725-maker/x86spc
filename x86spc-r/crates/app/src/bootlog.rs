//! 부팅 기록: 한 줄씩 직렬 포트(COM1)와 화면(펌웨어 콘솔)에 낸다.

use core::fmt::{self, Write};

use hal::BspToken;
use hal::uefi::Console;

/// COM1 로 바로 씀 (펌웨어 콘솔이 직렬로 나가지 않는 PC·QEMU 확인용)
struct Serial;
impl Write for Serial {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            // SAFETY: COM1 의 송신 상태(3FDh)·자료(3F8h) 포트. 장치가 없으면 상태가 FFh 라 바로 나간다
            unsafe {
                let mut st: u8;
                let mut n = 0u32;
                loop {
                    core::arch::asm!("in al, dx", in("dx") 0x3FDu16, out("al") st, options(nomem, nostack));
                    n += 1;
                    if st & 0x20 != 0 || n > 100_000 {
                        break;
                    }
                }
                core::arch::asm!("out dx, al", in("dx") 0x3F8u16, in("al") b, options(nomem, nostack));
            }
        }
        Ok(())
    }
}

pub fn serial(a: fmt::Arguments<'_>) {
    let _ = Serial.write_fmt(a);
    let _ = Serial.write_str("\r\n");
}

/// 메인 코어에서 화면에도 한 줄
pub fn say(t: &BspToken, a: fmt::Arguments<'_>) {
    serial(a);
    let mut con = Console::new(t);
    let _ = con.write_fmt(a);
    let _ = con.write_str("\n");
}

/// 드라이버 관리자의 진단 줄 (직렬에만 — 화면이 넘치지 않게)
pub fn diag_note(a: fmt::Arguments<'_>) {
    serial(a);
}

pub fn diag_stage(s: &str) {
    serial(format_args!("stage: {s}"));
}
