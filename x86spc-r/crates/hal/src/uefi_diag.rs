// made in Kim.T.W. 수정일 : 2026-11-28
//! 부팅 진단용 펌웨어 경계 (A묶음 D1~D5, 시험판 전용 — feature `diag`) — UEFI 변수(NVRAM).
//! 주기 타이머(`timer_start`)는 제품판의 소리 멈춤 감시도 쓰므로 `uefi` 쪽에 있다.
//!
//! 9.0.23 대응: `hang_nv_put`/`hang_nv_move`(X86MSXHANG 변수). 모두 실패해도 부팅은 계속된다.

use super::{Guid, SUCCESS, Status};
use crate::BspToken;
use core::ffi::c_void;

/// 9.0.23 의 멈춤 기록 변수와 같은 제조자 GUID (`hang_guid`)
const DIAG_GUID: Guid = Guid(0x7e1a_6d3b, 0x4c52, 0x4f0e, [0x9b, 0x12, 0x58, 0x36, 0x4d, 0x53, 0x58, 0x02]);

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
