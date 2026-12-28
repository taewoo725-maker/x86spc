// made in Kim.T.W. 수정일 : 2026-12-19
//! 소리(SOUND)·기종(BOARD) 블록을 부팅 때 고르고 올려 `hal` 의 갈고리에 거는 곳 (메인 코어, `BootVol` — USB 를 넘겨받기 전).
//!
//! 모든 길이 같은 약속을 지킨다: 블록 폴더가 없거나 안 맞거나 켜기에 실패하면 **같은 부팅에서 붙박이 코드**가 그대로 맡는다.
//! 블록 파일은 부팅 때 한 번만 읽는다 (소리·기종 블록은 자료 파일이 없어 작다). 소리 길·MSX 프레임 고리는 블록을 읽지도 부르지도 않는다.

#![allow(unsafe_code)] // 남는 unsafe: 남의 기계어(.DRV)를 부르는 일·부팅 때 한 번 놓은 자리를 다시 빌리는 일 — 지문 잠금·종류·표 확인을 거친 파일만 여기에 온다

use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};

use drvabi::board::{BoardFacts, OffInfo, PLAN_THERMAL, PLAN_WIFI_SWITCH, ThermIn};
use drvabi::{CLASS_BOARD, CLASS_SOUND};
use drvmgr::board::{self as dboard, BoardBlock, BoardIo, HostSlot, PowerOff, Probe};
use drvmgr::ini::{BlockIni, Name};
use drvmgr::sound::{SET_MAX, SoundBlock, SoundSet, TryGuard};
use drvmgr::usbsound::{UsbMatch, UsbSoundBlock, UsbSoundSet};
use hal::BspToken;
use hal::board_hook::{self, BoardHooks, HookOff};

use super::blocks::{self, Guard, TSC_HZ};
use crate::bootlog;
use crate::bootvol::BootVol;

