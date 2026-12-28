// made in Kim.T.W. 수정일 : 2026-12-22
//! 펌웨어 블록 장치(저장장치) 경계 — 장치 목록과 성격 (`EFI_BLOCK_IO`·`EFI_BLOCK_IO2`). 여기서는 읽지도 쓰지도 않는다.
//!
//! - 모든 함수는 [`BspToken`]이 필요하다(펌웨어는 메인 코어 전용).

use super::{Guid, SUCCESS, Status, bs_fn};
use crate::BspToken;
use core::ffi::c_void;

const BS_FREE_POOL: usize = 6;
const BS_HANDLE_PROTOCOL: usize = 16;
const BS_LOCATE_HANDLE_BUFFER: usize = 36;

const BLOCK_IO_GUID: Guid = Guid(0x964e_5b21, 0x6459, 0x11d2, [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b]);
const BLOCK_IO2_GUID: Guid = Guid(0xa77b_2472, 0xe282, 0x4e9f, [0xa2, 0x45, 0xc2, 0xc0, 0xe2, 0x7b, 0xbc, 0xc1]);
const DISK_IO2_GUID: Guid = Guid(0x151c_8eae, 0x7f2c, 0x472c, [0x9e, 0x54, 0x98, 0x28, 0x19, 0x4f, 0x6a, 0x88]);
const DEVICE_PATH_GUID: Guid = Guid(0x0957_6e91, 0x6d3f, 0x11d2, [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b]);

#[repr(C)]
struct Media {
    media_id: u32,
    removable: u8,
    present: u8,
    logical_partition: u8,
    read_only: u8,
    write_caching: u8,
    block_size: u32,
    io_align: u32,
    last_block: u64,
}

#[repr(C)]
struct BlockIo {
    revision: u64,
    media: *const Media,
}

/// 장치가 붙은 길.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    Usb,
    Nvme,
    Sata,
    Scsi,
    Other,
}

/// 블록 장치 정보.
#[derive(Debug, Clone, Copy)]
pub struct BlockInfo {
    pub bus: Bus,
    pub removable: bool,
    pub present: bool,
    /// 파티션(디스크 전체가 아님)
    pub partition: bool,
    pub read_only: bool,
    pub block_size: u32,
    pub io_align: u32,
    pub last_block: u64,
    pub media_id: u32,
    /// 안 막는 블록 읽기(`EFI_BLOCK_IO2`)가 있는지
    pub has_bio2: bool,
    /// 안 막는 바이트 단위 읽기(`EFI_DISK_IO2`)가 있는지
    pub has_dio2: bool,
}

impl BlockInfo {
}

/// 블록 장치 하나.
#[derive(Clone, Copy)]
pub struct BlockDev {
    /// 펌웨어 손잡이 (장치 경로로 어느 컨트롤러 밑인지 볼 때)
    pub handle: *mut c_void,
    pub info: BlockInfo,
}

fn handle_protocol(t: &BspToken, h: *mut c_void, g: &Guid) -> *mut c_void {
    // SAFETY: HandleProtocol 함수 모양은 규격대로.
    let f: extern "efiapi" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Status =
        unsafe { core::mem::transmute(bs_fn(t, BS_HANDLE_PROTOCOL)) };
    let mut p: *mut c_void = core::ptr::null_mut();
    if f(h, g, &mut p) == SUCCESS { p } else { core::ptr::null_mut() }
}

/// 장치 경로를 따라가며 어떤 길(USB·NVMe…)에 붙었는지 본다.
fn bus_of(t: &BspToken, h: *mut c_void) -> Bus {
    let mut p = handle_protocol(t, h, &DEVICE_PATH_GUID) as *const u8;
    if p.is_null() {
        return Bus::Other;
    }
    let mut bus = Bus::Other;
    for _ in 0..64 {
        // SAFETY: 펌웨어가 준 장치 경로. 노드 머리(종류·하위 종류·길이 2바이트)를 읽고 길이만큼 넘어간다.
        let (ty, sub, len) = unsafe { (*p, *p.add(1), u16::from_le_bytes([*p.add(2), *p.add(3)])) };
        if ty == 0x7f || len < 4 {
            break;
        }
        if ty == 0x03 {
            bus = match sub {
                0x05 | 0x0f | 0x10 => return Bus::Usb, // USB, USB class, USB WWID
                0x17 => Bus::Nvme,
                0x12 => Bus::Sata,
                0x02 => Bus::Scsi,
                _ => bus,
            };
        }
        // SAFETY: 같은 장치 경로 안에서 다음 노드로.
        p = unsafe { p.add(usize::from(len)) };
    }
    bus
}

