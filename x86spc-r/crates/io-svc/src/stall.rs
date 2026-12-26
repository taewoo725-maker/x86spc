// made in Kim.T.W. 수정일 : 2026-12-21
//! 끝내기·요청 기다림용 순수 판단 두 가지 (UEFI 없이 시험하려고 `io-boot` 에서 뺌).
//!
//! - [`StallWatch`]: IO 코어 진행 표지가 일정 시간 안 변했는지 (끝내기 기다림이 "코어가 멈춤" 을 가려 끊는 데 씀)
//! - [`RpcEntry`]: 랜 요청 칸을 걸기 전 상태에 따른 처리 (시간 초과 뒤 늦게 온 답을 버리고 칸을 되찾음)

/// 진행 표지가 일정 시간 안 변했는지 보는 상태. `step(표지, 지금_µs)` 는 멈췄다고 볼 때 `true`.
#[derive(Clone, Copy, Debug)]
pub struct StallWatch {
    last: u32,
    since_us: u64,
    limit_us: u64,
}

impl StallWatch {
    pub const fn new(prog: u32, now_us: u64, limit_us: u64) -> Self {
        Self { last: prog, since_us: now_us, limit_us }
    }

    pub fn step(&mut self, prog: u32, now_us: u64) -> bool {
        if prog != self.last {
            self.last = prog;
            self.since_us = now_us;
            return false;
        }
        now_us.saturating_sub(self.since_us) >= self.limit_us
    }
}

/// 요청을 걸기 전 칸 상태 (0 = 비어 있음, 1 = IO 코어가 가짐, 2 = 답이 와 있음)에 따른 처리
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RpcEntry {
    /// 비어 있다 — 그대로 건다
    Go,
    /// 늦게 온 답이 남아 있다 — 버리고 비운 뒤 건다 (코어는 답을 낸 뒤 칸을 더 만지지 않는다)
    DropLate,
    /// IO 코어가 아직 가지고 있다 — 실패
    Busy,
}

impl RpcEntry {
    pub const FREE: u8 = 0;
    pub const REQ: u8 = 1;
    pub const DONE: u8 = 2;

    pub fn of(state: u8) -> Self {
        match state {
            Self::FREE => Self::Go,
            Self::DONE => Self::DropLate,
            _ => Self::Busy,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stall_only_when_progress_stays_put() {
        let mut w = StallWatch::new(5, 0, 20_000_000);
        assert!(!w.step(5, 19_999_999)); // 한도 직전
        assert!(!w.step(6, 21_000_000)); // 표지가 움직이면 시간을 다시 센다
        assert!(!w.step(6, 40_999_999));
        assert!(w.step(6, 41_000_000)); // 20 초 동안 그대로 → 멈춤
    }

    #[test]
    fn late_answer_is_dropped_but_pending_request_stays_busy() {
        assert_eq!(RpcEntry::of(0), RpcEntry::Go);
        assert_eq!(RpcEntry::of(2), RpcEntry::DropLate);
        assert_eq!(RpcEntry::of(1), RpcEntry::Busy);
        assert_eq!(RpcEntry::of(7), RpcEntry::Busy);
    }
}
