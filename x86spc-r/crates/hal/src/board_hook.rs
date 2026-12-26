// made in Kim.T.W. 수정일 : 2026-12-23
//! 기종 특수 처리(BOARD 블록)와 내장 처리 사이의 연결부 — 순수 코드라 PC(호스트)에서 시험한다.
//!
//! 규칙: "블록에 먼저 묻고, 블록이 없거나 못 하면 지금의 내장 처리". 내장 처리는 이 파일의 순수 함수([`off_sequence`]·[`heat_next`])로 옮겨 두었고
//! `uefi.rs` 가 그것을 부른다(순서·값은 옛 코드와 같다 — `tests` 가 포트 쓰기 순서를 못 박는다).
//! 블록은 부팅 때 `shell` 이 고르고 [`BoardHooks`] 표로 알려 준다. 안 알리면(블록 없음) 모든 것이 옛날과 똑같다.
//!
//! 블록을 부르는 자리는 **끝내기(`power_off`)·1 초 열 확인(`heat_guard`)·무선 켜기** 셋뿐이다. 모든 코어의 쉬는 길(`cap_apply`)·프레임 고리는 부르지 않는다.
use core::sync::atomic::{AtomicPtr, Ordering};

/// 직접 끄기에 쓸 ACPI 값 (FADT 와 DSDT `_S5_` 에서 모은 것)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffInfo {
    pub smi: u16,
    pub enable: u8,
    pub evt: [u16; 2],
    pub evt_len: u8,
    pub cnt: [u16; 2],
    pub gpe: [u16; 2],
    pub gpe_len: [u8; 2],
    pub slp: (u8, u8),
}

/// 포트 입출력 + 기다림 (실기는 x86 포트·펌웨어 Stall, 시험은 기록하는 가짜)
pub trait PortIo {
    fn inw(&mut self, port: u16) -> u16;
    fn outw(&mut self, port: u16, v: u16);
    fn outb(&mut self, port: u16, v: u8);
    fn stall_us(&mut self, us: u32);
}

/// 내장 직접 끄기가 마지막에 기다리는 시간 (펌웨어 끄기로 가기 전)
pub const BUILTIN_WAIT_US: u32 = 2_000_000;

/// 직접 끄는 순서 (옛 `uefi::acpi_off` 와 같다): ACPI 켜기 → 깨우기 신호(PM1·GPE) 끄고 지우기 → SLP_TYP|SLP_EN → `wait_us` 기다림.
pub fn off_sequence(io: &mut dyn PortIo, a: &OffInfo, wait_us: u32) {
    if io.inw(a.cnt[0]) & 1 == 0 && a.smi != 0 && a.enable != 0 {
        io.outb(a.smi, a.enable);
        for _ in 0..300 {
            if io.inw(a.cnt[0]) & 1 != 0 {
                break;
            }
            io.stall_us(10_000);
        }
    }
    // 켜져 있는 깨우기 신호가 있으면 꺼지자마자 다시 켜진다
    for &e in a.evt.iter().filter(|&&p| p != 0 && a.evt_len >= 4) {
        io.outw(e + u16::from(a.evt_len / 2), 0);
        io.outw(e, 0xFFFF);
    }
    for (&g, &n) in a.gpe.iter().zip(&a.gpe_len).filter(|&(&g, &n)| g != 0 && n >= 2) {
        for i in 0..u16::from(n / 2) {
            io.outb(g + u16::from(n / 2) + i, 0);
            io.outb(g + i, 0xFF);
        }
    }
    for (&c, typ) in a.cnt.iter().zip([a.slp.0, a.slp.1]).filter(|&(&c, _)| c != 0) {
        let v = (io.inw(c) & !(7 << 10) & !(1 << 13)) | (u16::from(typ) << 10);
        io.outw(c, v);
        io.outw(c, v | (1 << 13));
    }
    io.stall_us(wait_us);
}

/// 열 막기 문턱 (옛 `heat_guard` 상수): 65℃ 이상 -4, 55℃ 이상 -2, 48℃ 아래 +1
pub const HEAT_HI_C: i32 = 65;
pub const HEAT_MID_C: i32 = 55;
pub const HEAT_LO_C: i32 = 48;
/// 상한의 바닥: 소리(음원 합성)가 밀리지 않게 2.0 GHz 아래로는 내리지 않는다
pub const CAP_FLOOR: u32 = 20;

