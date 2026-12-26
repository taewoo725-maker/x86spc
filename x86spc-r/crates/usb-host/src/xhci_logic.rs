// made in Kim.T.W. 수정일 : 2026-12-21
//! xHCI 오류 복구·포트 열거 규칙 — 레지스터·메모리를 만지지 않는 **판단 부분**(실기 넘겨받기 개선, `docs\베어메탈_xHCI_USB_심층_20261127.md` §9-5).
//!
//! `io-usb` 의 컨트롤러 코드는 UEFI 에서만 빌드되므로, 거기서 쓰는 순서·판단을 여기에 두고 가짜 컨트롤러로 호스트에서 시험한다.
//! - [`recover_ep`]: 끝점 복구(F1·F6) — 출력 문맥의 끝점 상태(Halted/Running/Stopped)로 Reset / Stop 을 고르고 Set TR Dequeue.
//! - [`abort_command`]: 명령이 걸렸을 때 Command Abort(F2) — CA 쓰기 → CRR 이 내려가길 기다림 → 이벤트 비우기 → 링 다시 시작.
//! - [`judge`]: 루트 포트 하나의 열거 판단(F4) — 디바운스 · USB3 훈련 대기 · Warm Reset · Disabled 복구 · 리셋 재시도.
//! - [`parse_protocol`]·[`PortMap`]: Supported Protocol 확장 능력으로 USB2/USB3 포트 구분.
//! - 시간 상수와 컨트롤러 예외(Soft Retry 금지 목록, Intel 포트 전환 조건).

use crate::trb::code;

/// 평소 명령 하나를 기다리는 한도(Linux 5 s, EDK2 10 s — 사양엔 수치가 없다). 넘으면 Command Abort.
pub const CMD_TIMEOUT_US: u64 = 5_000_000;
/// 전송(제어·벌크) 하나를 기다리는 한도. 넘으면 Stop Endpoint 로 걷어낸다.
pub const TRANSFER_TIMEOUT_US: u64 = 5_000_000;
/// Command Abort 뒤 CRR 이 내려가길 기다리는 한도(사양 §4.6.1.2 의 5 s). 넘으면 컨트롤러 전체 리셋.
pub const ABORT_CRR_US: u64 = 5_000_000;
/// 연결(CCS=1)이 이만큼 계속 보이면 안정으로 본다(USB2 §7.1.7.3 T(ATTDB) ≥ 100 ms).
pub const PORT_DEBOUNCE_US: u64 = 100_000;
/// 포트 리셋 뒤 장치 회복 시간(TinyUSB 50 ms, 최소 10 ms).
pub const PORT_RESET_RECOVERY_US: u64 = 50_000;
/// SET_ADDRESS(Address Device) 뒤 장치 회복 시간(USB2 §9.2.6.3 2 ms, Linux·TinyUSB 10 ms).
pub const SET_ADDRESS_RECOVERY_US: u64 = 10_000;
/// HCRST 를 쓴 직후 쉬는 시간(Intel 컨트롤러가 1 ms 안에 레지스터를 읽으면 드물게 먹통).
pub const HCRST_SETTLE_US: u64 = 1_000;

/// 끝점 상태(출력 끝점 문맥 dword0 비트 2:0, xHCI §6.2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpState {
    Disabled,
    Running,
    Halted,
    Stopped,
    Error,
    /// 읽을 수 없음(출력 문맥을 모르는 경로)이거나 예약 값
    Unknown,
}

impl EpState {
    /// 출력 끝점 문맥의 첫 dword 에서.
    pub fn from_ctx_dword0(v: u32) -> Self {
        match v & 7 {
            0 => Self::Disabled,
            1 => Self::Running,
            2 => Self::Halted,
            3 => Self::Stopped,
            4 => Self::Error,
            _ => Self::Unknown,
        }
    }
}

/// 명령 하나의 결과(복구용으로 줄인 것).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmdResult {
    Ok,
    /// 완료 코드 19 — 상태가 안 맞음(경합으로 끝점 상태가 바뀌었을 수 있음)
    ContextState,
    /// 그 밖의 실패 완료 코드
    Fail(u8),
    /// 명령이 끝나지 않음(중단 시도 뒤에도)
    Timeout,
}

impl CmdResult {
    /// 완료 코드(성공이면 `Ok`)로.
    pub fn from_code(c: u8) -> Self {
        if c == code::SUCCESS {
            Self::Ok
        } else if c == code::CONTEXT_STATE {
            Self::ContextState
        } else {
            Self::Fail(c)
        }
    }
}

