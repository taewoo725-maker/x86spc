// made in Kim.T.W. 수정일 : 2026-12-23
//! 화면 경계 — `EFI_GRAPHICS_OUTPUT_PROTOCOL`(GOP)·`EFI_EDID_ACTIVE_PROTOCOL` (S1a).
//!
//! 9.0.23 `uefi/main.c` 의 GOP 부분과 같은 규칙: 모드 = 화소 형식이 RGB/BGR 8비트이고 800×600~1920×1200 (9.0.23 은 640×480~, 뺌) 인 것 중
//! 넓이가 가장 큰 것(같으면 앞 번호), 그리기는 뒷버퍼 → `Blt(BufferToVideo)`.

use super::{Guid, SUCCESS, Status};
use crate::BspToken;

const GOP_GUID: Guid = Guid(0x9042_a9de, 0x23dc, 0x4a38, [0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a]);

#[repr(C)]
struct ModeInfo {
    version: u32,
    hres: u32,
    vres: u32,
    pixel_format: u32,
    pixel_mask: [u32; 4],
    pixels_per_scan_line: u32,
}

#[repr(C)]
struct Mode {
    max_mode: u32,
    mode: u32,
    info: *const ModeInfo,
    size_of_info: usize,
    frame_buffer_base: u64,
    frame_buffer_size: usize,
}

#[repr(C)]
struct GopProto {
    query_mode: extern "efiapi" fn(this: *mut GopProto, mode: u32, size: *mut usize, info: *mut *const ModeInfo) -> Status,
    set_mode: extern "efiapi" fn(this: *mut GopProto, mode: u32) -> Status,
    blt: extern "efiapi" fn(
        this: *mut GopProto,
        buf: *mut u32,
        op: u32,
        sx: usize,
        sy: usize,
        dx: usize,
        dy: usize,
        w: usize,
        h: usize,
        delta: usize,
    ) -> Status,
    mode: *const Mode,
}

/// 지금 화면 모드.
#[derive(Debug, Clone, Copy)]
pub struct ModeNow {
    pub w: u32,
    pub h: u32,
    /// 줄당 화소 수 (직접 쓰기용)
    pub stride: u32,
    /// BGR 순서 (`PixelBlueGreenRedReserved8BitPerColor`) — 9.0.23 `d.bgr`
    pub bgr: bool,
    pub mode: u32,
    pub fb_base: u64,
    pub fb_size: usize,
}

/// GOP.
#[derive(Clone, Copy)]
pub struct Gop {
    p: *mut GopProto,
}

impl Gop {
    pub fn locate(t: &BspToken) -> Option<Self> {
        let p = super::locate_protocol(t, &GOP_GUID) as *mut GopProto;
        (!p.is_null()).then_some(Self { p })
    }

    /// 뒷버퍼 `buf`(폭 `bw` 화소)의 사각형 `(sx, sy, w, h)` 를 화면의 `(dx, dy)` 로 — 작은 버퍼로 화면 일부만 그릴 때(진단 표시).
    pub fn blt_to(&self, buf: &mut [u32], bw: u32, src: (u32, u32), dst: (u32, u32), size: (u32, u32)) {
        let (sx, sy) = src;
        let (dx, dy) = dst;
        let (w, h) = size;
        if w == 0 || h == 0 || ((sy + h) as usize) * (bw as usize) > buf.len() || sx + w > bw {
            return;
        }
        count_upload();
        // SAFETY: Blt — buf 는 (bw × (sy+h)) 이상, 펌웨어는 읽기만.
        unsafe {
            ((*self.p).blt)(self.p, buf.as_mut_ptr(), 2, sx as usize, sy as usize, dx as usize, dy as usize, w as usize, h as usize, bw as usize * 4);
        }
    }

    /// 모드 수
    pub fn max_mode(&self) -> u32 {
        // SAFETY: 펌웨어가 준 GOP 의 Mode 표.
        unsafe { (*(*self.p).mode).max_mode }
    }

