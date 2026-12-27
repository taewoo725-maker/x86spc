//! 부팅 때 드라이버 블록(소리·터치패드·기종) 고르기·올리기 (USB 를 넘겨받기 전, 펌웨어 파일 길).
//! NEWmsx `shell/src/drvboot.rs` 에서 무선·유선랜을 뺀 것.
#![allow(unsafe_code)]

use drvmgr::boot::Env;
use drvmgr::ini::Name;
use hal::BspToken;

use crate::bootlog;
use crate::bootvol::BootVol;

const MAX_BLOCKS: usize = 64; // DRV\WIFI 아래 블록 폴더 수 (2026-12-18: 무선 블록 15개 + 시험 블록이라 16 은 모자람)
const MAX_PRESENT: usize = 16;

mod blocks;
mod classes;
pub use blocks::tick;
pub use classes::{board_tick, boot_blocks, sound_result, touch_tick, touch_try, touch_used, usb_sound_boot_done, usb_sound_tick};

/// 블록 폴더 안 파일 읽기 (부팅 USB — 펌웨어 길 또는 넘겨받은 길)
struct Reader<'a> {
    t: &'a BspToken,
    v: &'a BootVol,
    /// 종류 번호 (`drvabi::CLASS_*` — `DRV\<종류>\<블록>\` 의 위치를 정함)
    class: u32,
    block: Name,
}

impl Reader<'_> {
    fn path<'b>(&self, file: &str, buf: &'b mut [u8; 128]) -> Option<&'b str> {
        let n = drvmgr::block_path(buf, self.class, self.block.as_str(), file)?;
        core::str::from_utf8(&buf[..n]).ok()
    }
}

impl Env for Reader<'_> {
    fn read(&mut self, file: &str, max: usize) -> Option<&'static [u8]> {
        let mut pb = [0u8; 128];
        let p = self.path(file, &mut pb)?;
        let sz = self.v.size(self.t, p)? as usize;
        if sz == 0 || sz > max {
            return None;
        }
        let buf = hal::uefi::alloc_pages(self.t, sz, false)?;
        let n = self.v.read(self.t, p, buf).ok()?;
        Some(&buf[..n])
    }
    fn log(&mut self, a: core::fmt::Arguments<'_>) {
        bootlog::diag_note(a);
    }
}

/// 폴더 목록 (넘겨받은 USB 는 `BootVol::list`, 펌웨어 길은 SimpleFS)
fn list(t: &BspToken, v: &BootVol, dir: &str, f: &mut dyn FnMut(&str, bool) -> bool) -> bool {
    if v.list(dir, f) {
        return true;
    }
    let Some(sfs) = hal::uefi::file::boot_device_handle(t).and_then(|h| hal::uefi::sfs::Vol::open(t, h)) else { return false };
    sfs.list(dir, |nm, is_dir, _, _| f(nm, is_dir))
}
