// made in Kim.T.W. 수정일 : 2026-12-19
//! USB 오디오 블록(SOUND 종류의 USB 변형, `drvabi::usbsound`)의 관리자 쪽 처리: `Ids=` 읽기·올리기·표 확인·호스트 다리·부르는 규칙.
//!
//! - [`UsbMatch`]: BLOCK.INI 의 `Ids=` 가운데 `USB:vvvv:pppp`(장치)·`USBCLASS:cc/ss`(인터페이스 분류) 칸. 기존 `ini` 해석기는 이런 칸을 "모르는 모양"으로 버리므로
//!   이 파일이 따로 읽는다 (`ini` 는 건드리지 않음).
//! - [`check_usb_sound_table`]·[`load_usb_sound`]: 공통 PE 적재기([`crate::pe`])로 펼치고 **USB 오디오 표**([`drvabi::usbsound::UsbSoundApi`])를 확인한다.
//! - [`UsbSoundBlock`]: 올린 블록 하나. 호스트 표([`UsbSoundHost`])를 만들어 주고 부를 때마다 **예산**(제어 전송 횟수·벽시계)을 매기며 **허락한 요청만**(오디오 클래스 요청·SET_INTERFACE) 장치에 보낸다.
//! - [`UsbSoundSet`]: 올린 블록 여럿을 `io-usb` 갈고리([`UsbSoundHook`]) 하나로 묶는다. 어떤 오류든 `Failed`/`None` 으로만 돌려준다 — 부른 쪽이 같은 부팅에서 내장 해석으로 돌아간다.
//! - 부르는 때: `plan` = 부팅 열거(메인 코어, "시도 중" 표시 + 감시 타이머 안에서만), `start`·`stop`·`mute` = 소리 시작·끝·음 끄기(IO 코어, 펌웨어를 부르지 않음).
//!   소리가 나는 동안의 패킷 만들기·등시성 일정은 이 블록과 상관없이 호스트(`io-usb`)가 한다.

use core::cell::Cell;
use core::sync::atomic::{AtomicU32, Ordering};

use drvabi::sound::BlockResult;
use drvabi::usbsound::{
    CTL_BUDGET, CTL_DEV_BASE, CTL_FORBIDDEN, MAX_CTL, MAX_CTL_LEN, MAX_WALL_MS, PLAN_NOT_MINE, PLAN_OK, USB_SOUND_FN_OFF, USB_SOUND_FNS, UsbCtl, UsbDevInfo, UsbSoundApi, UsbSoundHook,
    UsbSoundHost, UsbSoundPlan, VARIANT_USB_AUDIO,
};
use drvabi::{ABI_MAX, ABI_V1, CLASS_SOUND, Ctx, DRV_MAGIC, DrvFiles, ENTRY_MAGIC, EntryFn, HOST_MAGIC, PciId};

use crate::load::{HEADER, LoadErr};
use crate::pe;
use crate::sound::TryGuard;

/// `Ids=` 한 줄에서 USB 칸 최대 수
pub const MAX_USB_IDS: usize = 8;

/// BLOCK.INI `Ids=` 의 USB 칸들
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UsbMatch {
    /// `USB:vvvv:pppp`
    pub dev: [(u16, u16); MAX_USB_IDS],
    pub n_dev: usize,
    /// `USBCLASS:cc/ss` (`ss` 가 없으면 0xFF = 아무 하위 분류)
    pub cls: [(u8, u8); MAX_USB_IDS],
    pub n_cls: usize,
}

/// 맞은 방식
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// `USB:vid:pid` 로 이 장치를 콕 집었다
    Device,
    /// 인터페이스 분류로 맞았다 (내장 해석의 "재생 장치 맞나" 확인을 거친다)
    Class,
}

fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim(), 16).ok()
}

impl UsbMatch {
    /// `BLOCK.INI` 글에서 `Ids=` 의 USB 칸을 읽는다 (PCI·ACPI 등 다른 칸은 무시)
    pub fn parse(text: &[u8]) -> Self {
        let mut m = Self::default();
        let Ok(text) = core::str::from_utf8(text) else { return m };
        for line in text.lines() {
            let l = line.trim();
            let Some((k, v)) = l.split_once('=') else { continue };
            if !k.trim().eq_ignore_ascii_case("ids") {
                continue;
            }
            for item in v.split(',') {
                let it = item.trim();
                let Some((head, rest)) = it.split_once(':') else { continue };
                if head.eq_ignore_ascii_case("USB") {
                    if let Some((a, b)) = rest.split_once(':')
                        && let (Some(vid), Some(pid)) = (hex(a).and_then(|v| u16::try_from(v).ok()), hex(b).and_then(|v| u16::try_from(v).ok()))
                        && m.n_dev < MAX_USB_IDS
                    {
                        m.dev[m.n_dev] = (vid, pid);
                        m.n_dev += 1;
                    }
                } else if head.eq_ignore_ascii_case("USBCLASS") && m.n_cls < MAX_USB_IDS {
                    let (c, s) = rest.split_once('/').map_or((rest, None), |(c, s)| (c, Some(s)));
                    if let Some(c) = hex(c).and_then(|v| u8::try_from(v).ok()) {
                        let s = match s {
                            None => Some(0xFF),
                            Some(s) => hex(s).and_then(|v| u8::try_from(v).ok()),
                        };
                        if let Some(s) = s {
                            m.cls[m.n_cls] = (c, s);
                            m.n_cls += 1;
                        }
                    }
                }
            }
        }
        m
    }

    /// 이 BLOCK.INI 가 USB 오디오 블록인가 (USB 칸이 하나라도 있다)
    pub fn is_usb(&self) -> bool {
        self.n_dev + self.n_cls > 0
    }

    /// 장치 `vid:pid` 와 설정 서술자 `cfg` 가 이 블록의 `Ids=` 에 맞는가
    pub fn matches(&self, vid: u16, pid: u16, cfg: &[u8]) -> Option<Hit> {
        if self.dev[..self.n_dev].contains(&(vid, pid)) {
            return Some(Hit::Device);
        }
        if self.n_cls == 0 {
            return None;
        }
        let mut i = 0;
        while i + 2 <= cfg.len() {
            let len = usize::from(cfg[i]);
            if len < 2 {
                break;
            }
            if cfg[i + 1] == 4 && len >= 9 && i + 7 <= cfg.len() {
                let (c, s) = (cfg[i + 5], cfg[i + 6]);
                if self.cls[..self.n_cls].iter().any(|&(cc, ss)| cc == c && (ss == 0xFF || ss == s)) {
                    return Some(Hit::Class);
                }
            }
            i += len;
        }
        None
    }
}

fn rd32(m: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(m.get(o..o + 4)?.try_into().ok()?))
}
fn rd64(m: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(m.get(o..o + 8)?.try_into().ok()?))
}

/// 올린 USB 오디오 블록 (적재 결과)
#[derive(Clone, Copy)]
pub struct LoadedUsbSound {
    pub api: &'static UsbSoundApi,
    pub base: usize,
    pub image_size: usize,
    pub abi: u32,
    pub name: &'static str,
    pub ids: &'static [PciId],
    pub relocs: usize,
}