    /// 모드 `i` 의 (가로, 세로, 화소 형식). 실패하면 `None`.
    pub fn query(&self, i: u32) -> Option<(u32, u32, u32)> {
        let mut sz = 0usize;
        let mut info: *const ModeInfo = core::ptr::null();
        // SAFETY: QueryMode — 펌웨어가 info 를 채움(펌웨어 소유, 읽기만).
        let s = unsafe { ((*self.p).query_mode)(self.p, i, &mut sz, &mut info) };
        if s != SUCCESS || info.is_null() {
            return None;
        }
        // SAFETY: 방금 받은 모드 정보.
        unsafe { Some(((*info).hres, (*info).vres, (*info).pixel_format)) }
    }

    pub fn set_mode(&self, _t: &BspToken, i: u32) -> bool {
        // SAFETY: SetMode — 펌웨어 GOP.
        unsafe { ((*self.p).set_mode)(self.p, i) == SUCCESS }
    }

    pub fn now(&self) -> ModeNow {
        // SAFETY: 펌웨어가 준 Mode 표·모드 정보.
        unsafe {
            let m = &*(*self.p).mode;
            let i = &*m.info;
            ModeNow {
                w: i.hres,
                h: i.vres,
                stride: i.pixels_per_scan_line,
                bgr: i.pixel_format == 1,
                mode: m.mode,
                fb_base: m.frame_buffer_base,
                fb_size: m.frame_buffer_size,
            }
        }
    }

    /// 뒷버퍼의 사각형을 화면으로 (`Blt(EfiBltBufferToVideo)`, 9.0.23 `present_rect`).
    /// `buf` = 화면 폭 `w` 짜리 32비트 화소 배열 전체, `r` = (x0, y0, x1, y1).
    pub fn blt(&self, _t: &BspToken, buf: &mut [u32], w: u32, r: (u32, u32, u32, u32)) {
        let (x0, y0, x1, y1) = crate::clip_rect(r, w, (buf.len() / w.max(1) as usize) as u32);
        if x1 <= x0 || y1 <= y0 || (y1 as usize) * (w as usize) > buf.len() {
            return;
        }
        count_upload();
        // SAFETY: Blt — buf 는 (w × y1) 이상, 펌웨어는 읽기만.
        unsafe {
            ((*self.p).blt)(
                self.p,
                buf.as_mut_ptr(),
                2,
                x0 as usize,
                y0 as usize,
                x0 as usize,
                y0 as usize,
                (x1 - x0) as usize,
                (y1 - y0) as usize,
                w as usize * 4,
            );
        }
    }
}

static UPLOADS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

fn count_upload() {
    UPLOADS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

/// 화면 메모리에 직접 복사 (9.0.23 `present_rect` 의 `g_direct` 길: `rep movsq` + `sfence`).
/// 화면 메모리를 WC 로 바꾼 뒤에만 빠르다. `buf` = 화면 폭 `w` 짜리 뒷버퍼, `r` = (x0, y0, x1, y1).
pub fn direct_copy(mode: &ModeNow, buf: &[u32], w: u32, r: (u32, u32, u32, u32)) {
    let (x0, y0, x1, y1) = crate::clip_rect(r, w.min(mode.w), mode.h);
    if x1 <= x0 || y1 <= y0 || (y1 as usize) * (w as usize) > buf.len() || mode.fb_base == 0 {
        return;
    }
    let pitch = mode.stride as usize * 4;
    if (y1 as usize - 1) * pitch + x1 as usize * 4 > mode.fb_size {
        return;
    }
    count_upload();
    let bytes = (x1 - x0) as usize * 4;
    for y in y0..y1 {
        let d = mode.fb_base as usize + y as usize * pitch + x0 as usize * 4;
        let s = buf[(y * w + x0) as usize..].as_ptr();
        // SAFETY: d 는 펌웨어가 알려 준 화면 메모리 안(위에서 크기 확인), s 는 뒷버퍼 안. 겹치지 않음.
        unsafe {
            let (mut dp, mut sp, mut n) = (d, s as usize, bytes / 8);
            core::arch::asm!("rep movsq", inout("rdi") dp, inout("rsi") sp, inout("rcx") n, options(nostack, preserves_flags));
            if bytes & 4 != 0 {
                core::ptr::write_volatile(dp as *mut u32, core::ptr::read(sp as *const u32));
            }
            let _ = (dp, sp, n);
        }
    }
    // SAFETY: 쓰기 결합 버퍼를 내보냄.
    unsafe { core::arch::asm!("sfence", options(nostack, preserves_flags)) };
}