/// 내장 열 막기 한 걸음: 지금 상한 `now` 에서 다음 상한 (`CAP_FLOOR..=top`)
pub fn heat_next(temp: i32, now: u32, top: u32) -> u32 {
    if temp >= HEAT_HI_C {
        now.saturating_sub(4)
    } else if temp >= HEAT_MID_C {
        now.saturating_sub(2)
    } else if temp < HEAT_LO_C {
        now + 1
    } else {
        now
    }
    .clamp(CAP_FLOOR, top)
}

/// 펌웨어가 기본 속도보다 낮은 배수에 묶어 둔 CPU 를 풀 때의 한 걸음 (`stock` = 펌웨어가 준 배수, `top` = 터보 최고).
/// 65℃ 까지 +2 씩 올리고, 72℃ 부터 -2, 80℃ 부터 -4. 펌웨어가 준 값 아래로는 안 내림
pub fn boost_next(temp: i32, now: u32, stock: u32, top: u32) -> u32 {
    let n = match temp {
        80.. => now.saturating_sub(4),
        72.. => now.saturating_sub(2),
        66.. => now,
        _ => now + 2,
    };
    n.min(top).max(stock)
}

/// 풀어 줄 CPU 인가: 지금 배수(`status`)와 펌웨어가 정한 배수(`ctl`)가 모두 기본 배수(`base`)보다 낮고, 최고 배수가 기본 이상
pub fn boost_wanted(status: u32, ctl: u32, base: u32, top: u32) -> bool {
    (8..base).contains(&status) && (8..base).contains(&ctl) && base <= top && top <= 80
}

/// 블록이 끝내기에서 한 일
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookOff {
    /// 순서를 끝까지 했다 (돌아왔다면 안 꺼진 것 → 내장 순서는 건너뛰고 펌웨어 끄기로)
    Done,
    /// 이 PC 일이 아니거나 실패 → 내장 순서로
    NotMine,
}

/// 끝내기 함수: `(직접 끄기 값, 기다릴 ms)`
pub type PowerOffFn = fn(&OffInfo, u32) -> HookOff;
/// 열 확인 함수: `(온도, 지금 상한, 최고 배수, 바닥)` → 새 상한 (None = 코어 기본)
pub type ThermalFn = fn(i32, u32, u32, u32) -> Option<u32>;

/// 부팅 때 고른 BOARD 블록을 코어에 알리는 표. 함수는 평범한 Rust 함수 (블록 호출·값 확인은 `shell` 쪽 연결부가 한다)
#[derive(Clone, Copy)]
pub struct BoardHooks {
    /// 블록 계획의 끄기 방식: 0 = 블록이 정하지 않음 (내장 표가 정함), 그 밖 = 직접 끄기 길
    pub off_mode: u32,
    /// 직접 끄고 기다릴 ms (0 = 기본 2000, 최대 10000)
    pub off_wait_ms: u32,
    /// 끝내기: 블록에게 직접 끄기를 시킨다
    pub power_off: Option<PowerOffFn>,
    /// 열 확인: `(온도, 지금 상한, 최고 배수, 바닥)` → 새 상한 (None = 코어 기본)
    pub thermal: Option<ThermalFn>,
    /// 무선 스위치: 0 = 읽기, 1 = 켜기 → 켜져 있음 1·꺼짐 0·모름 음수
    pub wifi_switch: Option<fn(u32) -> i32>,
}

static HOOKS: AtomicPtr<BoardHooks> = AtomicPtr::new(core::ptr::null_mut());

/// 고른 블록을 알린다 (부팅 때 메인 코어, 프로그램 끝까지 산다)
pub fn set_hooks(h: &'static BoardHooks) {
    HOOKS.store(core::ptr::from_ref(h).cast_mut(), Ordering::Release);
}

/// 알린 블록을 잊는다 (시험·되돌리기용)
pub fn clear_hooks() {
    HOOKS.store(core::ptr::null_mut(), Ordering::Release);
}

fn hooks() -> Option<&'static BoardHooks> {
    let p = HOOKS.load(Ordering::Acquire);
    // SAFETY: `set_hooks` 가 넣은 `&'static BoardHooks` 이거나 널
    unsafe { p.as_ref() }
}