/// 이미지 `m`(주소 `base`) 안의 USB 오디오 표 자리 `off` 를 확인한다. 됐으면 표의 판.
/// 공통 머리(표지·판·크기·종류=SOUND·이름·장치 표) + 규칙(첫 칸 `variant` = USB 오디오, 크기 = v1 크기, 함수 5 칸이 이미지 안, MMIO·DMA 요구 0).
pub fn check_usb_sound_table(m: &[u8], base: u64, off: usize) -> Result<u32, LoadErr> {
    let in_img = |a: u64, len: u64| a >= base && a.checked_add(len).is_some_and(|e| e <= base + m.len() as u64);
    if !off.is_multiple_of(8) || off + HEADER > m.len() {
        return Err(LoadErr::Table("place"));
    }
    if rd32(m, off) != Some(DRV_MAGIC) {
        return Err(LoadErr::Table("magic"));
    }
    let abi = rd32(m, off + 4).unwrap_or(0);
    let size = rd32(m, off + 8).unwrap_or(0) as usize;
    let class = rd32(m, off + 12).unwrap_or(0);
    if abi < ABI_V1 {
        return Err(LoadErr::Table("abi"));
    }
    if size < HEADER || off + size > m.len() {
        return Err(LoadErr::Table("size"));
    }
    if class != CLASS_SOUND {
        return Err(LoadErr::Class { want: CLASS_SOUND, got: class });
    }
    if rd32(m, off + HEADER) != Some(VARIANT_USB_AUDIO) {
        return Err(LoadErr::Table("variant"));
    }
    let (name, name_len) = (rd64(m, off + 24).unwrap_or(0), rd64(m, off + 32).unwrap_or(0));
    let (ids, ids_len) = (rd64(m, off + 40).unwrap_or(0), rd64(m, off + 48).unwrap_or(0));
    if name_len == 0 || name_len > 96 || !in_img(name, name_len) {
        return Err(LoadErr::Table("name"));
    }
    if ids_len > 64 || (ids_len > 0 && (ids % 2 != 0 || !in_img(ids, ids_len * 4))) {
        return Err(LoadErr::Table("ids"));
    }
    let no = (name - base) as usize;
    if core::str::from_utf8(&m[no..no + name_len as usize]).is_err() {
        return Err(LoadErr::Table("name"));
    }
    let v1 = core::mem::size_of::<UsbSoundApi>();
    if (abi == ABI_V1 && size != v1) || size < v1 {
        return Err(LoadErr::Table("size"));
    }
    if rd32(m, off + 56) != Some(0) || rd64(m, off + 64) != Some(0) || rd64(m, off + 72) != Some(0) {
        return Err(LoadErr::Table("bar"));
    }
    for i in 0..USB_SOUND_FNS {
        let f = rd64(m, off + USB_SOUND_FN_OFF + 8 * i).unwrap_or(0);
        if !in_img(f, 1) {
            return Err(LoadErr::Table("fn"));
        }
    }
    Ok(abi)
}

/// .DRV 바이트 `img` 를 `mem` 에 펼쳐 진입점을 부르고 USB 오디오 표를 확인한다.
///
/// # Safety
/// [`crate::sound::load_sound`] 와 같다 (`mem` 은 실행할 수 있는 메모리, 지문을 확인한 드라이버).
pub unsafe fn load_usb_sound(img: &[u8], mem: &'static mut [u8]) -> Result<LoadedUsbSound, LoadErr> {
    let info = pe::parse(img).map_err(LoadErr::Pe)?;
    let base = mem.as_ptr() as u64;
    let relocs = pe::map(img, mem, base).map_err(LoadErr::Pe)?;
    // SAFETY: 진입점은 방금 펼치고 재배치한 이미지 안의 `efi_main` (drvabi 모양). 부르는 쪽이 실행 가능한 메모리를 줬다.
    let entry: EntryFn = unsafe { core::mem::transmute::<usize, EntryFn>(base as usize + info.entry) };
    let t = entry(ENTRY_MAGIC, u64::from(ABI_MAX));
    if t == 0 {
        return Err(LoadErr::NoTable);
    }
    let off = (t as u64).checked_sub(base).filter(|&o| o < info.image_size as u64).ok_or(LoadErr::Table("place"))? as usize;
    // SAFETY: 이미지 메모리 (`mem` 과 같은 곳) — 드라이버가 정적 값을 바꿨을 수 있어 새로 본다.
    let now: &[u8] = unsafe { core::slice::from_raw_parts(base as usize as *const u8, info.image_size) };
    let abi = check_usb_sound_table(now, base, off)?;
    // SAFETY: 위에서 자리·크기·모든 함수 칸이 이미지 안인 것을 확인한 표 (이미지는 풀지 않는다).
    let api: &'static UsbSoundApi = unsafe { &*(t as *const UsbSoundApi) };
    // SAFETY: 이름·장치 표가 이미지 안임을 위에서 확인 (장치 표가 비면 빈 조각)
    let (name, ids) = unsafe {
        let ids: &'static [PciId] = if api.ids_len == 0 { &[] } else { core::slice::from_raw_parts(api.ids, api.ids_len) };
        (core::str::from_utf8_unchecked(core::slice::from_raw_parts(api.name, api.name_len)), ids)
    };
    Ok(LoadedUsbSound { api, base: base as usize, image_size: info.image_size, abi, name, ids, relocs })
}

// ---------------------------------------------------------------- 호스트 다리

struct Cur {
    io: *mut (dyn UsbCtl + 'static),
    n: u32,
    start_ms: u32,
    over: bool,
    /// 허락하지 않아 막은 요청 수
    denied: u32,
}

/// 호스트 함수들이 되돌려 받는 상자 (`ctx` 가 이것을 가리킨다)
pub struct Bridge {
    cur: Cell<Option<Cur>>,
    fatal: Cell<bool>,
    /// 마지막 부름의 (보낸 제어 전송 수, 예산 넘음, 막은 수)
    last: Cell<(u32, bool, u32)>,
}

// SAFETY: 부팅 열거(메인 코어)와 소리 시작·끝·음 끄기(IO 코어)는 겹치지 않는다 (이 모듈의 약속: 한 번에 한 코어, 한 번에 한 부름).
unsafe impl Sync for Bridge {}

/// 요청을 허락하는가: 오디오 클래스 요청(인터페이스·끝점 대상)과 표준 SET_INTERFACE 뿐. 장치 설명·SET_CONFIGURATION·제조사 요청은 막는다.
pub const fn ctl_allowed(req_type: u8, req: u8, len: u16) -> bool {
    if len as usize > MAX_CTL_LEN {
        return false;
    }
    let class_req = req_type & 0x60 == 0x20 && matches!(req_type & 0x1F, 1 | 2);
    let set_interface = req_type == 0x01 && req == 11;
    class_req || set_interface
}

fn bridge<'a>(c: Ctx) -> &'a Bridge {
    // SAFETY: `UsbSoundBlock::open` 이 건 주소 — 블록이 살아 있는 동안 같은 자리
    unsafe { &*(c as *const Bridge) }
}

extern "efiapi" fn h_ctl(c: Ctx, req_type: u8, req: u8, value: u16, index: u16, buf: *mut u8, len: u16, timeout_ms: u32) -> i32 {
    let b = bridge(c);
    let Some(mut cur) = b.cur.take() else { return CTL_BUDGET };
    let r = if cur.over {
        CTL_BUDGET
    } else if !ctl_allowed(req_type, req, len) || (len > 0 && buf.is_null()) {
        cur.denied += 1;
        CTL_FORBIDDEN
    } else {
        // SAFETY: `call` 이 건 손잡이 (이 부름이 끝나기 전에 거둔다)
        let io = unsafe { &mut *cur.io };
        if cur.n >= MAX_CTL || io.ms().wrapping_sub(cur.start_ms) > MAX_WALL_MS {
            cur.over = true;
            CTL_BUDGET
        } else {
            cur.n += 1;
            // SAFETY: 블록이 준 읽고 쓸 수 있는 `len` 바이트 (널이면 길이 0)
            let data: &mut [u8] = if len == 0 { &mut [] } else { unsafe { core::slice::from_raw_parts_mut(buf, usize::from(len)) } };
            io.ctl(req_type, req, value, index, data, timeout_ms.min(drvabi::usbsound::CTL_TIMEOUT_MS))
        }
    };
    b.cur.set(Some(cur));
    r
}

extern "efiapi" fn h_ms(c: Ctx) -> u32 {
    let b = bridge(c);
    let Some(cur) = b.cur.take() else { return 0 };
    // SAFETY: `call` 이 건 손잡이
    let v = unsafe { &mut *cur.io }.ms();
    b.cur.set(Some(cur));
    v
}

extern "efiapi" fn h_log(_c: Ctx, _p: *const u8, _len: usize) {}

extern "efiapi" fn h_fatal(c: Ctx, _p: *const u8, _len: usize) {
    bridge(c).fatal.set(true);
}

/// 올린 USB 오디오 블록 하나. `open` 뒤에는 **자리가 바뀌면 안 된다** (블록이 호스트 표 주소를 기억한다) — 부르는 쪽은 `'static` 자리에 둔다.
pub struct UsbSoundBlock {
    api: &'static UsbSoundApi,
    host: UsbSoundHost,
    bridge: Bridge,
}

// SAFETY: 위 `Bridge` 와 같은 약속. 표는 이미지 안 상수.
unsafe impl Sync for UsbSoundBlock {}

impl UsbSoundBlock {
    pub fn new(api: &'static UsbSoundApi) -> Self {
        Self {
            api,
            host: UsbSoundHost {
                magic: HOST_MAGIC,
                abi_version: ABI_V1,
                size: core::mem::size_of::<UsbSoundHost>() as u32,
                _pad: 0,
                ctx: core::ptr::null_mut(),
                ctl: h_ctl,
                ms: h_ms,
                log: h_log,
                fatal: h_fatal,
                reserved: [0; 16],
            },
            bridge: Bridge { cur: Cell::new(None), fatal: Cell::new(false), last: Cell::new((0, false, 0)) },
        }
    }