/// 끝점 하나를 복구하는 데 쓰는 컨트롤러 동작(슬롯·끝점·링은 구현이 안다).
pub trait EpCtl {
    /// 출력 문맥에서 읽은 끝점 상태. 읽을 수 없으면 [`EpState::Unknown`].
    fn ep_state(&mut self) -> EpState;
    /// Reset Endpoint(TSP=0): Halted → Stopped, 토글 0.
    fn reset_ep(&mut self) -> CmdResult;
    /// Stop Endpoint: Running → Stopped. 걸린 TD 에 대한 Stopped 전송 이벤트도 따라온다.
    fn stop_ep(&mut self) -> CmdResult;
    /// Set TR Dequeue Pointer(링의 다음 쓸 자리, 사이클)로 — Stopped/Error 에서만 유효.
    fn set_tr_dequeue(&mut self) -> CmdResult;
}

/// 끝점 복구(EDK2 `XhcRecoverHaltedEndpoint`·`XhcDequeueTrbFromEndpoint` 와 Haiku 의 상태 기반 선택).
/// 끝점 상태를 읽어 Halted 면 Reset, Running 이면 Stop(경합으로 Context State Error 가 나면 상태를 다시 읽어 한 번 더), 그 뒤 Set TR Dequeue.
/// 상태를 못 읽으면(`Unknown`) 예전처럼 Reset·Stop 을 둘 다 시도(안 맞는 쪽의 오류는 무시)한다. 성공하면 `true`.
pub fn recover_ep<C: EpCtl>(c: &mut C) -> bool {
    let mut st = c.ep_state();
    if st == EpState::Unknown {
        let _ = c.reset_ep();
        let _ = c.stop_ep();
        return c.set_tr_dequeue() == CmdResult::Ok;
    }
    for _ in 0..3 {
        match st {
            EpState::Halted => match c.reset_ep() {
                CmdResult::Ok => st = EpState::Stopped,
                CmdResult::ContextState => st = c.ep_state(),
                _ => return false,
            },
            EpState::Running => match c.stop_ep() {
                CmdResult::Ok => st = EpState::Stopped,
                CmdResult::ContextState => st = c.ep_state(),
                _ => return false,
            },
            EpState::Stopped | EpState::Error => break,
            EpState::Disabled | EpState::Unknown => return false,
        }
    }
    matches!(st, EpState::Stopped | EpState::Error) && c.set_tr_dequeue() == CmdResult::Ok
}

/// 명령 링 중단에 쓰는 컨트롤러 동작.
pub trait AbortCtl {
    /// CRCR 에 CA(비트 2)만 쓴다(RW1S — 읽기·수정·쓰기 금지).
    fn request_abort(&mut self);
    /// CRCR.CRR(비트 3) — 명령 링이 돌고 있나.
    fn crr_active(&mut self) -> bool;
    fn pause_us(&mut self, us: u64);
    /// 이벤트 링을 비운다(Command Aborted 25 → Command Ring Stopped 24 등. 전송 알림은 보관).
    fn drain_events(&mut self);
    /// 명령 링을 처음 상태로 되돌리고 CRCR 에 새로 쓴다(걸린 명령은 이미 버려졌다).
    fn restart_ring(&mut self);
}

/// 걸린 명령을 중단한다(사양 §4.6.1.2). 성공(링을 다시 쓸 수 있음)이면 `true`, CRR 이 `limit_us` 안에 안 내려가면 `false`(컨트롤러 리셋이 필요).
pub fn abort_command<A: AbortCtl>(a: &mut A, limit_us: u64) -> bool {
    a.request_abort();
    let mut waited = 0;
    while a.crr_active() {
        if waited >= limit_us {
            return false;
        }
        a.pause_us(50);
        waited += 50;
    }
    a.drain_events();
    a.restart_ring();
    true
}

/// PORTSC.PLS 값(xHCI §5.4.8).
pub mod pls {
    pub const U0: u8 = 0;
    pub const DISABLED: u8 = 4;
    pub const RX_DETECT: u8 = 5;
    pub const INACTIVE: u8 = 6;
    pub const POLLING: u8 = 7;
    pub const RECOVERY: u8 = 8;
    pub const HOT_RESET: u8 = 9;
    pub const COMPLIANCE: u8 = 10;
}

/// PORTSC 에서 PLS(비트 8:5).
pub fn portsc_pls(sc: u32) -> u8 {
    ((sc >> 5) & 0xf) as u8
}

/// 루트 포트 하나를 열거하는 동안 이어서 기억하는 것.
#[derive(Debug, Clone, Copy, Default)]
pub struct PortTrack {
    /// 연결이 처음 보인 때(µs). 끊기면 다시 처음부터
    first_ccs_us: Option<u64>,
    resets: u8,
    warm: u8,
    rxdet: u8,
}

