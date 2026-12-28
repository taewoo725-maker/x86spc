//! [DIAG] 개발자용 오류 기록 — feature `diag` 일 때만 컴파일된다(제품판에는 없음). 지우는 법: docs/18_진단기록.md
//!
//! - 줄마다 켠 뒤 지난 시간을 붙인다
//! - 오류 줄이 생기면 바로, 그 밖에는 60초마다 `X86SPC.LOG` 를 다시 쓴다
//! - USB 쪽 기록 줄도 같이 담는다
//! - 부팅 중에 멈추면 마지막 단계를, 패닉이면 그 글을 UEFI 변수에 남겨 다음 부팅 기록에 옮긴다

use core::fmt::{self, Write};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use hal::BspToken;

use crate::bootlog::{self, serial};
use crate::usbfs::Fs;

const NV_STAGE: &str = "X86SPCSTAGE";
const NV_PANIC: &str = "X86SPCPANIC";
/// 이 글이 새 줄에 있으면 바로 저장
const ERRORS: [&str; 8] = ["FAILED", "PANIC", "usb err", "cannot", "not readable", "nothing usable", "not recognised", "refused"];
const EVERY_S: u64 = 60;

static T0: AtomicU64 = AtomicU64::new(0);
static HZ: AtomicU64 = AtomicU64::new(0);
static BSP: AtomicU32 = AtomicU32::new(u32::MAX);
static RUNNING: AtomicBool = AtomicBool::new(false);
static OLD_PANIC: AtomicBool = AtomicBool::new(false);
static SEEN: AtomicUsize = AtomicUsize::new(0);
static SAVED: AtomicUsize = AtomicUsize::new(0);
static SAVED_AT: AtomicU64 = AtomicU64::new(0);

fn apic_id() -> u32 {
    #[allow(unused_unsafe)]
    // SAFETY: CPUID 잎 1 은 x86-64 에 늘 있음
    let r = unsafe { core::arch::x86_64::__cpuid(1) };
    r.ebx >> 24
}

/// 줄 앞에 붙는 시각 `[   12.345] `
pub struct Stamp;
impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hz = HZ.load(Ordering::Relaxed);
        if hz < 1000 {
            return f.write_str("[        ] ");
        }
        let ms = (hal::time::tsc() - T0.load(Ordering::Relaxed)) / (hz / 1000);
        write!(f, "[{:4}.{:03}] ", ms / 1000, ms % 1000)
    }
}

/// 짧은 글을 자리에 담음 (넘치면 자름)
struct Short {
    b: [u8; 240],
    n: usize,
}
impl Write for Short {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let k = s.len().min(self.b.len() - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
        Ok(())
    }
}
impl Short {
    fn of(a: fmt::Arguments<'_>) -> Self {
        let mut s = Self { b: [0; 240], n: 0 };
        let _ = s.write_fmt(a);
        s
    }
}

fn show(b: &[u8]) -> &str {
    core::str::from_utf8(b).unwrap_or_else(|e| core::str::from_utf8(&b[..e.valid_up_to()]).unwrap_or(""))
}

pub fn start(t: &BspToken, tsc_hz: u64) {
    HZ.store(tsc_hz, Ordering::Relaxed);
    T0.store(hal::time::tsc(), Ordering::Relaxed);
    BSP.store(apic_id(), Ordering::Relaxed);
    serial(format_args!("developer build (diag) {}", env!("CARGO_PKG_VERSION")));
    let mut b = [0u8; 240];
    if let Some(n) = hal::uefi::diag::nv_get(t, NV_PANIC, &mut b) {
        OLD_PANIC.store(true, Ordering::Relaxed);
        serial(format_args!("previous boot PANIC: {}", show(&b[..n])));
    }
    if let Some(n) = hal::uefi::diag::nv_get(t, NV_STAGE, &mut b)
        && &b[..n] != b"ok"
    {
        serial(format_args!("previous boot FAILED to finish; last step: {}", show(&b[..n])));
    }
}

/// 부팅 단계: 여기서 멈추면 다음 부팅에 알 수 있게
pub fn stage(t: &BspToken, a: fmt::Arguments<'_>) {
    // start() 앞의 줄은 지난 부팅 값을 덮지 않게 건너뜀
    if HZ.load(Ordering::Relaxed) != 0 && !RUNNING.load(Ordering::Relaxed) {
        let s = Short::of(a);
        hal::uefi::diag::nv_set(t, NV_STAGE, &s.b[..s.n]);
    }
}

/// 기계가 돌기 시작함
pub fn running(t: &BspToken) {
    RUNNING.store(true, Ordering::Relaxed);
    hal::uefi::diag::nv_set(t, NV_STAGE, b"ok");
}

/// 프레임마다
pub fn tick(t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>) {
    for _ in 0..32 {
        if !io_boot::usb_log_pop(&mut |s| serial(format_args!("{s}"))) {
            break;
        }
    }
    let text = bootlog::text();
    let seen = SEEN.swap(text.len(), Ordering::Relaxed).min(text.len());
    let new = show(&text[seen..]);
    let error = ERRORS.iter().any(|e| new.contains(e));
    let hz = HZ.load(Ordering::Relaxed);
    let due = text.len() > SAVED.load(Ordering::Relaxed) && hal::time::tsc() - SAVED_AT.load(Ordering::Relaxed) > EVERY_S * hz;
    if !(error || due) {
        return;
    }
    let ok = fs.save(t, st.as_deref_mut(), "X86SPC.LOG", text);
    SAVED_AT.store(hal::time::tsc(), Ordering::Relaxed);
    if ok {
        SAVED.store(text.len(), Ordering::Relaxed);
        // 앞 부팅의 패닉 글이 파일에 남았으니 지움
        if OLD_PANIC.swap(false, Ordering::Relaxed) {
            hal::uefi::diag::nv_set(t, NV_PANIC, &[]);
        }
    }
}

/// 패닉: 주 코어면 화면에 보이고 UEFI 변수에 남긴다 (일꾼 코어에서는 펌웨어를 부르지 않음)
pub fn panic(i: &core::panic::PanicInfo<'_>) {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::SeqCst) || apic_id() != BSP.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: 패닉 뒤에는 돌아가지 않으므로 앞의 열쇠는 다시 쓰이지 않는다
    let t = unsafe { BspToken::new() };
    let s = Short::of(format_args!("{i}"));
    hal::uefi::diag::nv_set(&t, NV_PANIC, &s.b[..s.n]);
    crate::titleboot::stop(&t);
    let mut con = hal::uefi::Console::new(&t);
    let _ = write!(con, "\nX86SPC ERROR (developer build)\n{i}\nTurn the PC off and on; this is kept in X86SPC.LOG.\n");
}