    /// 블록에게 호스트 표·자료 파일을 건넨다 (장치는 아직 안 만짐). 자리가 `'static` 이어야 한다.
    pub fn open(&'static mut self, files: &DrvFiles) -> Result<&'static UsbSoundBlock, i32> {
        self.host.ctx = &self.bridge as *const Bridge as Ctx;
        let r = (self.api.open)(&self.host, files);
        if r != 0 {
            return Err(r);
        }
        Ok(self)
    }

    pub fn api(&self) -> &'static UsbSoundApi {
        self.api
    }

    /// 블록 안에서 패닉이 났었나 (그 뒤로는 안 부른다)
    pub fn is_dead(&self) -> bool {
        self.bridge.fatal.get()
    }

    /// 마지막 부름의 (보낸 제어 전송 수, 예산 넘음, 막은 요청 수)
    pub fn last(&self) -> (u32, bool, u32) {
        self.bridge.last.get()
    }

    /// 한 번 부르기: 예산을 걸고 `f` 를 부른 뒤 거둔다. 돌려주는 값 = (`f` 의 값, 예산을 넘겼나)
    fn call<R>(&self, io: &mut dyn UsbCtl, f: impl FnOnce() -> R) -> (R, bool) {
        // SAFETY: 이 부름이 끝나기 전에 아래에서 거둔다 — `io` 보다 오래 남지 않는다 (수명 지우기)
        let p: *mut (dyn UsbCtl + 'static) = unsafe { core::mem::transmute::<*mut dyn UsbCtl, *mut (dyn UsbCtl + 'static)>(io as *mut dyn UsbCtl) };
        let start_ms = io.ms();
        self.bridge.cur.set(Some(Cur { io: p, n: 0, start_ms, over: false, denied: 0 }));
        let r = f();
        let cur = self.bridge.cur.take();
        let (n, over, denied) = cur.map_or((0, true, 0), |c| (c.n, c.over, c.denied));
        self.bridge.last.set((n, over, denied));
        (r, over)
    }

    fn plan(&self, dev: &UsbDevInfo, cfg: &[u8], io: &mut dyn UsbCtl, out: &mut UsbSoundPlan) -> BlockResult {
        if self.is_dead() {
            return BlockResult::Failed;
        }
        let mut p = UsbSoundPlan::default();
        let (r, over) = self.call(io, || (self.api.plan)(dev, cfg.as_ptr(), cfg.len(), &mut p));
        if self.is_dead() || over {
            return BlockResult::Failed;
        }
        match r {
            PLAN_OK => {
                *out = p;
                BlockResult::Done
            }
            PLAN_NOT_MINE => BlockResult::NotMine,
            _ => BlockResult::Failed,
        }
    }

    fn start(&self, p: &UsbSoundPlan, io: &mut dyn UsbCtl) -> Option<u32> {
        if self.is_dead() {
            return None;
        }
        let (r, over) = self.call(io, || (self.api.start)(p));
        (!self.is_dead() && !over && r >= 1 && r <= i64::from(u32::MAX)).then_some(r as u32)
    }

    fn stop(&self, p: &UsbSoundPlan, io: &mut dyn UsbCtl) -> bool {
        if self.is_dead() {
            return false;
        }
        let (r, over) = self.call(io, || (self.api.stop)(p));
        !self.is_dead() && !over && r == 0
    }

    fn mute(&self, p: &UsbSoundPlan, on: bool, io: &mut dyn UsbCtl) -> Option<bool> {
        if self.is_dead() {
            return None;
        }
        let (r, over) = self.call(io, || (self.api.mute)(p, u32::from(on)));
        if self.is_dead() || over || !(0..=1).contains(&r) { None } else { Some(r == 1) }
    }
}

/// 한 PC 에서 같이 올려 둘 USB 오디오 블록 수
pub const SET_MAX: usize = 4;

/// 묶음의 한 칸: 올린 블록과 그 `Ids=`
#[derive(Clone, Copy)]
pub struct SetEntry {
    pub ids: UsbMatch,
    pub block: &'static UsbSoundBlock,
}

/// 결과 세는 칸 (PC 기억에 적을 근거 — 다른 코어가 읽으므로 원자값)
#[derive(Default)]
pub struct Tally {
    /// 블록이 계획을 줘서 쓰는 중인 장치 수 / 블록이 실패해 내장 해석으로 간 수
    pub plan_ok: AtomicU32,
    pub plan_fail: AtomicU32,
    /// 블록 시작 순서 성공·실패 (실패하면 내장 시작 순서로)
    pub start_ok: AtomicU32,
    pub start_fail: AtomicU32,
    /// 계획 검사(`plan_sane`)에서 거부된 수 (호스트가 세어 준다)
    pub plan_refused: AtomicU32,
}

/// USB 오디오 블록 여럿을 `io-usb` 갈고리 하나로 묶는다 (칸은 만든 뒤 바뀌지 않는다).
pub struct UsbSoundSet {
    entries: [Option<SetEntry>; SET_MAX],
    n: usize,
    guard: Option<&'static dyn TryGuard>,
    /// 부팅 열거 중인가 — 이 동안의 `plan` 만 "시도 중" 표시·감시 타이머 안에서 부른다 (IO 코어에서는 펌웨어를 부르지 않는다)
    boot: core::sync::atomic::AtomicBool,
    pub tally: Tally,
}

// SAFETY: 칸은 만든 뒤 바뀌지 않고, 블록 상자는 한 번에 한 부름만 받는다.
unsafe impl Sync for UsbSoundSet {}