/// 포트에 대해 지금 할 일.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortVerdict {
    /// 연결 안 됨(나중에 다시 볼 수는 있음)
    Absent,
    /// 아직 안 정해졌다 — 리셋 중, 디바운스 중, USB3 링크 훈련 중 (잠시 뒤 다시)
    Wait,
    /// 포트 리셋(PR=1)을 쓰고 끝나길 기다린다
    Reset,
    /// USB3 Warm Reset(WPR) — Inactive/Compliance 에 갇힌 포트
    WarmReset,
    /// USB3 Disabled 포트: PLS=RxDetect 를 쓴다(LWS 필요)
    SetRxDetect,
    /// 켜졌다 — 속도를 읽어 장치를 붙인다
    Ready,
    /// 리셋을 되풀이해도 안 켜진다 — 포기
    GaveUp,
}

/// 루트 포트 열거 판단. `sc` = 지금 PORTSC, `usb3` = 이 포트가 USB3 용인가, `now_us` = 열거 시작부터의 시간.
/// 리셋 중(PR=1)에는 PLS 값을 믿지 않는다(사양 §4.19.1.2.3: USB3 포트는 스스로 리셋을 낼 수 있음). 켜짐 판정은 PRC 가 아니라 **PED=1**.
pub fn judge(tr: &mut PortTrack, sc: u32, usb3: bool, now_us: u64) -> PortVerdict {
    if sc & (1 << 4) != 0 {
        return PortVerdict::Wait;
    }
    let (ccs, ped, p) = (sc & 1 != 0, sc & 2 != 0, portsc_pls(sc));
    if !ccs {
        tr.first_ccs_us = None;
        if usb3 {
            match p {
                pls::POLLING | pls::RECOVERY | pls::HOT_RESET => return PortVerdict::Wait,
                pls::INACTIVE | pls::COMPLIANCE if tr.warm < 2 => {
                    tr.warm += 1;
                    return PortVerdict::WarmReset;
                }
                pls::DISABLED if tr.rxdet < 2 => {
                    tr.rxdet += 1;
                    return PortVerdict::SetRxDetect;
                }
                _ => {}
            }
        }
        return PortVerdict::Absent;
    }
    let t0 = *tr.first_ccs_us.get_or_insert(now_us);
    let seen = now_us.saturating_sub(t0);
    if seen < PORT_DEBOUNCE_US {
        return PortVerdict::Wait;
    }
    if ped {
        return PortVerdict::Ready;
    }
    // CCS=1, PED=0: USB3 는 훈련이 끝나면 스스로 켜진다(잠시 기다림). 그래도 안 켜지면, USB2 는 처음부터 리셋이 필요하다.
    if usb3 && (matches!(p, pls::POLLING | pls::RECOVERY | pls::HOT_RESET) || seen < 500_000) {
        return PortVerdict::Wait;
    }
    if tr.resets < 2 {
        tr.resets += 1;
        PortVerdict::Reset
    } else {
        PortVerdict::GaveUp
    }
}

/// Supported Protocol 확장 능력(ID 2)의 dword0·dword2 에서 (주 버전, 처음 포트 번호(1부터), 포트 수).
pub fn parse_protocol(d0: u32, d2: u32) -> Option<(u8, u8, u8)> {
    if d0 & 0xff != 2 {
        return None;
    }
    Some(((d0 >> 24) as u8, (d2 & 0xff) as u8, ((d2 >> 8) & 0xff) as u8))
}

/// 포트 번호(1~255)별 USB3 여부.
#[derive(Debug, Clone, Copy, Default)]
pub struct PortMap {
    usb3: [u64; 4],
    /// Supported Protocol 을 하나라도 읽었나(없는 컨트롤러면 속도 값만 믿음)
    pub known: bool,
}

impl PortMap {
    /// Supported Protocol 하나를 반영한다. 주 버전 3 이상이면 USB3 포트들.
    pub fn add(&mut self, major: u8, first: u8, count: u8) {
        self.known = true;
        if major < 3 {
            return;
        }
        for p in first..first.saturating_add(count) {
            self.usb3[usize::from(p) / 64] |= 1 << (p % 64);
        }
    }

    pub fn is_usb3(&self, port: u8) -> bool {
        self.usb3[usize::from(port) / 64] & (1 << (port % 64)) != 0
    }
}

/// Soft Retry(Reset Endpoint TSP=1)를 써도 되는 컨트롤러인가 — Linux `NO_SOFT_RETRY`: AMD Promontory 43b9·43bb, ETRON EJ168·EJ188.
pub fn soft_retry_allowed(vendor: u16, device: u16) -> bool {
    !(vendor == 0x1022 && matches!(device, 0x43b9 | 0x43bb) || vendor == 0x1b6f && matches!(device, 0x7023 | 0x7052))
}

/// 인터럽트 IN 이 오류로 끝난 뒤 다시 걸기까지 쉬는 시간(µs): 연속 오류 `n`번째(1부터)에 10 ms · 2^(n-1), 최대 1 s.
pub fn error_backoff_us(n: u8) -> u64 {
    (10_000u64 << u32::from(n.saturating_sub(1)).min(7)).min(1_000_000)
}