/// 블록 장치를 모두 찾아 `out`에 채우고 개수를 돌려준다(넘치면 앞에서부터).
pub fn block_devices(t: &BspToken, out: &mut [Option<BlockDev>]) -> usize {
    // SAFETY: LocateHandleBuffer 함수 모양은 규격대로. 검색 방식 2 = ByProtocol.
    let f: extern "efiapi" fn(u32, *const Guid, *const c_void, *mut usize, *mut *mut *mut c_void) -> Status =
        unsafe { core::mem::transmute(bs_fn(t, BS_LOCATE_HANDLE_BUFFER)) };
    let (mut n, mut hs): (usize, *mut *mut c_void) = (0, core::ptr::null_mut());
    if f(2, &BLOCK_IO_GUID, core::ptr::null(), &mut n, &mut hs) != SUCCESS || hs.is_null() {
        return 0;
    }
    let mut k = 0;
    for i in 0..n {
        if k >= out.len() {
            break;
        }
        // SAFETY: 펌웨어가 준 손잡이 배열(n개).
        let h = unsafe { *hs.add(i) };
        let bio = handle_protocol(t, h, &BLOCK_IO_GUID) as *mut BlockIo;
        if bio.is_null() {
            continue;
        }
        // SAFETY: 펌웨어가 준 BlockIo 와 그 Media.
        let m = unsafe { &*(*bio).media };
        let bio2 = handle_protocol(t, h, &BLOCK_IO2_GUID);
        let info = BlockInfo {
            bus: bus_of(t, h),
            removable: m.removable != 0,
            present: m.present != 0,
            partition: m.logical_partition != 0,
            read_only: m.read_only != 0,
            block_size: m.block_size,
            io_align: m.io_align,
            last_block: m.last_block,
            media_id: m.media_id,
            has_bio2: !bio2.is_null(),
            has_dio2: !handle_protocol(t, h, &DISK_IO2_GUID).is_null(),
        };
        out[k] = Some(BlockDev { handle: h, info });
        k += 1;
    }
    // SAFETY: FreePool 함수 모양은 규격대로. LocateHandleBuffer 가 잡은 배열을 돌려준다.
    let free: extern "efiapi" fn(*mut c_void) -> Status = unsafe { core::mem::transmute(bs_fn(t, BS_FREE_POOL)) };
    free(hs as *mut c_void);
    k
}

/// 장치 경로 한 개의 바이트 (끝 노드는 뺌). 못 얻거나 깨졌으면 `None`
fn device_path<'a>(t: &BspToken, h: *mut c_void) -> Option<&'a [u8]> {
    let p = handle_protocol(t, h, &DEVICE_PATH_GUID) as *const u8;
    if p.is_null() {
        return None;
    }
    let mut n = 0usize;
    for _ in 0..64 {
        // SAFETY: 펌웨어가 준 장치 경로 — 노드 머리(종류·하위 종류·길이 2바이트)를 읽고 길이만큼 넘어간다.
        let (ty, sub, len) = unsafe { (*p.add(n), *p.add(n + 1), usize::from(u16::from_le_bytes([*p.add(n + 2), *p.add(n + 3)]))) };
        if ty == 0x7f && sub == 0xff {
            // SAFETY: 위에서 따라온 n 바이트는 모두 이 경로 안이다.
            return Some(unsafe { core::slice::from_raw_parts(p, n) });
        }
        if len < 4 {
            return None;
        }
        n += len;
    }
    None
}

/// 부팅 USB 의 디스크 전체 블록 장치 (C `find_boot_disk`): 이 프로그램이 실린 파티션의 장치 경로가 앞부분인 "파티션이 아닌" 장치.
/// 파티션 표가 없는 USB(릴리스 img 를 그대로 구운 것)는 부팅 장치가 곧 디스크 전체라 경로가 똑같다 — 그것도 받는다.
/// 512 바이트 블록만 받는다. 없으면 `None`.
pub fn boot_disk(t: &BspToken) -> Option<BlockDev> {
    let boot = super::file::boot_device_handle(t)?;
    let pdp = device_path(t, boot)?;
    let mut devs: [Option<BlockDev>; 32] = [None; 32];
    let n = block_devices(t, &mut devs);
    devs[..n].iter().flatten().copied().find(|d| {
        d.info.present
            && !d.info.partition
            && d.info.block_size == 512
            && device_path(t, d.handle).is_some_and(|dp| !dp.is_empty() && pdp.starts_with(dp))
    })
}
