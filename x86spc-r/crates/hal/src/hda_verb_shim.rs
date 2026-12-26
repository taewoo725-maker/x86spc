// made in Kim.T.W. 수정일 : 2026-12-19
//! 호스트 시험 전용 `crate::uefi` 대역 — `hda.rs` 가 부르는 펌웨어 함수 셋(`stall`·`alloc_pages`·`set_mem_type`)만 흉내 낸다.
//!
//! `stall` 은 시험이 걸어 둔 갈고리(hook)를 부른다: 가짜 컨트롤러가 그 사이에 직접 명령(ICOI)에 답하고, 답할 명령이 없으면 기다림으로 적는다
//! (`hda_verb_trace.rs`). 제품 코드에는 들어가지 않는다 (`lib.rs` 에서 `cfg(all(test, not(target_os = "uefi")))`).

use crate::BspToken;
use std::boxed::Box;
use std::cell::RefCell;

type Hook = Box<dyn FnMut(usize)>;

std::thread_local! {
    static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
}

/// 이 스레드의 `stall` 갈고리를 바꾼다 (`None` = 아무것도 안 함)
pub fn set_stall_hook(h: Option<Hook>) {
    HOOK.with(|c| *c.borrow_mut() = h);
}

/// 마이크로초 대기 대신 갈고리 호출
pub fn stall(_t: &BspToken, us: usize) {
    let h = HOOK.with(|c| c.borrow_mut().take());
    if let Some(mut h) = h {
        h(us);
        HOOK.with(|c| {
            let mut b = c.borrow_mut();
            if b.is_none() {
                *b = Some(h);
            }
        });
    }
}

/// 호스트에는 펌웨어 쪽 메모리가 없다
pub fn alloc_pages(_t: &BspToken, _bytes: usize, _below_4g: bool) -> Option<&'static mut [u8]> {
    None
}

/// 캐시 속성 지정은 호스트에서 아무 일도 안 함
pub fn set_mem_type(_t: &BspToken, _base: u64, _size: u64, _attr: u64) -> u32 {
    0
}
