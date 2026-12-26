// made in Kim.T.W. 수정일 : 2026-11-28
//! 부팅 진단용 펌웨어 경계 (A묶음 D1~D5, 시험판 전용 — feature `diag`) — 부팅 볼륨에 **쓰기**, UEFI 변수(NVRAM), 차가운 재시작.
//! 주기 타이머(`timer_start`)는 제품판의 소리 멈춤 감시도 쓰므로 `uefi` 쪽에 있다.
//!
//! 9.0.23 대응: `plat_write`(States\boot.log·LOG\BOOT_X…), `hang_nv_put`/`hang_nv_move`(X86MSXHANG 변수), `fw_tick`(이벤트 타이머).
//! 모두 실패해도 부팅은 계속된다(호출한 쪽이 결과를 무시해도 되게 `Result`/`bool` 만 돌려줌).

use super::{Guid, SUCCESS, Status};
use crate::BspToken;
use core::ffi::c_void;

const LOADED_IMAGE_GUID: Guid = Guid(0x5b1b_31a1, 0x9562, 0x11d2, [0x8e, 0x3f, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b]);
const SFS_GUID: Guid = Guid(0x964e_5b22, 0x6459, 0x11d2, [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b]);
/// 9.0.23 의 멈춤 기록 변수와 같은 제조자 GUID (`hang_guid`)
const DIAG_GUID: Guid = Guid(0x7e1a_6d3b, 0x4c52, 0x4f0e, [0x9b, 0x12, 0x58, 0x36, 0x4d, 0x53, 0x58, 0x02]);

#[repr(C)]
struct LoadedImage {
    revision: u32,
    parent: *mut c_void,
    system_table: *mut c_void,
    device_handle: *mut c_void,
}

#[repr(C)]
struct Sfs {
    revision: u64,
    open_volume: extern "efiapi" fn(this: *mut Sfs, root: *mut *mut FileProto) -> Status,
}

#[repr(C)]
struct FileProto {
    revision: u64,
    open: extern "efiapi" fn(this: *mut FileProto, new: *mut *mut FileProto, name: *const u16, mode: u64, attr: u64) -> Status,
    close: extern "efiapi" fn(this: *mut FileProto) -> Status,
    delete: extern "efiapi" fn(this: *mut FileProto) -> Status,
    read: *const c_void,
    write: extern "efiapi" fn(this: *mut FileProto, size: *mut usize, buf: *const c_void) -> Status,
    get_position: *const c_void,
    set_position: *const c_void,
    get_info: *const c_void,
    set_info: *const c_void,
    flush: extern "efiapi" fn(this: *mut FileProto) -> Status,
}

const MODE_READ: u64 = 1;
const MODE_WRITE: u64 = 2;
const MODE_CREATE: u64 = 1 << 63;
const ATTR_DIRECTORY: u64 = 0x10;

/// 부팅 볼륨 루트를 연다.
fn open_root(t: &BspToken) -> Result<*mut FileProto, Status> {
    let li = super::handle_protocol(t, super::image(t), &LOADED_IMAGE_GUID) as *const LoadedImage;
    if li.is_null() {
        return Err(1);
    }
    // SAFETY: 펌웨어가 준 LoadedImage.
    let dev = unsafe { (*li).device_handle };
    let sfs = super::handle_protocol(t, dev, &SFS_GUID) as *mut Sfs;
    if sfs.is_null() {
        return Err(2);
    }
    let mut root: *mut FileProto = core::ptr::null_mut();
    // SAFETY: OpenVolume — 펌웨어 SFS.
    let s = unsafe { ((*sfs).open_volume)(sfs, &mut root) };
    if s != SUCCESS || root.is_null() { Err(s.max(3)) } else { Ok(root) }
}

/// `name`(한 칸짜리 이름)을 UCS-2 로
fn ucs2(name: &str, out: &mut [u16; 128]) -> bool {
    let mut n = 0;
    for c in name.chars() {
        if n + 2 > out.len() || (c as u32) >= 0x1_0000 {
            return false;
        }
        out[n] = c as u16;
        n += 1;
    }
    out[n] = 0;
    true
}