/// Intel xHCI 의 USB2/USB3 포트를 EHCI 에서 xHCI 로 넘기는 레지스터를 써야 하나(Linux `usb_enable_intel_xhci_ports`): Intel 이고
/// Intel EHCI 가 같이 있고 Sony VAIO(서브시스템 104d:90a8)가 아닐 때. `subsys` = PCI 0x2C(하위 16비트 제조사, 상위 16비트 장치).
pub fn intel_port_switch_needed(vendor: u16, subsys: u32, has_intel_ehci: bool) -> bool {
    vendor == 0x8086 && has_intel_ehci && subsys != 0x90a8_104d
}

/// Intel 포트 전환 레지스터 위치(PCI 설정 공간): 읽는 쪽(능력) → 쓰는 쪽(켜기). 순서대로 (USB3PRM→USB3_PSSEN, USB2PRM→XUSB2PR).
pub const INTEL_PORT_SWITCH: [(u32, u32); 2] = [(0xDC, 0xD8), (0xD4, 0xD0)];

/// 전송을 기다리는 동안 루트 포트를 들여다보는 간격(µs)
pub const GONE_POLL_US: u64 = 10_000;
/// 연결이 이만큼 이어서 안 보이면 장치가 빠진 것으로 본다(µs). USB3 링크 복구 같은 잠깐의 끊김은 넘기려는 여유
pub const GONE_CONFIRM_US: u64 = 50_000;

/// PORTSC `sc` 가 "장치를 뽑아서 연결이 없는 포트" 의 모습인가 — 빠짐 판정의 **유일한** 기준(`GoneWatch::feed`·`still_gone` 이 같이 쓴다).
///
/// 진짜 뽑으면 CCS=0, PR=0, PLS=RxDetect(5) 가 된다 (xHCI §4.19.1 Disconnected 상태 — USB2·USB3 포트 모두 같다).
/// PLS 별 판정(xHCI §5.4.8 표):
/// - RxDetect(5): 빠짐 후보 (CCS=0 일 때만).
/// - Inactive(6)·Compliance(10)·TestMode(11)·Disabled(4)·U3(3)·Polling(7)·Recovery(8)·HotReset(9)·U0(0) 등 나머지: 빠짐으로 보지 않는다.
///   링크 오류(Inactive)·시험·Disabled 는 장치가 붙어 있는데 링크만 죽은 경우가 있어, 빠짐으로 확정하면 5 초 뒤 하던 포트 웜리셋
///   복구(`reset_recovery`)를 건너뛰게 된다. 놓치면 5 초 경로로 돌아갈 뿐이라 데이터에는 더 안전하다.
/// - 리셋 중(PR=1)이나 MMIO 읽기 실패(전부 1)도 빠짐이 아니다.
pub fn port_absent(sc: u32) -> bool {
    sc != u32::MAX && sc & 1 == 0 && sc & (1 << 4) == 0 && portsc_pls(sc) == pls::RX_DETECT
}

/// 전송을 기다리는 동안 그 장치가 달린 루트 포트에서 연결이 사라졌는지 지켜본다 (장치를 뽑으면 컨트롤러가 걸린 전송을
/// 끝내 주지 않는 일이 있어, 그냥 두면 전송 시간 한도(5 s)를 다 기다린다 — 2026-12-21 실기).
/// 판정은 [`port_absent`] 가 `GONE_CONFIRM_US` 이어서 참일 때만 확정이다.
/// 지켜보는 포트는 **루트 포트**다(허브 뒤 장치도 `d.port` 는 그 허브가 달린 루트 포트). 허브 뒤 장치만 뽑으면 루트 포트의
/// CCS 는 1 로 남아 이 감지는 일어나지 않고 기존 5 초 경로로 간다 (허브째 뽑으면 빠르게 잡힌다).
#[derive(Debug, Clone, Copy)]
pub struct GoneWatch {
    absent_since: Option<u64>,
    next_poll: u64,
}

impl GoneWatch {
    pub fn new(now_us: u64) -> Self {
        Self { absent_since: None, next_poll: now_us + GONE_POLL_US }
    }

    /// 지금 PORTSC 를 읽어 [`Self::feed`] 에 줄 때가 됐는가
    pub fn due(&self, now_us: u64) -> bool {
        now_us >= self.next_poll
    }

    /// PORTSC `sc` 를 보고 "빠졌다"가 **확정**이면 `true`. 읽기 실패(전부 1)는 판단하지 않는다.
    pub fn feed(&mut self, now_us: u64, sc: u32) -> bool {
        self.next_poll = now_us + GONE_POLL_US;
        if !port_absent(sc) {
            self.absent_since = None;
            return false;
        }
        let t0 = *self.absent_since.get_or_insert(now_us);
        now_us.saturating_sub(t0) >= GONE_CONFIRM_US
    }
}

