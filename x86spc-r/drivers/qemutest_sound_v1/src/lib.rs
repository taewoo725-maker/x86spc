// made in Kim.T.W. 수정일 : 2026-12-19
//! QEMU 시험용 소리 블록 (시험 전용, 제품에 넣지 않는다). 맡는 코덱: QEMU `hda-duplex` 등 벤더 1AF4.
//! 보내는 verb 는 읽기 하나뿐 (루트 노드의 코덱 ID) — 코덱 상태를 바꾸지 않는다.
#![no_std]
#![allow(unsafe_code)]

use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

use drvabi::sound::{CodecInfo, PROBE_NO, PROBE_VID, PinInfo, SOUND_FNS, SoundApi, SoundHost, SoundPlan};
use drvabi::{ABI_V1, CLASS_SOUND, DRV_MAGIC, DrvFiles, HOST_MAGIC, PciId};

/// 동작 (파일마다 하나)
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Ok,
    Fail,
    Hang,
}

pub const NAME: &str = "QEMU test sound block";
/// QEMU hda-codec 의 코덱 ID 들 (output 0x12 · input 0x22 · duplex 0x32 · micro 0x42 — 실제 값은 시험 기록의 `codec 0 ...` 줄로 확인)
pub static IDS: [PciId; 4] = [
    PciId { vendor: 0x1AF4, device: 0x0012 },
    PciId { vendor: 0x1AF4, device: 0x0022 },
    PciId { vendor: 0x1AF4, device: 0x0032 },
    PciId { vendor: 0x1AF4, device: 0x0042 },
];

pub static HOST: AtomicPtr<SoundHost> = AtomicPtr::new(core::ptr::null_mut());
static MODE: AtomicU32 = AtomicU32::new(0);

/// # Safety
/// `h` 는 널이거나 읽을 수 있는 호스트 표여야 한다.
pub unsafe fn host_ok(h: *const SoundHost) -> bool {
    if h.is_null() {
        return false;
    }
    // SAFETY: 널이 아닌 호스트 표의 앞 세 칸
    let (m, v, s) = unsafe { ((*h).magic, (*h).abi_version, (*h).size) };
    m == HOST_MAGIC && v >= ABI_V1 && s as usize >= core::mem::size_of::<SoundHost>()
}

fn host<'a>() -> Option<&'a SoundHost> {
    let h = HOST.load(Ordering::Acquire);
    // SAFETY: `t_open` 가 확인해 둔 표
    if unsafe { host_ok(h) } { Some(unsafe { &*h }) } else { None }
}

struct Line {
    b: [u8; 120],
    n: usize,
}
impl core::fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for &c in s.as_bytes() {
            if self.n < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
        Ok(())
    }
}

fn say(args: core::fmt::Arguments<'_>) {
    if let Some(h) = host() {
        let mut l = Line { b: [0; 120], n: 0 };
        let _ = core::fmt::Write::write_fmt(&mut l, args);
        (h.log)(h.ctx, l.b.as_ptr(), l.n);
    }
}

extern "efiapi" fn t_open(h: *const SoundHost, _f: *const DrvFiles) -> i32 {
    // SAFETY: 호스트가 준 표
    if !unsafe { host_ok(h) } {
        return -1;
    }
    HOST.store(h as *mut SoundHost, Ordering::Release);
    0
}

extern "efiapi" fn t_probe(c: *const CodecInfo) -> u32 {
    // SAFETY: 널이 아니면 호스트가 준 코덱 정보
    match unsafe { c.as_ref() } {
        Some(c) if c.vid >> 16 == 0x1AF4 => PROBE_VID,
        _ => PROBE_NO,
    }
}

extern "efiapi" fn t_init(c: *const CodecInfo, plan: *mut SoundPlan) -> i32 {
    // SAFETY: 위와 같음
    let Some(c) = (unsafe { c.as_ref() }) else { return -1 };
    let Some(h) = host() else { return -1 };
    if !plan.is_null() {
        // SAFETY: 호스트가 준 쓸 수 있는 계획 한 칸
        unsafe { plan.write(SoundPlan::EMPTY) };
    }
    match MODE.load(Ordering::Relaxed) {
        1 => {
            say(format_args!("QEMUTESTSND: init fail on purpose vid={:08x}", c.vid));
            -5
        }
        2 => {
            say(format_args!("QEMUTESTSND: init hang on purpose vid={:08x}", c.vid));
            loop {
                core::hint::spin_loop();
            }
        }
        _ => {
            let mut r = 0u32;
            let rc = (h.verb)(h.ctx, 0, 0xF_0000, &mut r);
            say(format_args!("QEMUTESTSND: init ok vid={:08x} cad={} root_id={:08x} rc={} same={}", c.vid, c.cad, r, rc, u8::from(rc == 0 && r == c.vid)));
            if rc == 0 && r == c.vid { 0 } else { -3 }
        }
    }
}

extern "efiapi" fn t_pick_pins(_c: *const CodecInfo, _p: *const PinInfo, _n: u32, _o: *mut u8) -> u32 {
    0
}
extern "efiapi" fn t_after_paths(_c: *const CodecInfo, _u: *const PinInfo, _n: u32) -> i32 {
    0
}
extern "efiapi" fn t_close(_c: *const CodecInfo) -> i32 {
    say(format_args!("QEMUTESTSND: close"));
    0
}

#[repr(transparent)]
pub struct Table(pub SoundApi);
// SAFETY: 표 안 포인터는 이미지 안 상수를 가리키고 바뀌지 않는다
unsafe impl Sync for Table {}

pub static TABLE: Table = Table(SoundApi {
    magic: DRV_MAGIC,
    abi_version: ABI_V1,
    size: core::mem::size_of::<SoundApi>() as u32,
    class: CLASS_SOUND,
    drv_version: 1,
    _pad: 0,
    name: NAME.as_ptr(),
    name_len: NAME.len(),
    ids: IDS.as_ptr(),
    ids_len: IDS.len(),
    bar: 0,
    dma_below_4g: 0,
    bar_uc_bytes: 0,
    dma_bytes: 0,
    open: t_open,
    probe: t_probe,
    init: t_init,
    pick_pins: t_pick_pins,
    after_paths: t_after_paths,
    close: t_close,
    reserved: [0; 16],
});

const _: () = assert!(SOUND_FNS == 6);

/// 진입점 몸통: 표지·판을 보고 동작을 정해 표 주소를 돌려준다 (0 = 못 함)
pub fn entry(magic: u64, host_abi: u64, mode: Mode) -> usize {
    if magic != drvabi::ENTRY_MAGIC || host_abi < u64::from(ABI_V1) {
        return 0;
    }
    MODE.store(mode as u32, Ordering::Relaxed);
    &TABLE.0 as *const SoundApi as usize
}

/// 파일마다 진입점·패닉 처리기를 만든다 (UEFI 대상에서만)
#[macro_export]
macro_rules! sound_bin {
    ($mode:expr, $n:literal) => {
        #[cfg(target_os = "uefi")]
        mod pe {
            #[unsafe(export_name = "efi_main")]
            pub extern "efiapi" fn efi_main(magic: u64, host_abi: u64) -> usize {
                $crate::entry(magic, host_abi, $mode)
            }
            #[panic_handler]
            fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
                loop {
                    core::hint::spin_loop();
                }
            }
        }
        #[cfg(not(target_os = "uefi"))]
        fn main() {}
    };
}
