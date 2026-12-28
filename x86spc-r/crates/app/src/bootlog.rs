//! 부팅 기록: 한 줄씩 직렬 포트(COM1)와 화면(펌웨어 콘솔)에 낸다.

//!
//! 실기에는 직렬이 없으므로 같은 줄을 메모리에도 모아 두고, 앱이 `\X86SPC.LOG` 로 저장한다.

use core::cell::UnsafeCell;
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicUsize, Ordering};

use hal::BspToken;
use hal::uefi::Console;

#[cfg(not(feature = "diag"))] // [DIAG] 두 줄과 아래 한 줄을 지우면 64 KiB 만 남음
const KEEP: usize = 64 * 1024;
#[cfg(feature = "diag")] // [DIAG]
const KEEP: usize = 256 * 1024; // [DIAG]
struct Kept(UnsafeCell<[u8; KEEP]>, AtomicUsize);
// SAFETY: 쓰는 쪽은 `fetch_add` 로 잡은 자기 자리만 씀. 읽기([`text`])는 메인 코어가 줄 사이에서 함
unsafe impl Sync for Kept {}
static KEPT: Kept = Kept(UnsafeCell::new([0; KEEP]), AtomicUsize::new(0));

fn keep(s: &str) {
    let at = KEPT.1.fetch_add(s.len(), Ordering::Relaxed);
    if at.saturating_add(s.len()) <= KEEP {
        // SAFETY: 위에서 잡은 자리, 범위 안
        unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), KEPT.0.get().cast::<u8>().add(at), s.len()) };
    }
}

/// 지금까지 모은 기록 (가득 차면 앞부분만)
pub fn text() -> &'static [u8] {
    let n = KEPT.1.load(Ordering::Relaxed).min(KEEP);
    // SAFETY: 앞 n 바이트. 저장하는 동안 덧붙는 줄은 n 뒤에 쓰임
    unsafe { core::slice::from_raw_parts(KEPT.0.get().cast::<u8>(), n) }
}

/// COM1 로 바로 씀 (펌웨어 콘솔이 직렬로 나가지 않는 PC·QEMU 확인용)
struct Serial;
impl Write for Serial {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        keep(s);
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
    #[cfg(feature = "diag")] // [DIAG]
    let _ = Serial.write_fmt(format_args!("{}", crate::diag::Stamp)); // [DIAG]
    let _ = Serial.write_fmt(a);
    let _ = Serial.write_str("\r\n");
}

/// 메인 코어에서 화면에도 한 줄
pub fn say(t: &BspToken, a: fmt::Arguments<'_>) {
    serial(a);
    #[cfg(feature = "diag")] // [DIAG]
    crate::diag::stage(t, a); // [DIAG]
    crate::titleboot::stage(); // 부팅 타이틀: 준비가 한 단계 나아갔다 (방이 조금 밝아진다)
    if crate::titleboot::quiet() {
        return; // 타이틀이 화면을 맡고 있다 — 글은 기록에만
    }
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
    crate::titleboot::stage();
}