impl UsbSoundSet {
    pub fn new(guard: Option<&'static dyn TryGuard>) -> Self {
        Self { entries: [None; SET_MAX], n: 0, guard, boot: core::sync::atomic::AtomicBool::new(true), tally: Tally::default() }
    }

    /// 블록을 더한다 (칸 번호, 가득 차면 `None`)
    pub fn push(&mut self, ids: UsbMatch, block: &'static UsbSoundBlock) -> Option<usize> {
        let slot = self.entries.get_mut(self.n)?;
        *slot = Some(SetEntry { ids, block });
        self.n += 1;
        Some(self.n - 1)
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// 부팅 열거가 끝났다 (이 뒤의 `plan` 은 표시·감시 타이머 없이 — 핫플러그는 IO 코어에서 불릴 수 있다)
    pub fn boot_done(&self) {
        self.boot.store(false, Ordering::Release);
    }

    fn slot_of(&self, p: &UsbSoundPlan) -> Option<&'static UsbSoundBlock> {
        let i = (p.host_tag as usize).checked_sub(1)?;
        self.entries.get(i)?.as_ref().map(|e| e.block)
    }

    /// 호스트(`io-usb`)가 계획 검사에서 거부했다고 알린다 (기록용)
    fn note_refused_inner(&self) {
        self.tally.plan_refused.fetch_add(1, Ordering::Relaxed);
        self.tally.plan_fail.fetch_add(1, Ordering::Relaxed);
    }
}

impl UsbSoundHook for UsbSoundSet {
    fn plan(&self, dev: &UsbDevInfo, cfg: &[u8], io: &mut dyn UsbCtl, out: &mut UsbSoundPlan) -> BlockResult {
        for (i, e) in self.entries[..self.n].iter().enumerate() {
            let Some(e) = e else { continue };
            if e.ids.matches(dev.vid, dev.pid, cfg).is_none() {
                continue; // 이 장치 것이 아님 — 블록 코드는 부르지 않는다
            }
            let guarded = self.boot.load(Ordering::Acquire);
            if guarded && let Some(g) = self.guard {
                g.enter();
            }
            let r = e.block.plan(dev, cfg, io, out);
            if guarded && let Some(g) = self.guard {
                g.leave();
            }
            match r {
                BlockResult::Done => {
                    out.host_tag = i as u32 + 1;
                    self.tally.plan_ok.fetch_add(1, Ordering::Relaxed);
                    return BlockResult::Done;
                }
                BlockResult::Failed => {
                    self.tally.plan_fail.fetch_add(1, Ordering::Relaxed);
                    return BlockResult::Failed;
                }
                BlockResult::NotMine => {}
            }
        }
        BlockResult::NotMine
    }

    fn start(&self, plan: &UsbSoundPlan, io: &mut dyn UsbCtl) -> Option<u32> {
        let r = self.slot_of(plan)?.start(plan, io);
        let t = if r.is_some() { &self.tally.start_ok } else { &self.tally.start_fail };
        t.fetch_add(1, Ordering::Relaxed);
        r
    }

    fn stop(&self, plan: &UsbSoundPlan, io: &mut dyn UsbCtl) -> bool {
        self.slot_of(plan).is_some_and(|b| b.stop(plan, io))
    }

    fn refused(&self) {
        self.note_refused_inner();
    }

    fn mute(&self, plan: &UsbSoundPlan, on: bool, io: &mut dyn UsbCtl) -> Option<bool> {
        self.slot_of(plan)?.mute(plan, on, io)
    }
}