/// 부팅 볼륨의 파일 `path`(`\LOG\BOOT.TXT` 꼴, `/` 도 됨)를 **새로 만들어** `data` 를 쓴다(있던 파일은 지움). 폴더가 없으면 만든다.
/// 실패하면 펌웨어 상태 값(0 아님). 펌웨어 SFS 가 FAT 일 때 확인(exFAT 는 펌웨어에 따라 안 될 수 있음).
pub fn fs_write(t: &BspToken, path: &str, data: &[u8]) -> Result<(), Status> {
    if super::sfs::writes_locked() {
        return Err((1usize << 63) | 8); // 늘린 USB 위에는 더 쓰지 않는다
    }
    let root = open_root(t)?;
    let mut cur = root;
    let mut result = Ok(());
    let mut parts = path.split(['\\', '/']).filter(|s| !s.is_empty()).peekable();
    while let Some(part) = parts.next() {
        let mut nm = [0u16; 128];
        if !ucs2(part, &mut nm) {
            result = Err(4);
            break;
        }
        let last = parts.peek().is_none();
        let mut next: *mut FileProto = core::ptr::null_mut();
        if !last {
            // SAFETY: Open(READ|WRITE|CREATE, DIRECTORY) — 있으면 그대로 열고 없으면 만든다.
            let s = unsafe { ((*cur).open)(cur, &mut next, nm.as_ptr(), MODE_READ | MODE_WRITE | MODE_CREATE, ATTR_DIRECTORY) };
            if s != SUCCESS || next.is_null() {
                result = Err(s.max(5));
                break;
            }
            if cur != root {
                // SAFETY: 연 폴더 닫기.
                unsafe { ((*cur).close)(cur) };
            }
            cur = next;
            continue;
        }
        // 마지막 = 파일: 있으면 지우고(크기가 줄 수 있으므로) 새로 만든다
        // SAFETY: Open — 있으면 Delete 로 닫으며 지움.
        let s = unsafe { ((*cur).open)(cur, &mut next, nm.as_ptr(), MODE_READ | MODE_WRITE, 0) };
        if s == SUCCESS && !next.is_null() {
            // SAFETY: Delete 는 핸들을 닫는다.
            unsafe { ((*next).delete)(next) };
            next = core::ptr::null_mut();
        }
        // SAFETY: Open(CREATE).
        let s = unsafe { ((*cur).open)(cur, &mut next, nm.as_ptr(), MODE_READ | MODE_WRITE | MODE_CREATE, 0) };
        if s != SUCCESS || next.is_null() {
            result = Err(s.max(6));
            break;
        }
        let mut n = data.len();
        // SAFETY: Write — data 는 n 바이트.
        let s = unsafe { ((*next).write)(next, &mut n, data.as_ptr().cast()) };
        if s != SUCCESS || n != data.len() {
            result = Err(s.max(7));
        }
        // SAFETY: 쓴 파일을 밀어 넣고 닫는다.
        unsafe {
            ((*next).flush)(next);
            ((*next).close)(next);
        }
    }
    if cur != root {
        // SAFETY: 연 폴더 닫기.
        unsafe { ((*cur).close)(cur) };
    }
    // SAFETY: 루트 닫기.
    unsafe { ((*root).close)(root) };
    result
}

#[repr(C)]
struct RuntimeServicesV {
    hdr: super::TableHeader,
    /// 6 = GetVariable, 7 = GetNextVariableName, 8 = SetVariable
    f: [*const c_void; 14],
}

fn var_name(name: &str, out: &mut [u16; 32]) -> bool {
    if name.len() + 1 > out.len() || !name.is_ascii() {
        return false;
    }
    for (i, b) in name.bytes().enumerate() {
        out[i] = u16::from(b);
    }
    out[name.len()] = 0;
    true
}

/// UEFI 변수(비휘발 + 부팅 서비스 접근, 속성 3)에 쓴다. `data` 가 비면 지운다.
pub fn nv_set(t: &BspToken, name: &str, data: &[u8]) -> bool {
    let rs = super::st(t).runtime_services as *const RuntimeServicesV;
    let mut nm = [0u16; 32];
    if rs.is_null() || !var_name(name, &mut nm) {
        return false;
    }
    // SAFETY: 런타임 서비스 표의 SetVariable(규격 위치 8).
    let f: extern "efiapi" fn(*const u16, *const Guid, u32, usize, *const c_void) -> Status = unsafe { core::mem::transmute((*rs).f[8]) };
    let attr = if data.is_empty() { 0 } else { 3 };
    f(nm.as_ptr(), &DIAG_GUID, attr, data.len(), data.as_ptr().cast()) == SUCCESS
}

/// UEFI 변수 읽기. 읽은 바이트 수(없으면 `None`).
pub fn nv_get(t: &BspToken, name: &str, out: &mut [u8]) -> Option<usize> {
    let rs = super::st(t).runtime_services as *const RuntimeServicesV;
    let mut nm = [0u16; 32];
    if rs.is_null() || !var_name(name, &mut nm) {
        return None;
    }
    // SAFETY: GetVariable(규격 위치 6).
    let f: extern "efiapi" fn(*const u16, *const Guid, *mut u32, *mut usize, *mut c_void) -> Status = unsafe { core::mem::transmute((*rs).f[6]) };
    let mut attr = 0u32;
    let mut sz = out.len();
    if f(nm.as_ptr(), &DIAG_GUID, &mut attr, &mut sz, out.as_mut_ptr().cast()) != SUCCESS || sz == 0 {
        return None;
    }
    Some(sz.min(out.len()))
}

/// 펌웨어 런타임 `ResetSystem`(차가운 재시작). 돌아오지 않는다(실패하면 돌아옴).
pub fn reset_system(t: &BspToken) {
    let rs = super::st(t).runtime_services as *const RuntimeServicesV;
    if rs.is_null() {
        return;
    }
    // SAFETY: 런타임 서비스 표의 ResetSystem(규격 위치 10) — 종류 0 = ResetCold.
    let f: extern "efiapi" fn(u32, usize, usize, *const c_void) = unsafe { core::mem::transmute((*rs).f[10]) };
    f(0, 0, 0, core::ptr::null());
}