/// 이미 빠진 것으로 알려진 포트에 새 전송을 걸지 않는다: `sc` 가 아직도 [`port_absent`] 이면 `true`(바로 실패시킨다).
/// 아니면 `false` — 호출 쪽이 "빠짐" 표시를 지우고 평소처럼 보낸다(다시 꽂았을 때 스스로 풀리게).
pub fn still_gone(sc: u32) -> bool {
    port_absent(sc)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 사양의 끝점 상태기계를 흉내 낸 가짜 컨트롤러: 명령이 상태에 안 맞으면 Context State Error.
    struct Fake {
        state: EpState,
        log: Vec<&'static str>,
        /// Stop 이 막 도착하기 직전에 끝점이 Halted 로 바뀐 경합(첫 Stop 만)
        race_to_halted: bool,
        fail_set_deq: bool,
        timeout_cmds: bool,
        unreadable: bool,
    }

    impl Fake {
        fn new(state: EpState) -> Self {
            Self { state, log: vec![], race_to_halted: false, fail_set_deq: false, timeout_cmds: false, unreadable: false }
        }
    }

    impl EpCtl for Fake {
        fn ep_state(&mut self) -> EpState {
            if self.unreadable { EpState::Unknown } else { self.state }
        }
        fn reset_ep(&mut self) -> CmdResult {
            self.log.push("reset");
            if self.timeout_cmds {
                return CmdResult::Timeout;
            }
            if self.state == EpState::Halted {
                self.state = EpState::Stopped;
                CmdResult::Ok
            } else {
                CmdResult::ContextState
            }
        }
        fn stop_ep(&mut self) -> CmdResult {
            self.log.push("stop");
            if self.timeout_cmds {
                return CmdResult::Timeout;
            }
            if self.race_to_halted {
                self.race_to_halted = false;
                self.state = EpState::Halted;
            }
            if self.state == EpState::Running {
                self.state = EpState::Stopped;
                CmdResult::Ok
            } else {
                CmdResult::ContextState
            }
        }
        fn set_tr_dequeue(&mut self) -> CmdResult {
            self.log.push("deq");
            if self.fail_set_deq {
                return CmdResult::Fail(5);
            }
            if matches!(self.state, EpState::Stopped | EpState::Error) { CmdResult::Ok } else { CmdResult::ContextState }
        }
    }

    #[test]
    fn ep_state_decodes_context_dword() {
        assert_eq!(EpState::from_ctx_dword0(0x0003_0002), EpState::Halted);
        assert_eq!(EpState::from_ctx_dword0(1), EpState::Running);
        assert_eq!(EpState::from_ctx_dword0(0xFFFF_FFF8), EpState::Disabled);
        assert_eq!(EpState::from_ctx_dword0(7), EpState::Unknown);
        assert_eq!(CmdResult::from_code(1), CmdResult::Ok);
        assert_eq!(CmdResult::from_code(19), CmdResult::ContextState);
        assert_eq!(CmdResult::from_code(4), CmdResult::Fail(4));
    }

    #[test]
    fn halted_endpoint_gets_reset_then_dequeue_only() {
        // STALL·Babble·Transaction Error 로 끝난 끝점(F1): Stop 은 보내지 않는다
        let mut f = Fake::new(EpState::Halted);
        assert!(recover_ep(&mut f));
        assert_eq!(f.log, ["reset", "deq"]);
        assert_eq!(f.state, EpState::Stopped);
    }

    #[test]
    fn running_endpoint_after_timeout_is_stopped_then_dequeue() {
        // 타임아웃(걸린 TD): Reset 은 보내지 않는다
        let mut f = Fake::new(EpState::Running);
        assert!(recover_ep(&mut f));
        assert_eq!(f.log, ["stop", "deq"]);
    }

    #[test]
    fn stop_racing_into_halt_falls_back_to_reset() {
        // Stop 이 도착하기 전에 끝점이 Halted 가 됨 → Context State Error → 상태를 다시 읽고 Reset (Haiku 1189-1215)
        let mut f = Fake::new(EpState::Running);
        f.race_to_halted = true;
        assert!(recover_ep(&mut f));
        assert_eq!(f.log, ["stop", "reset", "deq"]);
    }

    #[test]
    fn stopped_or_error_endpoint_only_needs_dequeue() {
        for s in [EpState::Stopped, EpState::Error] {
            let mut f = Fake::new(s);
            assert!(recover_ep(&mut f));
            assert_eq!(f.log, ["deq"]);
        }
    }

    #[test]
    fn disabled_endpoint_and_failures_are_reported() {
        let mut f = Fake::new(EpState::Disabled);
        assert!(!recover_ep(&mut f));
        assert!(f.log.is_empty());
        let mut f = Fake::new(EpState::Halted);
        f.fail_set_deq = true;
        assert!(!recover_ep(&mut f));
        let mut f = Fake::new(EpState::Running);
        f.timeout_cmds = true;
        assert!(!recover_ep(&mut f), "명령이 안 끝나면 실패로 알린다(위에서 컨트롤러를 포기)");
        assert_eq!(f.log, ["stop"], "실패한 뒤 더 밀어 넣지 않는다");
    }

    #[test]
    fn unreadable_state_tries_both_and_ignores_the_wrong_one() {
        let mut f = Fake::new(EpState::Halted);
        f.unreadable = true;
        assert!(recover_ep(&mut f));
        assert_eq!(f.log, ["reset", "stop", "deq"]);
        let mut f = Fake::new(EpState::Running);
        f.unreadable = true;
        assert!(recover_ep(&mut f));
        assert_eq!(f.log, ["reset", "stop", "deq"]);
    }

    struct FakeAbort {
        crr_polls_left: u32,
        calls: Vec<&'static str>,
    }

    impl AbortCtl for FakeAbort {
        fn request_abort(&mut self) {
            self.calls.push("ca");
        }
        fn crr_active(&mut self) -> bool {
            if self.crr_polls_left > 0 {
                self.crr_polls_left -= 1;
                true
            } else {
                false
            }
        }
        fn pause_us(&mut self, _us: u64) {}
        fn drain_events(&mut self) {
            self.calls.push("drain");
        }
        fn restart_ring(&mut self) {
            self.calls.push("restart");
        }
    }

    #[test]
    fn abort_waits_for_crr_then_drains_and_restarts() {
        let mut a = FakeAbort { crr_polls_left: 3, calls: vec![] };
        assert!(abort_command(&mut a, ABORT_CRR_US));
        assert_eq!(a.calls, ["ca", "drain", "restart"]);
    }

    #[test]
    fn abort_gives_up_when_crr_never_clears() {
        let mut a = FakeAbort { crr_polls_left: u32::MAX, calls: vec![] };
        assert!(!abort_command(&mut a, 1_000));
        assert_eq!(a.calls, ["ca"], "CRR 이 안 내려가면 링을 건드리지 않고 컨트롤러 리셋으로");
    }

    const CCS: u32 = 1;
    const PED: u32 = 2;
    const PR: u32 = 1 << 4;
    fn pls_bits(p: u8) -> u32 {
        u32::from(p) << 5
    }

    #[test]
    fn usb2_port_is_debounced_then_reset_then_ready() {
        let mut t = PortTrack::default();
        assert_eq!(judge(&mut t, 0, false, 0), PortVerdict::Absent);
        let sc = CCS | pls_bits(pls::U0);
        assert_eq!(judge(&mut t, sc, false, 10_000), PortVerdict::Wait, "처음 보인 순간엔 바로 훑지 않는다");
        assert_eq!(judge(&mut t, sc, false, 109_999), PortVerdict::Wait);
        assert_eq!(judge(&mut t, sc, false, 110_000), PortVerdict::Reset);
        assert_eq!(judge(&mut t, sc | PR, false, 120_000), PortVerdict::Wait, "리셋 중엔 기다림");
        assert_eq!(judge(&mut t, sc | PED, false, 200_000), PortVerdict::Ready);
    }

    #[test]
    fn debounce_restarts_when_connection_bounces() {
        let mut t = PortTrack::default();
        let sc = CCS;
        assert_eq!(judge(&mut t, sc, false, 0), PortVerdict::Wait);
        assert_eq!(judge(&mut t, 0, false, 90_000), PortVerdict::Absent, "끊김");
        assert_eq!(judge(&mut t, sc, false, 100_000), PortVerdict::Wait, "다시 붙으면 처음부터 100 ms");
        assert_eq!(judge(&mut t, sc, false, 199_999), PortVerdict::Wait);
        assert_eq!(judge(&mut t, sc, false, 200_000), PortVerdict::Reset);
    }

    #[test]
    fn reset_that_does_not_enable_is_retried_then_given_up() {
        let mut t = PortTrack::default();
        let sc = CCS;
        let _ = judge(&mut t, sc, false, 0);
        assert_eq!(judge(&mut t, sc, false, 100_000), PortVerdict::Reset);
        assert_eq!(judge(&mut t, sc, false, 200_000), PortVerdict::Reset);
        assert_eq!(judge(&mut t, sc, false, 300_000), PortVerdict::GaveUp);
    }

    #[test]
    fn usb3_port_waits_for_link_training_even_without_ccs() {
        let mut t = PortTrack::default();
        for p in [pls::POLLING, pls::RECOVERY, pls::HOT_RESET] {
            assert_eq!(judge(&mut t, pls_bits(p), true, 50_000), PortVerdict::Wait, "훈련 중 CCS=0 은 없는 게 아니다(PLS {p})");
        }
        assert_eq!(judge(&mut t, pls_bits(pls::RX_DETECT), true, 50_000), PortVerdict::Absent, "RxDetect = 아무것도 안 붙음");
        // USB2 포트의 같은 PLS 값은 훈련이 아니다
        assert_eq!(judge(&mut PortTrack::default(), pls_bits(pls::POLLING), false, 0), PortVerdict::Absent);
    }

    #[test]
    fn usb3_port_enables_by_itself_after_training() {
        let mut t = PortTrack::default();
        let sc = CCS | pls_bits(pls::POLLING);
        assert_eq!(judge(&mut t, sc, true, 0), PortVerdict::Wait);
        assert_eq!(judge(&mut t, sc, true, 150_000), PortVerdict::Wait, "훈련 중이면 리셋하지 않는다");
        assert_eq!(judge(&mut t, CCS | PED | pls_bits(pls::U0), true, 200_000), PortVerdict::Ready, "PED=1 이면 켜진 것");
        // 훈련이 끝났는데도 PED=0 이 오래 가면 그때 리셋
        let mut t = PortTrack::default();
        let idle = CCS | pls_bits(pls::U0);
        let _ = judge(&mut t, idle, true, 0);
        assert_eq!(judge(&mut t, idle, true, 400_000), PortVerdict::Wait);
        assert_eq!(judge(&mut t, idle, true, 600_000), PortVerdict::Reset);
    }

    #[test]
    fn stuck_usb3_port_gets_warm_reset_then_rx_detect() {
        let mut t = PortTrack::default();
        assert_eq!(judge(&mut t, pls_bits(pls::INACTIVE), true, 0), PortVerdict::WarmReset);
        assert_eq!(judge(&mut t, pls_bits(pls::COMPLIANCE), true, 0), PortVerdict::WarmReset);
        assert_eq!(judge(&mut t, pls_bits(pls::INACTIVE), true, 0), PortVerdict::Absent, "두 번까지만");
        assert_eq!(judge(&mut t, pls_bits(pls::DISABLED), true, 0), PortVerdict::SetRxDetect);
        // USB2 포트는 Warm Reset 대상이 아님
        assert_eq!(judge(&mut PortTrack::default(), pls_bits(pls::INACTIVE), false, 0), PortVerdict::Absent);
    }

    #[test]
    fn protocol_capability_marks_usb3_ports() {
        // USB 2.0: 포트 1~4, USB 3.0: 포트 5~6 (Intel 흔한 배치)
        assert_eq!(parse_protocol(0x0200_0402, 0x0000_0401), Some((2, 1, 4)));
        assert_eq!(parse_protocol(0x0300_0002, 0x0000_0205), Some((3, 5, 2)));
        assert_eq!(parse_protocol(0x0000_0001, 0), None, "다른 능력 ID");
        let mut m = PortMap::default();
        assert!(!m.known);
        m.add(2, 1, 4);
        m.add(3, 5, 2);
        m.add(3, 200, 3);
        assert!(m.known);
        assert!([1, 2, 3, 4, 7, 199, 203].iter().all(|&p| !m.is_usb3(p)));
        assert!([5, 6, 200, 201, 202].iter().all(|&p| m.is_usb3(p)));
    }

    #[test]
    fn controller_exceptions() {
        assert!(soft_retry_allowed(0x8086, 0x9d2f));
        assert!(!soft_retry_allowed(0x1022, 0x43bb) && !soft_retry_allowed(0x1022, 0x43b9) && !soft_retry_allowed(0x1b6f, 0x7023));
        assert!(soft_retry_allowed(0x1022, 0x1639), "Renoir 는 허용");
        assert!(intel_port_switch_needed(0x8086, 0x1234_8086, true));
        assert!(!intel_port_switch_needed(0x8086, 0x1234_8086, false), "EHCI 가 없으면 전환 없음");
        assert!(!intel_port_switch_needed(0x8086, 0x90a8_104d, true), "Sony VAIO 제외");
        assert!(!intel_port_switch_needed(0x1022, 0, true));
        assert_eq!(INTEL_PORT_SWITCH, [(0xDC, 0xD8), (0xD4, 0xD0)]);
        assert_eq!([error_backoff_us(1), error_backoff_us(2), error_backoff_us(3)], [10_000, 20_000, 40_000]);
        assert_eq!((error_backoff_us(8), error_backoff_us(200)), (1_000_000, 1_000_000));
    }

    /// 전송 기다림을 흉내 낸다: `unplug_at` 에 포트 연결이 사라지고(전송은 끝나지 않음), 빠짐이 확정된 때(µs)를 돌려준다. 한도까지 못 찾으면 `None`.
    fn wait_until_gone(unplug_at: u64, sc_after: u32, limit: u64) -> Option<u64> {
        let mut w = GoneWatch::new(0);
        let mut now = 0u64;
        while now < limit {
            now += 1_000; // 이벤트 기다림 1 ms
            if w.due(now) {
                let sc = if now < unplug_at { 0x203 } else { sc_after };
                if w.feed(now, sc) {
                    return Some(now);
                }
            }
        }
        None
    }

    #[test]
    fn 뽑으면_수십_ms_안에_빠짐을_알아챈다() {
        // 연결(CCS=1)이 1 s 에 사라진다 → 5 s 한도를 기다리지 않고 100 ms 안에 확정
        let t = wait_until_gone(1_000_000, 0x2A0, TRANSFER_TIMEOUT_US).expect("빠짐 확정");
        assert!(t >= 1_000_000 + GONE_CONFIRM_US && t <= 1_000_000 + GONE_CONFIRM_US + 2 * GONE_POLL_US, "t={t}");
    }

    #[test]
    fn 꽂혀_있으면_끝까지_빠짐이_아니다() {
        assert_eq!(wait_until_gone(u64::MAX, 0x203, TRANSFER_TIMEOUT_US), None);
    }

    /// PLS·CCS·PR 조합별 판정 표: (PORTSC, 빠짐인가, 설명)
    #[test]
    fn 상태별_빠짐_판정_표() {
        let sc = |pls: u32, ccs: u32, pr: u32| (pls << 5) | ccs | (pr << 4) | 0x200;
        let table: [(u32, bool, &str); 14] = [
            (sc(pls::RX_DETECT as u32, 0, 0), true, "CCS=0 RxDetect = 진짜 뽑음"),
            (sc(pls::RX_DETECT as u32, 1, 0), false, "연결 있음"),
            (sc(pls::INACTIVE as u32, 0, 0), false, "Inactive 링크 오류 → 5초·웜리셋 복구 경로"),
            (sc(pls::COMPLIANCE as u32, 0, 0), false, "Compliance"),
            (sc(11, 0, 0), false, "TestMode"),
            (sc(pls::DISABLED as u32, 0, 0), false, "Disabled"),
            (sc(3, 0, 0), false, "U3"),
            (sc(pls::U0 as u32, 0, 0), false, "U0 인데 CCS=0 (모순) → 판단 안 함"),
            (sc(pls::POLLING as u32, 0, 0), false, "Polling 훈련"),
            (sc(pls::RECOVERY as u32, 0, 0), false, "Recovery"),
            (sc(pls::HOT_RESET as u32, 0, 0), false, "HotReset"),
            (sc(pls::RX_DETECT as u32, 0, 1), false, "리셋 중(PR)"),
            (u32::MAX, false, "MMIO 읽기 실패"),
            (sc(pls::U0 as u32, 1, 0), false, "정상 연결"),
        ];
        for (v, gone, why) in table {
            assert_eq!(port_absent(v), gone, "{why} sc={v:X}");
            assert_eq!(still_gone(v), gone, "still_gone 어긋남: {why}");
            let mut w = GoneWatch::new(0);
            w.feed(10_000, v);
            assert_eq!(w.feed(10_000 + GONE_CONFIRM_US, v), gone, "feed 어긋남: {why}");
        }
    }

    #[test]
    fn 리셋_중_훈련_중_링크_오류_읽기_실패는_끝까지_빠짐이_아니다() {
        for sc in [0x0000_0010u32, 7 << 5, 8 << 5, 9 << 5, 6 << 5, 10 << 5, 4 << 5, u32::MAX] {
            assert_eq!(wait_until_gone(0, sc, TRANSFER_TIMEOUT_US), None, "sc={sc:X}");
            assert!(!still_gone(sc), "sc={sc:X}");
        }
    }

    #[test]
    fn 잠깐_끊겼다_돌아오면_빠짐이_아니다() {
        let mut w = GoneWatch::new(0);
        assert!(!w.feed(10_000, 0x2A0)); // 안 보임 시작
        assert!(!w.feed(40_000, 0x2A0)); // 30 ms — 아직
        assert!(!w.feed(50_000, 0x203)); // 돌아옴 → 처음부터
        assert!(!w.feed(60_000, 0x2A0));
        assert!(!w.feed(100_000, 0x2A0)); // 40 ms
        assert!(w.feed(110_000, 0x2A0)); // 50 ms 이어서 안 보임
    }

    #[test]
    fn 빠진_포트에는_새_전송을_바로_거절하고_다시_꽂으면_풀린다() {
        assert!(still_gone(0x2A0)); // 연결 없음(RxDetect) → 거절
        assert!(!still_gone(0x203)); // 다시 꽂힘 → 표시를 지우고 보낸다
    }
}