// 기록용 값 (`CTL_DEV_BASE` 를 시험에서 쓴다)
const _: i32 = CTL_DEV_BASE;

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use drv_usbaudio_v1::abi::TABLE;
    use drv_usbaudio_v1::fixtures::*;
    use io_usb::audioblk::{CtlBridge, MsClock, plan_from_fn, plan_to_fn};
    use std::sync::Mutex;
    use std::vec;
    use std::vec::Vec;
    use usb_host::desc::Setup;
    use usb_host::uac::{self, Control, rate3};

    /// 블록 상태(호스트 표 주소)가 정적 하나라 시험은 한 번에 하나씩
    static SERIAL: Mutex<()> = Mutex::new(());

    /// `usb-host` 시험의 가짜 오디오 장치 (UAC1·UAC2) — 내장 길(`Control`)과 블록 길(`UsbCtl`) 둘 다 이 하나로 받는다
    #[derive(Clone)]
    struct FakeDev {
        log: Vec<Setup>,
        rate: u32,
        accepts: Vec<u32>,
        range: Vec<u8>,
        alt: (u8, u8),
        stall_rate: bool,
        muted: Vec<(u8, u8, u8)>,
        /// 시계 (ms) — 한 번 읽을 때마다 `tick` 만큼 흐름
        now: u32,
        tick: u32,
    }

    impl FakeDev {
        fn new(accepts: &[u32]) -> Self {
            let mut range = (accepts.len() as u16).to_le_bytes().to_vec();
            for &r in accepts {
                for v in [r, r, 0] {
                    range.extend_from_slice(&v.to_le_bytes());
                }
            }
            Self { log: Vec::new(), rate: 0, accepts: accepts.to_vec(), range, alt: (0xFF, 0xFF), stall_rate: false, muted: Vec::new(), now: 0, tick: 0 }
        }
        fn set_rate(&mut self, r: u32) {
            if let Some(&a) = self.accepts.iter().min_by_key(|&&a| a.abs_diff(r)) {
                self.rate = a;
            }
        }
    }

    impl Control for FakeDev {
        fn out(&mut self, s: Setup, data: &[u8]) -> Result<(), u8> {
            self.log.push(s);
            let wlen = usize::from(u16::from_le_bytes([s[6], s[7]]));
            assert_eq!(wlen, data.len(), "wLength 와 데이터 길이");
            match (s[0], s[1], s[3]) {
                (0x01, 11, _) => self.alt = (s[4], s[2]),
                (0x22, 0x01, 0x01) | (0x21, 0x01, 0x01) if s[5] != 2 && s[5] != 11 && s[2] == 0 => {
                    if self.stall_rate {
                        return Err(6);
                    }
                    let mut b = [0u8; 4];
                    b[..data.len()].copy_from_slice(data);
                    self.set_rate(u32::from_le_bytes(b));
                }
                (0x21, 0x01, 0x01) if s[5] == 2 => self.muted.push((s[5], s[2], data[0])),
                _ => {}
            }
            Ok(())
        }
        fn inp(&mut self, s: Setup, buf: &mut [u8]) -> Result<(), u8> {
            self.log.push(s);
            match (s[0], s[1]) {
                (0xA1, 0x02) if self.range.len() >= buf.len() => buf.copy_from_slice(&self.range[..buf.len()]),
                (0xA1, 0x01) => buf.copy_from_slice(&self.rate.to_le_bytes()),
                (0xA2, 0x81) => buf.copy_from_slice(&rate3(self.rate)),
                _ => return Err(6),
            }
            Ok(())
        }
    }
    impl MsClock for FakeDev {
        fn ms(&mut self) -> u32 {
            self.now += self.tick;
            self.now
        }
    }

    /// 블록 길에 쓰는 어댑터: `CtlBridge` 가 그대로 `Control` 을 `UsbCtl` 로 바꿔 준다 (진짜 호스트도 같은 어댑터)
    fn io(d: &mut FakeDev) -> CtlBridge<'_, FakeDev> {
        CtlBridge(d)
    }

    fn leak_block() -> &'static UsbSoundBlock {
        let b: &'static mut UsbSoundBlock = std::boxed::Box::leak(std::boxed::Box::new(UsbSoundBlock::new(&TABLE.0)));
        let files = std::boxed::Box::leak(std::boxed::Box::new(DrvFiles { count: 0, _pad: 0, files: [drvabi::FileRef { ptr: core::ptr::null(), len: 0 }; drvabi::MAX_FILES] }));
        b.open(files).expect("open")
    }

    fn set_of(b: &'static UsbSoundBlock, ids: &str) -> UsbSoundSet {
        let mut s = UsbSoundSet::new(None);
        s.push(UsbMatch::parse(ids.as_bytes()), b).unwrap();
        s
    }

    const DEV: UsbDevInfo = UsbDevInfo { vid: 0x1234, pid: 0x5678, bcd_usb: 0x200, speed: 3, _pad: 0, reserved: [0; 4] };

    #[test]
    fn ids_forms_parse_and_match() {
        let t = "[Block]\nName=USBAUDIO\nClass=SOUND\nIds=USBCLASS:01/02, USB:046D:0A38,10EC:0298,USBCLASS:03\nData=\n";
        let m = UsbMatch::parse(t.as_bytes());
        assert_eq!((m.n_dev, m.n_cls), (1, 2));
        assert_eq!(m.dev[0], (0x046D, 0x0A38));
        assert_eq!(m.cls[..2], [(1, 2), (3, 0xFF)]);
        assert!(m.is_usb());
        assert!(!UsbMatch::parse(b"[Block]\nIds=10EC:0298\n").is_usb(), "HDA 코덱 블록은 USB 칸이 없다");
        assert!(!UsbMatch::parse(b"[Block]\nIds=USB:xyz:1,USBCLASS:zz\n").is_usb(), "깨진 칸은 버린다");
        let cfg = uac1_speaker();
        assert_eq!(m.matches(1, 2, &cfg), Some(Hit::Class));
        assert_eq!(m.matches(0x046D, 0x0A38, &[]), Some(Hit::Device), "콕 집으면 서술자와 상관없이");
        assert_eq!(m.matches(1, 2, &iface(0, 0, 0, 1, 0)[..]), None, "(9 바이트 인터페이스 하나 — 분류 01/01 이라 02 가 아님)");
        assert_eq!(UsbMatch::parse(b"Ids=USBCLASS:01/02").matches(1, 2, &[9, 4, 0, 0, 0, 1, 2, 0, 0]), Some(Hit::Class));
        assert_eq!(UsbMatch::parse(b"Ids=USBCLASS:01/02").matches(1, 2, &[9, 4, 0, 0, 0, 8, 6, 80, 0]), None, "저장장치");
        // 깨진 서술자도 멈추지 않는다
        for n in 0..cfg.len() {
            let _ = m.matches(1, 2, &cfg[..n]);
        }
    }

    #[test]
    fn ctl_filter_allows_only_audio_class_and_set_interface() {
        assert!(ctl_allowed(0x21, 1, 4) && ctl_allowed(0xA1, 2, 98) && ctl_allowed(0x22, 1, 3) && ctl_allowed(0xA2, 0x81, 3));
        assert!(ctl_allowed(0x01, 11, 0), "SET_INTERFACE");
        assert!(!ctl_allowed(0x00, 9, 0), "SET_CONFIGURATION 은 호스트만");
        assert!(!ctl_allowed(0x80, 6, 18), "GET_DESCRIPTOR");
        assert!(!ctl_allowed(0x40, 0xA0, 0), "제조사 요청");
        assert!(!ctl_allowed(0x23, 1, 0), "클래스 요청이어도 대상이 인터페이스·끝점이 아니면");
        assert!(!ctl_allowed(0x21, 1, 129), "데이터 128 바이트 초과");
        assert!(!ctl_allowed(0x02, 1, 0), "표준 CLEAR_FEATURE 도 막음");
    }

    /// 내장 길 한 번 돌리기: (계획 칸, 요청 열)
    fn builtin(cfg: &[u8], dev: &mut FakeDev) -> (UsbSoundPlan, Vec<Setup>, uac::AudioFn, uac::Plan) {
        let f = uac::find_audio(cfg).unwrap();
        let p = uac::plan(&f, dev).unwrap();
        (plan_from_fn(&f, &p), core::mem::take(&mut dev.log), f, p)
    }

    #[test]
    fn block_path_equals_builtin_path_on_fixtures() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let b = leak_block();
        let set = set_of(b, "Ids=USBCLASS:01/02");
        let cases: [(&str, Vec<u8>, FakeDev); 10] = [
            ("dongle 44.1k+48k (ESSAGER-like)", uac1_usb_dongle(&[44_100, 48_000], false), FakeDev::new(&[44_100, 48_000])),
            ("dongle 44.1k-only endpoint", uac1_usb_dongle(&[44_100], false), FakeDev::new(&[44_100])),
            ("dongle with HID buttons", uac1_usb_dongle(&[44_100, 48_000], true), FakeDev::new(&[44_100, 48_000])),
            ("dongle 48k-only", uac1_usb_dongle(&[48_000], false), FakeDev::new(&[48_000])),
            ("uac1 speaker 48k", uac1_speaker(), FakeDev::new(&[44_100, 48_000])),
            ("uac1 speaker only 44.1k", uac1_speaker(), FakeDev::new(&[44_100])),
            ("uac1 fixed-rate (STALL on rate)", uac1_speaker(), {
                let mut d = FakeDev::new(&[48_000]);
                d.stall_rate = true;
                d.rate = 48_000;
                d
            }),
            ("uac2 44.1k only", uac2_hs(), FakeDev::new(&[44_100])),
            ("uac2 48k+96k", uac2_hs(), FakeDev::new(&[48_000, 96_000])),
            ("uac2 clock range unreadable", uac2_hs(), FakeDev::new(&[])),
        ];
        for (name, cfg, dev0) in cases {
            // --- 내장 길
            let mut a = dev0.clone();
            let (want, a_log, f, p) = builtin(&cfg, &mut a);
            let a_rate = uac::start(&f, &p, &mut a).unwrap();
            let a_start_log = core::mem::take(&mut a.log);
            let a_mute = uac::mute(&f, &p, true, &mut a);
            let a_mute_log = core::mem::take(&mut a.log);
            assert!(uac::stop(&f, &p, &mut a).is_ok());
            let a_stop_log = core::mem::take(&mut a.log);
            // --- 블록 길 (진짜 블록 코드 + 이 관리자 다리)
            let mut d = dev0.clone();
            let mut got = UsbSoundPlan::default();
            assert_eq!(set.plan(&DEV, &cfg, &mut io(&mut d), &mut got), BlockResult::Done, "{name}");
            assert_eq!(core::mem::take(&mut d.log), a_log, "{name}: 협상 요청 열이 같다");
            assert_eq!(got.host_tag, 1);
            got.host_tag = 0;
            assert_eq!(got, want, "{name}: 계획이 같다");
            // 호스트가 계획을 검사해 내장이 쓰는 모양으로 바꾼 것도 내장이 직접 해석한 것과 같다
            let (f2, p2) = plan_to_fn(&{
                let mut g = got;
                g.host_tag = 1;
                g
            })
            .unwrap();
            assert_eq!((f2.alt(&p2.choice).ep, f2.alt(&p2.choice).max_packet, f2.pcm(&p2.choice)), (f.alt(&p.choice).ep, f.alt(&p.choice).max_packet, f.pcm(&p.choice)), "{name}");
            assert_eq!((p2.choice.rate, p2.choice.exact, p2.clock, p2.selector, p2.mute), (p.choice.rate, p.choice.exact, p.clock, p.selector, p.mute), "{name}");
            let mut planned = got;
            planned.host_tag = 1;
            assert_eq!(set.start(&planned, &mut io(&mut d)), Some(a_rate), "{name}: 시작 표본율");
            assert_eq!(core::mem::take(&mut d.log), a_start_log, "{name}: 시작 요청 열");
            assert_eq!(set.mute(&planned, true, &mut io(&mut d)), Some(a_mute), "{name}: 음 끄기");
            assert_eq!(core::mem::take(&mut d.log), a_mute_log, "{name}");
            assert!(set.stop(&planned, &mut io(&mut d)));
            assert_eq!(core::mem::take(&mut d.log), a_stop_log, "{name}: 멈춤");
            assert_eq!(d.alt, a.alt, "{name}: 대체 설정 0 으로");
            assert_eq!(d.muted, a.muted, "{name}");
        }
    }

    #[test]
    fn dongle_plans_and_classification() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let b = leak_block();
        let set = set_of(b, "Ids=USBCLASS:01/02");
        for (rates, want_rate, exact) in [(vec![44_100u32, 48_000], 48_000u32, true), (vec![44_100], 44_100, false)] {
            let cfg = uac1_usb_dongle(&rates, true);
            // 새로 꽂힌 장치 분류: HID 단추가 함께 있어도 패드가 아니라 USB 오디오
            assert_eq!(usb_host::hotplug::classify(&cfg), usb_host::hotplug::NewDev::Audio);
            let mut d = FakeDev::new(&rates);
            let mut out = UsbSoundPlan::default();
            assert_eq!(set.plan(&DEV, &cfg, &mut io(&mut d), &mut out), BlockResult::Done);
            assert_eq!((out.version, out.iface, out.alt, out.ep, out.rate, out.channels, out.bits), (1, 1, 1, 1, want_rate, 2, 16));
            assert_eq!(out.flags & drvabi::usbsound::F_EXACT != 0, exact);
            assert!(out.flags & drvabi::usbsound::F_SR_CONTROL != 0, "표본율 컨트롤");
            assert_eq!((out.mute_unit, out.mute_bits), (2, 1), "기능 단위 마스터 음 끄기");
            assert!(plan_to_fn(&out).is_ok());
        }
        // 마이크뿐인 서술자·저장장치는 오디오로 분류하지 않는다
        assert_ne!(usb_host::hotplug::classify(&uac1_microphone()), usb_host::hotplug::NewDev::Audio);
    }

    #[test]
    fn packet_schedule_inputs_are_identical() {
        // 등시성 일정은 내장 코드가 짠다 — 블록 길로 얻은 `AudioFn`·`Plan` 으로 만든 `IsoCfg`·`Pcm` 이 내장 길과 같은 숫자인지
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let b = leak_block();
        let set = set_of(b, "Ids=USBCLASS:01/02");
        for (cfg, accepts) in [(uac1_speaker(), vec![48_000u32]), (uac2_hs(), vec![48_000, 96_000]), (uac2_hs(), vec![44_100])] {
            let mut a = FakeDev::new(&accepts);
            let (_, _, f, p) = builtin(&cfg, &mut a);
            let mut d = FakeDev::new(&accepts);
            let mut got = UsbSoundPlan::default();
            assert_eq!(set.plan(&DEV, &cfg, &mut io(&mut d), &mut got), BlockResult::Done);
            let (f2, p2) = plan_to_fn(&got).unwrap();
            for speed_ival in [1u8, 4] {
                let (x, y) = (f.alt(&p.choice), f2.alt(&p2.choice));
                let c1 = usb_host::isoch::IsoCfg::new(x.max_packet, x.burst, x.mult, usb_host::ctx::isoch_interval(usb_host::ctx::Speed::High, x.interval.max(speed_ival)), 8_000, 2_000);
                let c2 = usb_host::isoch::IsoCfg::new(y.max_packet, y.burst, y.mult, usb_host::ctx::isoch_interval(usb_host::ctx::Speed::High, y.interval.max(speed_ival)), 8_000, 2_000);
                assert_eq!((c1.depth, c1.ioc_every, c1.max_payload()), (c2.depth, c2.ioc_every, c2.max_payload()));
            }
            assert_eq!((f.alt(&p.choice).fb, f2.alt(&p2.choice).fb, f.alt(&p.choice).sync), (f2.alt(&p2.choice).fb, f.alt(&p.choice).fb, f2.alt(&p2.choice).sync));
        }
    }

    #[test]
    fn microphone_is_not_mine_and_unmatched_device_never_calls_block() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let b = leak_block();
        let set = set_of(b, "Ids=USBCLASS:01/02");
        let mut d = FakeDev::new(&[48_000]);
        let mut out = UsbSoundPlan::default();
        assert_eq!(set.plan(&DEV, &uac1_microphone(), &mut io(&mut d), &mut out), BlockResult::NotMine);
        // `Ids=` 가 맞지 않는 장치 (저장장치 서술자): 블록 코드를 부르지 않는다 (요청 0 개, 결과도 안 셈)
        let before = set.tally.plan_ok.load(Ordering::Relaxed) + set.tally.plan_fail.load(Ordering::Relaxed);
        assert_eq!(set.plan(&DEV, &[9, 2, 0x12, 0, 1, 1, 0, 0x80, 50, 9, 4, 0, 0, 2, 8, 6, 0x50, 0, 7, 5, 0x81, 2, 0, 2, 0, 7, 5, 2, 2, 0, 2, 0], &mut io(&mut d), &mut out), BlockResult::NotMine);
        assert_eq!(set.tally.plan_ok.load(Ordering::Relaxed) + set.tally.plan_fail.load(Ordering::Relaxed), before);
        assert!(d.log.is_empty());
        // 장치를 콕 집은 `Ids=` 도 같은 서술자를 같은 결과로
        let set2 = set_of(b, "Ids=USB:1234:5678");
        assert_eq!(set2.plan(&DEV, &uac1_speaker(), &mut io(&mut d), &mut out), BlockResult::Done);
        assert_eq!(set2.plan(&UsbDevInfo { pid: 1, ..DEV }, &uac1_speaker(), &mut io(&mut d), &mut out), BlockResult::NotMine, "다른 pid");
    }

    #[test]
    fn budget_overrun_and_forbidden_requests_fail_into_builtin() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let b = leak_block();
        let set = set_of(b, "Ids=USBCLASS:01/02");
        // 시계가 확확 흘러(요청마다 1 초) 벽시계 예산을 넘긴다: UAC2 협상의 둘째 요청부터 -1 → RANGE 를 못 읽어도 계획은 되지만 **예산 넘음 = 실패** 로 본다
        let mut d = FakeDev::new(&[48_000]);
        d.tick = 1_000;
        let mut out = UsbSoundPlan::default();
        assert_eq!(set.plan(&DEV, &uac2_hs(), &mut io(&mut d), &mut out), BlockResult::Failed);
        assert_eq!(b.last().1, true, "예산 넘음");
        // 시작도 마찬가지: 실패 → None (호스트가 내장 시작 순서로)
        let mut ok = FakeDev::new(&[48_000]);
        let mut planned = UsbSoundPlan::default();
        assert_eq!(set.plan(&DEV, &uac2_hs(), &mut io(&mut ok), &mut planned), BlockResult::Done);
        let mut slow = FakeDev::new(&[48_000]);
        slow.tick = 1_000;
        assert_eq!(set.start(&planned, &mut io(&mut slow)), None);
        assert!(set.tally.start_fail.load(Ordering::Relaxed) >= 1);
    }

    /// 나쁜 블록: 허락 안 된 요청(장치 서술자 읽기·SET_CONFIGURATION)을 계속 보내고, 무한 요청을 시도한다
    mod bad {
        use super::*;
        use core::sync::atomic::AtomicPtr;
        pub static HOST: AtomicPtr<UsbSoundHost> = AtomicPtr::new(core::ptr::null_mut());
        pub static DENIED: AtomicU32 = AtomicU32::new(0);
        pub static GOT_BUDGET: AtomicU32 = AtomicU32::new(0);
        pub static MODE: AtomicU32 = AtomicU32::new(0);
        pub extern "efiapi" fn open(h: *const UsbSoundHost, _f: *const DrvFiles) -> i32 {
            HOST.store(h as *mut _, Ordering::Release);
            0
        }
        pub extern "efiapi" fn plan(_d: *const UsbDevInfo, _c: *const u8, _n: usize, out: *mut UsbSoundPlan) -> i32 {
            let h = unsafe { &*HOST.load(Ordering::Acquire) };
            let mut b = [0u8; 18];
            for (rt, rq) in [(0x80u8, 6u8), (0x00, 9), (0x40, 0xA0)] {
                if (h.ctl)(h.ctx, rt, rq, 0, 0, b.as_mut_ptr(), 18, 100) == CTL_FORBIDDEN {
                    DENIED.fetch_add(1, Ordering::Relaxed);
                }
            }
            if MODE.load(Ordering::Relaxed) == 1 {
                // 무한 요청 시도: 호스트는 24 번 뒤 -1 을 돌려준다 (블록이 이 값을 무시하고 계속 돌지 않는 한 끝난다)
                for _ in 0..10_000 {
                    if (h.ctl)(h.ctx, 0x21, 1, 0, 0, b.as_mut_ptr(), 1, 100) == CTL_BUDGET {
                        GOT_BUDGET.fetch_add(1, Ordering::Relaxed);
                        break;
                    }
                }
                // 예산이 넘었는데도 성공이라고 우긴다
                unsafe { out.write(UsbSoundPlan { version: 1, config_value: 1, ..UsbSoundPlan::default() }) };
                return PLAN_OK;
            }
            if MODE.load(Ordering::Relaxed) == 2 {
                // 이상한 계획 (끝점 0)
                unsafe { out.write(UsbSoundPlan { version: 1, config_value: 1, ..UsbSoundPlan::default() }) };
                return PLAN_OK;
            }
            PLAN_NOT_MINE
        }
        pub extern "efiapi" fn start(_p: *const UsbSoundPlan) -> i64 {
            48_000
        }
        pub extern "efiapi" fn stop(_p: *const UsbSoundPlan) -> i32 {
            0
        }
        pub extern "efiapi" fn mute(_p: *const UsbSoundPlan, _on: u32) -> i32 {
            7
        }
    }


    fn bad_api() -> &'static UsbSoundApi {
        static NAME: &str = "bad";
        let a = std::boxed::Box::leak(std::boxed::Box::new(UsbSoundApi {
            magic: DRV_MAGIC,
            abi_version: ABI_V1,
            size: core::mem::size_of::<UsbSoundApi>() as u32,
            class: CLASS_SOUND,
            drv_version: 1,
            _pad: 0,
            name: NAME.as_ptr(),
            name_len: NAME.len(),
            ids: core::ptr::null(),
            ids_len: 0,
            bar: 0,
            dma_below_4g: 0,
            bar_uc_bytes: 0,
            dma_bytes: 0,
            variant: VARIANT_USB_AUDIO,
            _vpad: 0,
            open: bad::open,
            plan: bad::plan,
            start: bad::start,
            stop: bad::stop,
            mute: bad::mute,
            reserved: [0; 16],
        }));
        a
    }

    #[test]
    fn bad_block_is_confined() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let blk: &'static mut UsbSoundBlock = std::boxed::Box::leak(std::boxed::Box::new(UsbSoundBlock::new(bad_api())));
        let files = std::boxed::Box::leak(std::boxed::Box::new(DrvFiles { count: 0, _pad: 0, files: [drvabi::FileRef { ptr: core::ptr::null(), len: 0 }; drvabi::MAX_FILES] }));
        let blk = blk.open(files).unwrap();
        let set = set_of(blk, "Ids=USBCLASS:01/02");
        let mut d = FakeDev::new(&[48_000]);
        let mut out = UsbSoundPlan::default();
        // 허락 안 된 요청은 장치에 닿지 않는다
        bad::MODE.store(0, Ordering::Relaxed);
        assert_eq!(set.plan(&DEV, &uac1_speaker(), &mut io(&mut d), &mut out), BlockResult::NotMine);
        assert_eq!(bad::DENIED.load(Ordering::Relaxed), 3);
        assert!(d.log.is_empty(), "막은 요청은 장치에 안 보냄");
        assert_eq!(blk.last().2, 3);
        // 예산 넘김 → 성공이라 우겨도 실패
        bad::MODE.store(1, Ordering::Relaxed);
        assert_eq!(set.plan(&DEV, &uac1_speaker(), &mut io(&mut d), &mut out), BlockResult::Failed);
        assert_eq!(bad::GOT_BUDGET.load(Ordering::Relaxed), 1);
        assert_eq!(d.log.len(), MAX_CTL as usize, "장치에 닿은 요청은 예산 24 번까지");
        // 음 끄기가 이상한 값(7)을 돌려줌 → None (호스트가 내장으로)
        let planned = UsbSoundPlan { host_tag: 1, ..UsbSoundPlan::default() };
        assert_eq!(set.mute(&planned, true, &mut io(&mut d)), None);
        // 이상한 계획은 호스트 검사가 거른다 (끝점 0)
        bad::MODE.store(2, Ordering::Relaxed);
        assert_eq!(set.plan(&DEV, &uac1_speaker(), &mut io(&mut d), &mut out), BlockResult::Done);
        assert!(plan_to_fn(&out).is_err(), "검사가 거부 → 호스트는 내장 해석");
    }

    #[test]
    fn table_check_rejects_wrong_tables() {
        // 진짜 표를 한 덩어리 메모리에 놓고 (함수 주소는 이 프로세스 주소라 이미지 안이 아님) 규칙만 확인: 머리 규칙은 따로 만든 이미지로
        let mut img = std::vec![0u8; 4096];
        let base = img.as_ptr() as u64;
        let name = b"x";
        img[1024..1025].copy_from_slice(name);
        let put32 = |img: &mut Vec<u8>, o: usize, v: u32| img[o..o + 4].copy_from_slice(&v.to_le_bytes());
        let put64 = |img: &mut Vec<u8>, o: usize, v: u64| img[o..o + 8].copy_from_slice(&v.to_le_bytes());
        let off = 256;
        put32(&mut img, off, DRV_MAGIC);
        put32(&mut img, off + 4, 1);
        put32(&mut img, off + 8, core::mem::size_of::<UsbSoundApi>() as u32);
        put32(&mut img, off + 12, CLASS_SOUND);
        put64(&mut img, off + 24, base + 1024);
        put64(&mut img, off + 32, 1);
        put64(&mut img, off + 40, base + 1024); // ids (빈 표)
        put64(&mut img, off + 48, 0);
        put32(&mut img, off + HEADER, VARIANT_USB_AUDIO);
        for i in 0..USB_SOUND_FNS {
            put64(&mut img, off + USB_SOUND_FN_OFF + 8 * i, base + 2048 + i as u64);
        }
        assert_eq!(check_usb_sound_table(&img, base, off), Ok(1));
        let mut bad = img.clone();
        put32(&mut bad, off + HEADER, 0x1234_5678);
        assert_eq!(check_usb_sound_table(&bad, base, off), Err(LoadErr::Table("variant")), "HDA 코덱 표나 다른 표는 거절");
        let mut bad = img.clone();
        put32(&mut bad, off + 12, drvabi::CLASS_WIFI);
        assert!(matches!(check_usb_sound_table(&bad, base, off), Err(LoadErr::Class { .. })));
        let mut bad = img.clone();
        put64(&mut bad, off + USB_SOUND_FN_OFF + 16, 0);
        assert_eq!(check_usb_sound_table(&bad, base, off), Err(LoadErr::Table("fn")));
        let mut bad = img.clone();
        put32(&mut bad, off + 56, 1);
        assert_eq!(check_usb_sound_table(&bad, base, off), Err(LoadErr::Table("bar")), "MMIO 요구가 있으면 거절");
        let mut bad = img.clone();
        put32(&mut bad, off + 8, 100);
        assert_eq!(check_usb_sound_table(&bad, base, off), Err(LoadErr::Table("size")));
        // HDA 코덱 블록이 USB 표 검사를 통과하지 못한다 (함수 칸 자리에 주소가 있음 — variant 자리)
        let mut hda = img.clone();
        put64(&mut hda, off + HEADER, base + 2048);
        assert_eq!(check_usb_sound_table(&hda, base, off), Err(LoadErr::Table("variant")));
    }

    /// 진짜 USBAUDIO_v1.DRV 를 PE 적재기로 올려 서술자 → 계획 → 시작을 돌린다. 파일: 환경 변수 `USBSOUND_DRV_FILE`, 없으면 빌드 폴더(`무선랜에 관한 모든것\블록\SOUND\USBAUDIO\`), 둘 다 없으면 건너뜀.
    #[cfg(windows)]
    #[test]
    fn real_drv_file_loads_and_matches_builtin() {
        unsafe extern "system" {
            fn VirtualAlloc(addr: *mut core::ffi::c_void, size: usize, ty: u32, prot: u32) -> *mut core::ffi::c_void;
        }
        fn exec_mem(n: usize) -> &'static mut [u8] {
            // SAFETY: 새 실행 가능 페이지 (풀지 않음)
            let p = unsafe { VirtualAlloc(core::ptr::null_mut(), n, 0x3000, 0x40) } as *mut u8;
            assert!(!p.is_null());
            unsafe { core::slice::from_raw_parts_mut(p, n) }
        }
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let path = std::env::var("USBSOUND_DRV_FILE").unwrap_or_else(|_| "H:\\msx\\NEWmsx\\무선랜에 관한 모든것\\블록\\SOUND\\USBAUDIO\\USBAUDIO_v1.DRV".into());
        let Ok(img) = std::fs::read(&path) else {
            std::eprintln!("(건너뜀: {path} 없음)");
            return;
        };
        let img: &'static [u8] = std::boxed::Box::leak(img.into_boxed_slice());
        let info = pe::parse(img).expect("pe");
        let l = unsafe { load_usb_sound(img, exec_mem(info.image_size)) }.expect("load_usb_sound");
        assert_eq!((l.name, l.ids.len(), l.api.class, l.api.drv_version), ("USB Audio Class 1/2 playback setup", 0, CLASS_SOUND, 1));
        // HDA 소리 적재기는 이 파일을 받지 않는다 (표가 다름)
        let e = unsafe { crate::sound::load_sound(img, exec_mem(info.image_size)) };
        assert!(e.is_err(), "HDA 소리 표 검사는 USB 표를 거절");
        let b: &'static mut UsbSoundBlock = std::boxed::Box::leak(std::boxed::Box::new(UsbSoundBlock::new(l.api)));
        let files = std::boxed::Box::leak(std::boxed::Box::new(DrvFiles { count: 0, _pad: 0, files: [drvabi::FileRef { ptr: core::ptr::null(), len: 0 }; drvabi::MAX_FILES] }));
        let b = b.open(files).unwrap();
        let set = set_of(b, "Ids=USBCLASS:01/02");
        for (cfg, accepts) in [(uac1_speaker(), vec![44_100u32, 48_000]), (uac2_hs(), vec![44_100]), (uac2_hs(), vec![48_000, 96_000])] {
            let mut a = FakeDev::new(&accepts);
            let (want, a_log, f, p) = builtin(&cfg, &mut a);
            let a_rate = uac::start(&f, &p, &mut a).unwrap();
            let mut d = FakeDev::new(&accepts);
            let mut got = UsbSoundPlan::default();
            assert_eq!(set.plan(&DEV, &cfg, &mut io(&mut d), &mut got), BlockResult::Done);
            assert_eq!(core::mem::take(&mut d.log), a_log);
            got.host_tag = 0;
            assert_eq!(got, want);
            got.host_tag = 1;
            assert_eq!(set.start(&got, &mut io(&mut d)), Some(a_rate));
        }
        let mut d = FakeDev::new(&[48_000]);
        let mut out = UsbSoundPlan::default();
        assert_eq!(set.plan(&DEV, &uac1_microphone(), &mut io(&mut d), &mut out), BlockResult::NotMine);
    }

    /// 얼린 해석기 흔들기: 잘리고 깨진 서술자로 `plan`·`start` 를 수만 번 돌려도 패닉(= 블록이 멈춤)이 없다 — 내장 해석(`usb-host`)도 같은 결과
    #[test]
    fn fuzzed_descriptors_never_panic_and_agree_with_builtin() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let b = leak_block();
        let set = set_of(b, "Ids=USBCLASS:01/02");
        let mut seed = 0x1234_5678_9ABC_DEF0u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let bases = [uac1_speaker(), uac2_hs(), uac1_microphone()];
        let (mut done, mut notmine) = (0u32, 0u32);
        for it in 0..40_000 {
            let mut cfg = bases[it % 3].clone();
            match next() % 4 {
                0 => cfg.truncate(next() % (cfg.len() + 1)),
                1 => {
                    for _ in 0..1 + next() % 4 {
                        let i = next() % cfg.len();
                        cfg[i] = next() as u8;
                    }
                }
                2 => {
                    let i = next() % cfg.len();
                    cfg[i] = 0;
                }
                _ => {
                    let n = next() % 60;
                    cfg.extend((0..n).map(|_| next() as u8));
                }
            }
            if cfg.is_empty() || cfg.len() > MAX_CFG_FOR_TEST {
                continue;
            }
            let mut a = FakeDev::new(&[44_100, 48_000]);
            let want = uac::find_audio(&cfg).and_then(|f| uac::plan(&f, &mut a).map(|p| (f, p)));
            let mut d = FakeDev::new(&[44_100, 48_000]);
            let mut out = UsbSoundPlan::default();
            let r = set.plan(&DEV, &cfg, &mut io(&mut d), &mut out);
            assert_eq!(r == BlockResult::Done, want.is_some(), "iter {it}");
            assert_eq!(d.log, a.log, "iter {it}: 같은 요청 열");
            if let Some((f, p)) = want {
                out.host_tag = 0;
                assert_eq!(out, plan_from_fn(&f, &p), "iter {it}");
                done += 1;
                out.host_tag = 1;
                let _ = set.start(&out, &mut io(&mut d));
                let _ = plan_to_fn(&out); // 호스트 검사도 패닉 없이
            } else {
                notmine += 1;
            }
        }
        assert!(done > 1_000 && notmine > 1_000, "흔들기가 두 갈래를 다 지나갔다 ({done}/{notmine})");
    }

    const MAX_CFG_FOR_TEST: usize = drvabi::usbsound::MAX_CFG;
}