/// 직접 끄는 PC 인가: 블록이 그렇다고 했거나, 내장 표(`builtin`: LG 1854·Lenovo 17AA)가 그렇다고 하면 참.
/// 블록은 더하기만 한다 — 내장 표를 뺄 수는 없다 (실기에서 증명되기 전까지 내장은 같은 판의 대비책).
pub fn direct_off_wanted(builtin: bool) -> bool {
    builtin || hooks().is_some_and(|h| h.off_mode != 0)
}

/// 블록에게 직접 끄기를 시킨다. 블록이 순서를 했으면 `true` (그러면 내장 순서는 건너뛴다).
pub fn run_block_off(a: &OffInfo) -> bool {
    let Some(h) = hooks() else { return false };
    let Some(f) = h.power_off else { return false };
    let ms = if h.off_wait_ms == 0 { BUILTIN_WAIT_US / 1000 } else { h.off_wait_ms.min(10_000) };
    f(a, ms) == HookOff::Done
}

/// 열 확인 한 걸음: 블록이 값을 주면 확인(`CAP_FLOOR..=top`, 한 걸음에 ±4 이내)해서 쓰고, 아니면 내장 [`heat_next`].
pub fn next_cap(temp: i32, now: u32, top: u32) -> u32 {
    if let Some(f) = hooks().and_then(|h| h.thermal)
        && let Some(n) = f(temp, now, top, CAP_FLOOR)
        && (CAP_FLOOR..=top).contains(&n)
        && n.abs_diff(now) <= 4
    {
        return n;
    }
    heat_next(temp, now, top)
}