/// 한 번에 점수 매길 BOARD 폴더 수
const MAX_BOARD: usize = 8;
/// (점수, 폴더 번호, BLOCK.INI 글·해석)
type Scored = (u32, usize, Option<(&'static [u8], BlockIni)>);

macro_rules! note {
    ($($a:tt)*) => { bootlog::diag_note(format_args!($($a)*)) };
}

/// 부팅 때 한 번: 소리·기종 블록 (기종을 바꿔 다시 켜도 처음 고른 것을 그대로 쓴다)
pub fn boot_blocks(t: &BspToken, v: &BootVol, tsc_hz: u64) {
    if blocks::DONE.swap(true, Ordering::AcqRel) {
        return;
    }
    TSC_HZ.store(tsc_hz, Ordering::Relaxed);
    bootlog::diag_stage("drv.board");
    board_block(t, v);
    bootlog::diag_stage("drv.sound");
    sound_block(t, v);
    usb_sound_blocks(t, v);
    bootlog::diag_stage("drv.done");
}

// ---------------------------------------------------------------- SOUND
/// 블록을 올리거나 켜는 동안 펌웨어 감시 타이머 (돌아오지 못하면 PC 가 다시 시작 → 다음 부팅이 "시도 중" 표시를 보고 그 파일을 건너뜀)
const SOUND_WATCHDOG_S: usize = 30;

/// 소리 블록 하나의 "시도 중" 표시 + 감시 타이머 (`drvmgr::sound::TryGuard`). 부팅 중 메인 코어에서만 쓴다.
/// 걸 때: 표시 먼저 → 감시 타이머. 풀 때: 감시 타이머 먼저 → 표시 (타이머가 블록을 떠난 뒤에 터지지 않게).
struct SoundGuard {
    g: Guard,
    t: AtomicPtr<BspToken>,
}

impl SoundGuard {
    const fn new() -> Self {
        Self { g: Guard::new(), t: AtomicPtr::new(core::ptr::null_mut()) }
    }
    fn arm(&self, t: &BspToken, chip: (u16, u16), sha: &[u8; 32]) {
        self.g.arm(t, CLASS_SOUND, chip, sha);
        self.t.store(core::ptr::from_ref(t).cast_mut(), Ordering::Release);
    }
    fn begin(&self) {
        self.g.begin();
        // SAFETY: `arm` 이 건 부팅 토큰 (메인 루프가 도는 동안 산다). 메인 코어만 부른다.
        if let Some(t) = unsafe { self.t.load(Ordering::Acquire).as_ref() } {
            hal::uefi::watchdog_arm(t, SOUND_WATCHDOG_S);
        }
    }
    fn end(&self) {
        // SAFETY: 위 `begin` 과 같다.
        if let Some(t) = unsafe { self.t.load(Ordering::Acquire).as_ref() } {
            hal::uefi::watchdog_off(t);
        }
        self.g.end();
    }
}

impl TryGuard for SoundGuard {
    fn enter(&self) {
        self.begin();
    }
    fn leave(&self) {
        self.end();
    }
}

/// 블록마다 하나 (`SoundSet` 칸 번호와 같다)
static SOUND_GUARDS: [SoundGuard; SET_MAX] = [const { SoundGuard::new() }; SET_MAX];
/// 걸어 둔 묶음 (코덱 결과를 읽을 때)
static SOUND_SET: AtomicPtr<SoundSet> = AtomicPtr::new(core::ptr::null_mut());
/// PC 기억(`PCMEM.INI`)에 결과를 적는 블록의 칸 번호 (없으면 `usize::MAX`) — 기억 자리는 종류당 하나라 처음 올린 블록만
static SOUND_REG: AtomicUsize = AtomicUsize::new(usize::MAX);

/// `DRV\SOUND\` 의 블록들을 **미리 모두** 읽고 올려 `SoundSet` 으로 묶어 `hal::hda::set_sound_hook` 에 건다 (소리가 나기 전, 디스크는 여기서만 만진다).
/// 코덱 번호는 HDA 를 훑은 뒤에야 알므로 여기서는 거르지 않는다 — 코덱이 나오면 `SoundSet` 이 `Ids=` 가 맞는 블록에게만 묻고,
/// 블록의 `probe` 가 SSID 까지 보고 아니면 `NotMine`(붙박이 표 그대로). 올리기·열기·첫 `init` 은 "시도 중" 표시 + 감시 타이머 안에서,
/// 켜기 실패는 같은 부팅에서 붙박이 표로.
fn sound_block(t: &BspToken, v: &BootVol) {
    let (names, n) = blocks::dirs(t, v, CLASS_SOUND);
    if n == 0 {
        note!("DRVM.sound find blocks=0 (no DRV\\SOUND folder - built-in table only)");
        return;
    }
    note!("DRVM.sound find blocks={}", n);
    let mut set = SoundSet::new();
    'blocks: for d in &names[..n] {
        if set.len() >= SET_MAX {
            note!("DRVM.sound find block={} res=skip why=too_many (max {})", d, SET_MAX);
            break;
        }
        let Some((itext, b)) = blocks::read_ini(t, v, CLASS_SOUND, *d) else { continue };
        if UsbMatch::parse(itext).is_usb() {
            continue; // USB 오디오 블록(표가 다름)은 `usb_sound_blocks` 가 올린다
        }
        let chip = b.ids.first().copied().filter(|_| b.n_ids > 0).unwrap_or((0, 0));
        let Some(bi) = blocks::leak(t, b) else { break };
        let bi: &'static BlockIni = bi;
        note!("DRVM.sound find block={} codec={:04x}:{:04x} drvs={}", d, chip.0, chip.1, bi.drvs().len());
        let Some(p) = blocks::prepare(t, v, CLASS_SOUND, *d, bi, chip, (0, 0)) else { continue };
        let idx = set.len();
        let guard: &'static SoundGuard = &SOUND_GUARDS[idx];
        for pk in p.picked.iter().flatten() {
            let Some(code) = blocks::code_mem(t, pk.bytes, pk.cand.file) else { continue };
            guard.arm(t, chip, &pk.sha);
            // 올리기(진입점 호출)도 시도 중 표시·감시 타이머 안에서 — 블록이 거기서 멈춰도 다음 부팅이 이 파일을 건너뛴다
            guard.begin();
            // SAFETY: `code` 는 방금 잡은 실행 메모리(풀지 않음). `pk.bytes` 는 `boot::pick` 이 지문을 확인한 파일
            let r = unsafe { drvmgr::sound::load_sound(pk.bytes, code) };
            guard.end();
            let l = match r {
                Ok(l) => l,
                Err(e) => {
                    note!("DRVM.load file={} res=fail why={} sha={}", pk.cand.file, e.word(), drvmgr::sha256::Short(pk.sha));
                    continue;
                }
            };
            note!("DRVM.load file={} res=ok abi={} class=sound name=\"{}\" image={}B at={:#x} why={}", pk.cand.file, l.abi, l.name, l.image_size, l.base, pk.cand.why.word());
            let (Some(sb), Some(files)) = (blocks::leak(t, SoundBlock::new(l.api, Some(guard))), blocks::leak(t, p.files)) else { break 'blocks };
            let files: &'static drvabi::DrvFiles = files;
            // SAFETY: `leak` 가 둔 움직이지 않는 자리 — `open` 은 자리가 'static 이기를 바란다 (블록이 호스트 표 주소를 기억함)
            let sb: &'static mut SoundBlock = sb;
            guard.begin(); // `open` 도 블록 코드
            let o = sb.open(files);
            guard.end();
            match o {
                Ok(open) => {
                    if set.push(bi, open).is_some() && SOUND_REG.load(Ordering::Relaxed) == usize::MAX {
                        // 기억 자리는 종류당 하나 — 처음 올린 블록의 결과만 `PCMEM.INI` 에 적는다
                        blocks::register(t, v, CLASS_SOUND, &p, pk.cand.file, pk.sha);
                        SOUND_REG.store(idx, Ordering::Relaxed);
                    }
                    note!("DRVM.sound pick block={} file={} slot={} why={}", d, pk.cand.file, idx, pk.cand.why.word());
                    continue 'blocks;
                }
                Err(e) => note!("DRVM.sound open res=fail code={} file={}", e, pk.cand.file),
            }
        }
    }
    if set.is_empty() {
        note!("DRVM.sound pick res=none (no usable block) -> built-in table");
        return;
    }
    let Some(set) = blocks::leak(t, set) else { return };
    let set: &'static SoundSet = set;
    SOUND_SET.store(core::ptr::from_ref(set).cast_mut(), Ordering::Release);
    // SAFETY: 메인 코어(BSP)에서, `Hda::init` 이 불리기 전에, 일꾼 코어가 소리를 만지기 전에 (부팅 순서가 보장)
    unsafe { hal::hda::set_sound_hook(Some(set)) };
    note!("DRVM.sound hook=set blocks={} (codec decides: Ids -> probe -> block or built-in table)", set.len());
}

/// 소리 열기가 끝난 뒤(메인 코어, 한 번): 코덱을 블록이 켰으면 "됨", 블록이 하다 실패해 붙박이 표로 돌아갔으면 "안 됨" 을 PC 기억에.
/// 아무 블록도 불리지 않았으면(코덱이 안 맞음·HDA 안 씀) 기억하지 않는다. 스피커에서 소리가 나는지는 알 길이 없어 "됨" 은 잠정이다 (귀 확인 뒤 `Protected=1`).
pub fn sound_result(info: &str) {
    // SAFETY: `sound_block` 이 'static 으로 둔 묶음 (풀지 않음)
    let Some(set) = (unsafe { SOUND_SET.load(Ordering::Acquire).as_ref() }) else { return };
    let reg = SOUND_REG.load(Ordering::Relaxed);
    let word = |o: Option<bool>| match o {
        Some(true) => "good",
        Some(false) => "fail",
        None => "none",
    };
    let first = set.outcome(reg);
    note!(
        "DRVM.sound start res={} why={} slot={} hda_info_blk={} blkfail={} others={}/{}/{}",
        word(first),
        match first {
            Some(true) => "block_ran_codec_setup",
            Some(false) => "block_failed_same_boot_built_in",
            None if reg == usize::MAX => "no_block_loaded",
            None => "block_not_asked (codec not served)",
        },
        reg as isize,
        u8::from(info.contains(" blk")),
        u8::from(info.contains(" blkfail")),
        word(set.outcome(1)),
        word(set.outcome(2)),
        word(set.outcome(3))
    );
    match first {
        Some(true) => blocks::mark(CLASS_SOUND, true, ""),
        Some(false) => blocks::mark(CLASS_SOUND, false, "init"),
        None => {}
    }
}

// ---------------------------------------------------------------- BOARD
/// 실제 포트·시계 (허락하지 않는 포트는 `hal` 이 거른다)
struct RealIo;

impl BoardIo for RealIo {
    fn inb(&self, port: u16) -> u8 {
        hal::uefi::board_inb(port)
    }
    fn inw(&self, port: u16) -> u16 {
        hal::uefi::board_inw(port)
    }
    fn inl(&self, port: u16) -> u32 {
        hal::uefi::board_inl(port)
    }
    fn outb(&self, port: u16, v: u8) {
        hal::uefi::board_outb(port, v)
    }
    fn outw(&self, port: u16, v: u16) {
        hal::uefi::board_outw(port, v)
    }
    fn outl(&self, port: u16, v: u32) {
        hal::uefi::board_outl(port, v)
    }
    // 지금 블록은 MMIO 를 쓰지 않는다 — 허락하지 않는다
    fn mmio_r32(&self, _: u64) -> u32 {
        0
    }
    fn mmio_w32(&self, _: u64, _: u32) {}
    fn ms(&self) -> u32 {
        let hz = TSC_HZ.load(Ordering::Relaxed).max(1000);
        (hal::time::tsc() / (hz / 1000)) as u32
    }
    fn delay_us(&self, us: u32) {
        let hz = TSC_HZ.load(Ordering::Relaxed).max(1_000_000);
        let end = hal::time::tsc().wrapping_add(u64::from(us) * (hz / 1_000_000));
        while (hal::time::tsc().wrapping_sub(end) as i64) < 0 {
            core::hint::spin_loop();
        }
    }
    fn log(&self, line: &[u8]) {
        if let Ok(s) = core::str::from_utf8(line) {
            note!("BOARD.blk {}", s);
        }
    }
}

static REAL_IO: RealIo = RealIo;
static BOARD_GUARD: Guard = Guard::new();
static BOARD_BLK: AtomicPtr<BoardBlock> = AtomicPtr::new(core::ptr::null_mut());
/// 열 확인 한 걸음이 블록 값으로 끝난 적이 있다 (그러면 "됨" 으로 기억)
static BOARD_THERM_OK: AtomicBool = AtomicBool::new(false);
static BOARD_THERM_SEEN: AtomicBool = AtomicBool::new(false);
/// 고른 블록이 열 확인을 맡는다 (안 맡으면 부팅이 끝나 고리가 돌기 시작한 것만으로 "됨")
static BOARD_HAS_THERM: AtomicBool = AtomicBool::new(false);

#[allow(unsafe_code)]
fn blk() -> Option<&'static BoardBlock> {
    // SAFETY: `board_block` 가 한 번 넣어 둔 상자 (끝까지 산다) 또는 널
    unsafe { BOARD_BLK.load(Ordering::Acquire).as_ref() }
}

fn hook_power_off(a: &board_hook::OffInfo, wait_ms: u32) -> HookOff {
    let Some(b) = blk() else { return HookOff::NotMine };
    let i = OffInfo { smi: a.smi, enable: a.enable, evt_len: a.evt_len, evt: a.evt, cnt: a.cnt, gpe: a.gpe, gpe_len: a.gpe_len, slp: [a.slp.0, a.slp.1], wait_ms };
    if b.power_off(&i) == PowerOff::Done { HookOff::Done } else { HookOff::NotMine }
}

fn hook_thermal(temp: i32, now: u32, top: u32, floor: u32) -> Option<u32> {
    let r = blk()?.thermal(&ThermIn { temp_c: temp, now, top, floor }, 1000);
    if r.is_some() {
        BOARD_THERM_OK.store(true, Ordering::Release);
    }
    r
}

fn hook_wifi(op: u32) -> i32 {
    blk().and_then(|b| b.wifi_switch(op)).unwrap_or(-1)
}

/// 기종 블록이 열 확인을 한 번이라도 해냈으면 기억 (메인 고리가 부름)
pub fn board_tick() {
    if BOARD_BLK.load(Ordering::Acquire).is_null() {
        return;
    }
    if (BOARD_THERM_OK.load(Ordering::Acquire) || !BOARD_HAS_THERM.load(Ordering::Relaxed)) && !BOARD_THERM_SEEN.swap(true, Ordering::Relaxed) {
        blocks::mark(CLASS_BOARD, true, "");
    }
}

/// 이 PC 의 사실 (SMBIOS·호스트 브리지·소리 장치의 하위 번호)
fn gather_facts(t: &BspToken) -> BoardFacts {
    let mut f = BoardFacts::EMPTY;
    if let Some(s) = hal::uefi::smbios_structs(t) {
        dboard::smbios_facts(s, &mut f);
    }
    let [host, audio] = hal::uefi::board_pci_subs();
    f.sub_host = host;
    f.sub_audio = audio;
    f
}

/// 블록이 오류를 냈다: 내장 처리가 맡는다 (같은 부팅). 이 PC 의 기억에 "안 됨" 으로 적는다 (기다리지 않는 쓰기)
fn board_failed(t: &BspToken, v: &BootVol, p: &blocks::Prep, file: Name, sha: [u8; 32], why: &str) {
    blocks::register(t, v, CLASS_BOARD, p, file, sha);
    blocks::mark(CLASS_BOARD, false, why);
}

/// `DRV\BOARD\` 의 블록들을 `Ids=`(SMBIOS·하위 회사) 점수 순으로 `probe` 해 보고, 처음 "내 일" 이라는 블록의 계획을 `hal::board_hook` 에 건다.
fn board_block(t: &BspToken, v: &BootVol) {
    let (names, n) = blocks::dirs(t, v, CLASS_BOARD);
    if n == 0 {
        note!("DRVM.find class=BOARD blocks=0 (no DRV\\BOARD folder - built-in board table only)");
        return;
    }
    let f = gather_facts(t);
    note!(
        "DRVM.board facts vendor=\"{}\" product=\"{}\" sub_host={:#010x} sub_audio={:#010x} sub_wifi={:#010x}",
        core::str::from_utf8(drvabi::board::cstr(&f.smbios_vendor)).unwrap_or("?"),
        core::str::from_utf8(drvabi::board::cstr(&f.smbios_product)).unwrap_or("?"),
        f.sub_host,
        f.sub_audio,
        f.sub_wifi
    );
    // 점수 순 (같으면 폴더 순서)
    let mut cands: [Scored; MAX_BOARD] = [(0, 0, None); MAX_BOARD];
    let mut k = 0;
    for (i, d) in names[..n].iter().enumerate() {
        let Some((text, b)) = blocks::read_ini(t, v, CLASS_BOARD, *d) else { continue };
        let score = core::str::from_utf8(text).map_or(0, |s| dboard::ids_score(s, &f));
        note!("DRVM.board block={} score={}", d, score);
        if score > 0 && k < cands.len() {
            cands[k] = (score, i, Some((text, b)));
            k += 1;
        }
    }
    cands[..k].sort_unstable_by_key(|a| core::cmp::Reverse(a.0));
    for (score, i, ib) in cands[..k].iter() {
        let d = names[*i];
        let Some((_, b)) = ib else { continue };
        let Some(bi) = blocks::leak(t, *b) else { return };
        let bi: &'static BlockIni = bi;
        let Some(p) = blocks::prepare(t, v, CLASS_BOARD, d, bi, (0, 0), (0, 0)) else { continue };
        for pk in p.picked.iter().flatten() {
            let Some(code) = blocks::code_mem(t, pk.bytes, pk.cand.file) else { continue };
            BOARD_GUARD.arm(t, CLASS_BOARD, (0, 0), &pk.sha);
            BOARD_GUARD.begin(); // 올리기·probe 가 돌아오지 않으면 다음 부팅이 이 파일을 건너뛴다
            BOARD_GUARD.watchdog_on(30); // 펌웨어 감시: 30 초 안에 못 돌아오면 다시 시작 (다음 부팅은 이 파일을 건너뜀)
            // SAFETY: `code` 는 방금 잡은 실행 메모리(풀지 않음). `pk.bytes` 는 `boot::pick` 이 지문을 확인한 파일
            let r = unsafe { drvmgr::load::load(pk.bytes, code, CLASS_BOARD) };
            let l = match r {
                Ok(l) => l,
                Err(e) => {
                    BOARD_GUARD.end();
                    BOARD_GUARD.watchdog_off();
                    note!("DRVM.load file={} res=fail why={} sha={}", pk.cand.file, e.word(), drvmgr::sha256::Short(pk.sha));
                    continue;
                }
            };
            note!("DRVM.load file={} res=ok abi={} class=board name=\"{}\" image={}B at={:#x} why={}", pk.cand.file, l.abi, l.name, l.image_size, l.base, pk.cand.why.word());
            let (Some(slot), Some(files)) = (blocks::leak(t, HostSlot::new(&REAL_IO)), blocks::leak(t, p.files)) else {
                BOARD_GUARD.end();
                BOARD_GUARD.watchdog_off();
                return;
            };
            let slot: &'static HostSlot = slot.init();
            let files: &'static drvabi::DrvFiles = files;
            // SAFETY: `l.api` 는 `load` 가 `check_fns` 로 확인한 BOARD 표. `files` 는 'static
            let blkr = unsafe { BoardBlock::open(l.api, slot, files) };
            let blk = match blkr {
                Ok(b) => b,
                Err(e) => {
                    BOARD_GUARD.end();
                    BOARD_GUARD.watchdog_off();
                    note!("DRVM.board open res=fail code={} file={}", e, pk.cand.file);
                    board_failed(t, v, &p, pk.cand.file, pk.sha, "open");
                    continue;
                }
            };
            let pr = blk.probe(&f);
            BOARD_GUARD.end();
            BOARD_GUARD.watchdog_off();
            match pr {
                Probe::Mine(plan) => {
                    let (Some(bb), Some(hk)) = (
                        blocks::leak(t, blk),
                        blocks::leak(
                            t,
                            BoardHooks {
                                off_mode: plan.off_mode,
                                off_wait_ms: plan.off_wait_ms,
                                power_off: Some(hook_power_off),
                                thermal: (plan.flags & PLAN_THERMAL != 0).then_some(hook_thermal as board_hook::ThermalFn),
                                wifi_switch: (plan.flags & PLAN_WIFI_SWITCH != 0).then_some(hook_wifi as fn(u32) -> i32),
                            },
                        ),
                    ) else {
                        return;
                    };
                    BOARD_HAS_THERM.store(plan.flags & PLAN_THERMAL != 0, Ordering::Relaxed);
                    BOARD_BLK.store(core::ptr::from_mut(bb), Ordering::Release);
                    let hk: &'static BoardHooks = hk;
                    board_hook::set_hooks(hk);
                    blocks::register(t, v, CLASS_BOARD, &p, pk.cand.file, pk.sha);
                    note!("DRVM.board pick file={} score={}", pk.cand.file, score);
                    note!("DRVM.board mine file={} off_mode={} off_wait={}ms thermal={} wifi_switch={}", pk.cand.file, plan.off_mode, plan.off_wait_ms, u8::from(plan.flags & PLAN_THERMAL != 0), u8::from(plan.flags & PLAN_WIFI_SWITCH != 0));
                    return;
                }
                Probe::NotMine => note!("DRVM.board file={} probe=not_mine", pk.cand.file),
                Probe::Failed(e) => {
                    note!("DRVM.board file={} probe=fail code={}", pk.cand.file, e);
                    board_failed(t, v, &p, pk.cand.file, pk.sha, "probe");
                }
            }
        }
    }
    note!("DRVM.board res=none (no block took this PC - built-in board table)");
}


// ---------------------------------------------------------------- SOUND, USB 변형 (`DRV\SOUND\USBAUDIO\`)
/// "시도 중" 표시 + 감시 타이머 — 올리기·`open`·부팅 열거 중의 `plan` 둘레에서만 (IO 코어에서는 펌웨어를 부르지 않으므로 `UsbSoundSet` 이 부팅 열거 동안만 부른다)
static USBSND_GUARD: SoundGuard = SoundGuard::new();
static USBSND_SET: AtomicPtr<UsbSoundSet> = AtomicPtr::new(core::ptr::null_mut());
/// 이미 "됨/안 됨" 을 적었다 (한 부팅에 한 번)
static USBSND_DONE: AtomicBool = AtomicBool::new(false);
/// "됨" 으로 보기까지 보낸 TD 수 (전속 1 ms 에 하나 → 약 2 초)
const USBSND_GOOD_TDS: u32 = 2000;

/// `DRV\SOUND\` 안에서 `Ids=` 에 USB 칸(`USBCLASS:`·`USB:`)이 있는 블록을 올려 `io_boot::set_usb_sound_hook` 에 건다 (USB 를 넘겨받기 전, 메인 코어).
/// 블록 파일이 없거나 안 맞거나 `open` 이 안 되면 아무것도 걸지 않는다 → 내장 USB 오디오 해석이 그대로 맡는다. 지금은 USB 블록을 하나만 올린다
/// ("시도 중" 표시 한 칸). 소리가 나는 길(등시성 일정)은 블록과 상관없다.
fn usb_sound_blocks(t: &BspToken, v: &BootVol) {
    let (names, n) = blocks::dirs(t, v, CLASS_SOUND);
    let guard: &'static SoundGuard = &USBSND_GUARD;
    let mut set = UsbSoundSet::new(Some(guard));
    for d in &names[..n] {
        let Some((text, b)) = blocks::read_ini(t, v, CLASS_SOUND, *d) else { continue };
        let ids = UsbMatch::parse(text);
        if !ids.is_usb() {
            continue;
        }
        if !set.is_empty() {
            note!("DRVM.usbsound find block={} res=skip why=only_one_usb_block", d);
            continue;
        }
        let Some(bi) = blocks::leak(t, b) else { break };
        let bi: &'static BlockIni = bi;
        note!("DRVM.usbsound find block={} usb_ids={}+{} drvs={}", d, ids.n_dev, ids.n_cls, bi.drvs().len());
        let Some(p) = blocks::prepare(t, v, CLASS_SOUND, *d, bi, (0, 0), (0, 0)) else { continue };
        for pk in p.picked.iter().flatten() {
            let Some(code) = blocks::code_mem(t, pk.bytes, pk.cand.file) else { continue };
            guard.arm(t, (0, 0), &pk.sha);
            guard.begin();
            // SAFETY: `code` 는 방금 잡은 실행 메모리(풀지 않음). `pk.bytes` 는 `boot::pick` 이 지문을 확인한 파일
            let r = unsafe { drvmgr::usbsound::load_usb_sound(pk.bytes, code) };
            guard.end();
            let l = match r {
                Ok(l) => l,
                Err(e) => {
                    note!("DRVM.load file={} res=fail why={} sha={}", pk.cand.file, e.word(), drvmgr::sha256::Short(pk.sha));
                    continue;
                }
            };
            note!("DRVM.load file={} res=ok abi={} class=usbsound name=\"{}\" image={}B at={:#x} why={}", pk.cand.file, l.abi, l.name, l.image_size, l.base, pk.cand.why.word());
            let (Some(ub), Some(files)) = (blocks::leak(t, UsbSoundBlock::new(l.api)), blocks::leak(t, p.files)) else { return };
            let files: &'static drvabi::DrvFiles = files;
            // SAFETY: `leak` 가 둔 움직이지 않는 자리 — `open` 은 자리가 'static 이기를 바란다 (블록이 호스트 표 주소를 기억함)
            let ub: &'static mut UsbSoundBlock = ub;
            guard.begin();
            let o = ub.open(files);
            guard.end();
            match o {
                Ok(open) => {
                    set.push(ids, open);
                    // 결과 기억 자리는 USB 전용 칸 (HDA 소리 블록과 따로). 장치는 아직 모르므로 칩 열쇠는 (0,0)
                    if let Some(m) = blocks::memo_new(t, v, CLASS_SOUND, &p, pk.cand.file, pk.sha) {
                        blocks::select(blocks::USB_SLOT, m);
                    }
                    note!("DRVM.usbsound pick block={} file={} why={}", d, pk.cand.file, pk.cand.why.word());
                    break;
                }
                Err(e) => note!("DRVM.usbsound open res=fail code={} file={}", e, pk.cand.file),
            }
        }
    }
    if set.is_empty() {
        return;
    }
    let Some(set) = blocks::leak(t, set) else { return };
    let set: &'static UsbSoundSet = set;
    USBSND_SET.store(core::ptr::from_ref(set).cast_mut(), Ordering::Release);
    // SAFETY: 메인 코어(BSP)에서, USB 열거(`Storage::start*`)가 시작되기 전에, IO 코어가 돌기 전에 (부팅 순서가 보장)
    unsafe { io_boot::set_usb_sound_hook(Some(set)) };
    note!("DRVM.usbsound hook=set blocks={} (USB audio: block plan first, built-in on any failure; isochronous schedule stays in the host)", set.len());
}

/// USB 열거가 끝났다 (`try_usbio` 가 `Storage::start*` 를 부른 뒤, 메인 코어): 이 뒤의 `plan`(뒤에 꽂힌 장치, IO 코어)은 표시·감시 타이머를 쓰지 않는다.
pub fn usb_sound_boot_done() {
    // SAFETY: `usb_sound_blocks` 가 'static 으로 둔 묶음 (풀지 않음)
    if let Some(set) = unsafe { USBSND_SET.load(Ordering::Acquire).as_ref() } {
        set.boot_done();
    }
}

/// 메인 고리 (프레임마다, 원자값만 읽음): USB 소리 블록 결과를 한 번 PC 기억에.
/// "됨" = 블록 계획으로 장치를 켜고 TD 2000 개를 언더런·끝점 되살림 없이 보냄. "안 됨" = 계획 거부·시작 실패·그 구간의 언더런/되살림.
pub fn usb_sound_tick(st: &io_boot::Storage) {
    // SAFETY: 위와 같다
    let Some(set) = (unsafe { USBSND_SET.load(Ordering::Acquire).as_ref() }) else { return };
    if USBSND_DONE.load(Ordering::Relaxed) {
        return;
    }
    let (refused, plan_fail) = (set.tally.plan_refused.load(Ordering::Relaxed), set.tally.plan_fail.load(Ordering::Relaxed));
    if plan_fail > 0 {
        USBSND_DONE.store(true, Ordering::Relaxed);
        note!("DRVM.usbsound result res=fail why={}", if refused > 0 { "plan_refused" } else { "plan" });
        blocks::mark(blocks::USB_SLOT, false, if refused > 0 { "refused" } else { "plan" });
        return;
    }
    let Some(port) = st.audio_port() else { return };
    let (via, start_fail, tds, under, recov) = port.block_stats();
    if !via {
        return;
    }
    if start_fail > 0 {
        USBSND_DONE.store(true, Ordering::Relaxed);
        note!("DRVM.usbsound result res=fail why=start");
        blocks::mark(blocks::USB_SLOT, false, "start");
    } else if tds >= USBSND_GOOD_TDS {
        USBSND_DONE.store(true, Ordering::Relaxed);
        if under == 0 && recov == 0 {
            note!("DRVM.usbsound result res=good tds={}", tds);
            blocks::mark(blocks::USB_SLOT, true, "");
        } else {
            note!("DRVM.usbsound result res=fail why=underrun tds={} under={} recov={}", tds, under, recov);
            blocks::mark(blocks::USB_SLOT, false, "underrun");
        }
    }
}