/// 무선 스위치를 블록으로 켠다. `Some(true)` = 켜져 확인됨, `Some(false)` = 블록이 해 봤지만 못 켬 (내장 방법을 또 돌리지 않는다 — 같은 EC 를 두 번 기다리지 않게),
/// `None` = 블록이 없거나 할 수 없음 (내장 방법이 그대로 한다)
pub fn wifi_switch_on() -> Option<bool> {
    let f = hooks()?.wifi_switch?;
    match f(1) {
        1 => Some(true),
        0 => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[test]
    fn boost_goes_up_when_cool_and_never_below_the_firmware_value() {
        assert!(boost_wanted(24, 24, 27, 35), "아이디어패드 실측");
        assert!(!boost_wanted(45, 8, 14, 45), "이미 빠르게 도는 CPU (그램)");
        assert!(!boost_wanted(24, 0, 27, 35) && !boost_wanted(24, 24, 27, 0));
        let mut c = 24;
        for _ in 0..10 {
            c = boost_next(47, c, 24, 35);
        }
        assert_eq!(c, 35);
        assert_eq!(boost_next(68, 35, 24, 35), 35);
        assert_eq!(boost_next(73, 35, 24, 35), 33);
        for _ in 0..10 {
            c = boost_next(85, c, 24, 35);
        }
        assert_eq!(c, 24);
    }

    #[derive(Default)]
    pub struct Rec {
        pub log: Vec<String>,
        /// PM1 제어(cnt0) 의 SCI_EN 이 켜져 있나 (꺼져 있으면 SMI 로 켜짐)
        pub sci_en: bool,
        pub cnt: [u16; 2],
    }
    impl PortIo for Rec {
        fn inw(&mut self, port: u16) -> u16 {
            self.log.push(format!("inw {port:#x}"));
            if port == self.cnt[0] { u16::from(self.sci_en) } else { 0 }
        }
        fn outw(&mut self, port: u16, v: u16) {
            self.log.push(format!("outw {port:#x} {v:#x}"));
        }
        fn outb(&mut self, port: u16, v: u8) {
            self.log.push(format!("outb {port:#x} {v:#x}"));
            if port == 0xB2 && v == 0xA0 {
                self.sci_en = true;
            }
        }
        fn stall_us(&mut self, us: u32) {
            self.log.push(format!("stall {us}"));
        }
    }

    /// 2번 PC 실측 값 (evt 0x1800, cnt 0x1804, gpe 0x1880 길이 32, slp (7,0), SMI 0xB2 / 켜기 0xA0)
    pub fn pc2() -> OffInfo {
        OffInfo { smi: 0xB2, enable: 0xA0, evt: [0x1800, 0], evt_len: 4, cnt: [0x1804, 0], gpe: [0x1880, 0], gpe_len: [32, 0], slp: (7, 0) }
    }

    #[test]
    fn off_sequence_is_frozen_for_pc2() {
        let a = pc2();
        // 켜기 신호(SCI_EN)가 꺼져 있다가 SMI 로 켜지는 경우
        let mut r = Rec { cnt: a.cnt, ..Default::default() };
        off_sequence(&mut r, &a, BUILTIN_WAIT_US);
        let mut want: Vec<String> = ["inw 0x1804", "outb 0xb2 0xa0", "inw 0x1804", "outw 0x1802 0x0", "outw 0x1800 0xffff"].map(String::from).to_vec();
        for i in 0..16u16 {
            want.push(format!("outb {:#x} 0x0", 0x1890 + i));
            want.push(format!("outb {:#x} 0xff", 0x1880 + i));
        }
        // SCI_EN(비트 0)는 남고 SLP_TYP 7 = 0x1C00, SLP_EN = 0x2000
        want.extend(["inw 0x1804", "outw 0x1804 0x1c01", "outw 0x1804 0x3c01", "stall 2000000"].map(String::from));
        assert_eq!(r.log, want);
        // 이미 켜져 있으면 SMI 줄이 없다
        let mut r = Rec { cnt: a.cnt, sci_en: true, ..Default::default() };
        off_sequence(&mut r, &a, 500_000);
        assert_eq!(r.log[0], "inw 0x1804");
        assert_eq!(r.log[1], "outw 0x1802 0x0");
        assert_eq!(r.log.last().map(String::as_str), Some("stall 500000"));
    }

    #[test]
    fn heat_next_matches_old_rules() {
        assert_eq!(heat_next(70, 45, 45), 41);
        assert_eq!(heat_next(65, 30, 45), 26);
        assert_eq!(heat_next(60, 30, 45), 28);
        assert_eq!(heat_next(55, 30, 45), 28);
        assert_eq!(heat_next(50, 30, 45), 30);
        assert_eq!(heat_next(47, 30, 45), 31);
        assert_eq!(heat_next(47, 45, 45), 45, "최고를 넘지 않음");
        assert_eq!(heat_next(90, 22, 45), CAP_FLOOR, "바닥");
    }

    static LG_LIKE: BoardHooks = BoardHooks { off_mode: 1, off_wait_ms: 0, power_off: None, thermal: Some(|t, n, top, _| Some(heat_next(t, n, top))), wifi_switch: None };
    static BAD_THERMAL: BoardHooks = BoardHooks { off_mode: 0, off_wait_ms: 0, power_off: None, thermal: Some(|_, _, _, _| Some(5)), wifi_switch: Some(|op| if op == 1 { 1 } else { 0 }) };
    static JUMPY: BoardHooks = BoardHooks { off_mode: 0, off_wait_ms: 0, power_off: None, thermal: Some(|_, n, _, _| Some(n + 9)), wifi_switch: None };

    // 전역 표를 쓰는 시험은 한 시험 안에 모아 순서대로 돈다 (시험끼리 겹치지 않게)
    #[test]
    fn hooks_ask_block_first_else_builtin() {
        clear_hooks();
        assert!(!direct_off_wanted(false));
        assert!(direct_off_wanted(true));
        assert!(!run_block_off(&pc2()));
        assert_eq!(next_cap(70, 45, 45), 41);
        assert_eq!(wifi_switch_on(), None);

        set_hooks(&LG_LIKE);
        assert!(direct_off_wanted(false), "블록이 직접 끄기를 더함");
        assert!(!run_block_off(&pc2()), "power_off 가 없으면 내장 순서");
        assert_eq!(next_cap(70, 45, 45), 41);

        set_hooks(&BAD_THERMAL);
        assert!(!direct_off_wanted(false), "off_mode 0 이면 내장 표가 그대로 정함");
        assert_eq!(next_cap(70, 45, 45), 41, "바닥 아래 값은 버리고 내장");
        assert_eq!(wifi_switch_on(), Some(true));

        set_hooks(&JUMPY);
        assert_eq!(next_cap(50, 30, 45), 30, "한 걸음 4 넘는 값은 버리고 내장");
        clear_hooks();
    }
}
