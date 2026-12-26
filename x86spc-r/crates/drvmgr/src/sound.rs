// made in Kim.T.W. 수정일 : 2026-12-19
//! 소리 블록(SOUND, 종류 번호 2)의 관리자 쪽 처리: 올리기·표 확인·호스트 다리·부르기 규칙.
//!
//! - [`check_sound_table`]·[`load_sound`]: 공통 PE 적재기([`crate::pe`])로 펼치고 **소리 표**([`drvabi::sound::SoundApi`])를 확인한다
//!   (머리 80 바이트는 무선랜 표와 같고, 크기·함수 6 칸·MMIO/DMA 요구 없음이 소리만의 규칙).
//! - [`SoundBlock`]: 올린 블록 하나. 호스트 표([`drvabi::sound::SoundHost`])를 만들어 주고, `init`·`close` 를 부를 때 **예산**
//!   (verb 수·지연 합·벽시계)을 매기고 금지 verb 를 막는다. HDA 쪽(`hal`)이 [`drvabi::sound::SoundHook`] 으로 이것을 부른다.
//! - 어떤 오류든 [`BlockResult::Failed`] 로만 돌려준다 — 부른 쪽(hal)이 같은 부팅 안에서 내장 표로 돌아간다. 소리 길은 블록과 상관없다.
//! - 부르는 때: 부팅(메인 코어 하나)·reopen·끝내기만. 겹쳐 부르지 않는다.

use core::cell::Cell;

use drvabi::sound::{
    BlockIo, BlockResult, CLOSE_MAX_DELAY_MS, CLOSE_MAX_VERBS, CodecInfo, DELAY_MAX_US, INIT_MAX_DELAY_MS, INIT_MAX_VERBS, INIT_MAX_WALL_MS, PROBE_NO, SOUND_FNS,
    SOUND_FN_OFF, SoundApi, SoundHook, SoundHost, SoundPlan, VERB_BUDGET, VERB_FORBIDDEN, VERB_NO_REPLY, VERB_OK, verb_forbidden,
};
use drvabi::{ABI_MAX, ABI_V1, CLASS_SOUND, Ctx, DRV_MAGIC, DrvFiles, ENTRY_MAGIC, EntryFn, HOST_MAGIC, PciId};

use crate::ini::BlockIni;
use crate::load::{HEADER, LoadErr};
use crate::pe;

/// 올린 소리 블록 (적재 결과)
#[derive(Clone, Copy)]
pub struct LoadedSound {
    pub api: &'static SoundApi,
    pub base: usize,
    pub image_size: usize,
    pub abi: u32,
    pub name: &'static str,
    pub ids: &'static [PciId],
    pub relocs: usize,
}

fn rd32(m: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(m.get(o..o + 4)?.try_into().ok()?))
}
fn rd64(m: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(m.get(o..o + 8)?.try_into().ok()?))
}

/// 코덱 ID(벤더 16 + 장치 16)를 BLOCK.INI 의 `Ids=` 가 맡는가 (`10EC:0298`)
pub fn ini_serves_codec(ini: &BlockIni, vid: u32) -> bool {
    ini.serves((vid >> 16) as u16, (vid & 0xFFFF) as u16)
}

/// 펼친 이미지 `m`(주소 `base`) 안의 소리 표 자리 `off` 를 확인한다. 됐으면 표의 판.
/// 공통 머리(표지·판·크기·종류=SOUND·이름·장치 표) + 소리 규칙(크기 = v1 크기, 함수 6 칸이 이미지 안, MMIO·DMA 요구 0).
pub fn check_sound_table(m: &[u8], base: u64, off: usize) -> Result<u32, LoadErr> {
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
    let (name, name_len) = (rd64(m, off + 24).unwrap_or(0), rd64(m, off + 32).unwrap_or(0));
    let (ids, ids_len) = (rd64(m, off + 40).unwrap_or(0), rd64(m, off + 48).unwrap_or(0));
    if name_len == 0 || name_len > 96 || !in_img(name, name_len) {
        return Err(LoadErr::Table("name"));
    }
    if ids_len > 64 || ids % 2 != 0 || !in_img(ids, ids_len * 4) {
        return Err(LoadErr::Table("ids"));
    }
    let no = (name - base) as usize;
    if core::str::from_utf8(&m[no..no + name_len as usize]).is_err() {
        return Err(LoadErr::Table("name"));
    }
    // 소리 규칙: v1 은 크기가 v1 그대로, 더 새 판은 v1 보다 작지 않으면 앞부분(v1 모양)만 쓴다 (무선랜과 같은 판 규칙)
    let v1 = core::mem::size_of::<SoundApi>();
    if (abi == ABI_V1 && size != v1) || size < v1 {
        return Err(LoadErr::Table("size"));
    }
    // 소리 블록은 레지스터·DMA 가 없다
    if rd32(m, off + 56) != Some(0) || rd64(m, off + 64) != Some(0) || rd64(m, off + 72) != Some(0) {
        return Err(LoadErr::Table("bar"));
    }
    for i in 0..SOUND_FNS {
        let f = rd64(m, off + SOUND_FN_OFF + 8 * i).unwrap_or(0);
        if !in_img(f, 1) {
            return Err(LoadErr::Table("fn"));
        }
    }
    Ok(abi)
}

/// .DRV 바이트 `img` 를 `mem` 에 펼쳐 진입점을 부르고 소리 표를 확인한다 ([`crate::load::load`] 의 소리판).
///
/// # Safety
/// `mem` 은 실행할 수 있는 메모리여야 하고(UEFI 는 LoaderCode 쪽), 이 함수가 받은 뒤로 아무도 만지지 않고 풀지 않아야 한다.
/// 진입점을 부르므로 `img` 는 지문을 확인한 드라이버여야 한다.
pub unsafe fn load_sound(img: &[u8], mem: &'static mut [u8]) -> Result<LoadedSound, LoadErr> {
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
    let abi = check_sound_table(now, base, off)?;
    // SAFETY: 위에서 자리·크기·모든 함수 칸이 이미지 안인 것을 확인한 표 (이미지는 풀지 않는다).
    let api: &'static SoundApi = unsafe { &*(t as *const SoundApi) };
    Ok(unsafe { loaded_from(api, base as usize, info.image_size, abi, relocs) })
}

/// 이미 확인한 표에서 [`LoadedSound`] 를 만든다 (이름·장치 표 읽기).
///
/// # Safety
/// `api` 는 [`check_sound_table`] 을 통과한 표이거나, 같은 모양으로 읽을 수 있는 정적 표여야 한다 (이름은 UTF-8, 장치 표는 읽을 수 있음).
pub unsafe fn loaded_from(api: &'static SoundApi, base: usize, image_size: usize, abi: u32, relocs: usize) -> LoadedSound {
    // SAFETY: 부르는 쪽의 약속 — 이름·장치 표가 읽을 수 있는 이미지 안
    let (name, ids) = unsafe {
        (core::str::from_utf8_unchecked(core::slice::from_raw_parts(api.name, api.name_len)), core::slice::from_raw_parts(api.ids, api.ids_len))
    };
    LoadedSound { api, base, image_size, abi, name, ids, relocs }
}

/// "시도 중" 표시를 걸고 빼는 쪽 (UEFI 변수 `X86MsxDrvTry` — `crate::marker`). 블록이 무한 반복해 돌아오지 못할 때를 위한 안전장치: 다음 부팅이 이 표시를 보고 그 파일을 건너뛴다.
/// 부팅 때 첫 `init` 에서만 불린다 (reopen·`close` 에서는 UEFI 변수를 쓰지 않는다 — MSX 가 도는 중 플래시 쓰기 금지).
pub trait TryGuard: Sync {
    fn enter(&self);
    fn leave(&self);
}

/// 부르는 동안의 예산 (한 번의 `init` 또는 `close` 마다 새로)
struct Budget {
    io: *mut (dyn BlockIo + 'static),
    verbs: u32,
    max_verbs: u32,
    delay_us: u64,
    max_delay_us: u64,
    start_ms: u32,
    max_wall_ms: u32,
    over: bool,
}

/// 호스트 함수들이 되돌려 받는 상자 (`Ctx` 가 이것을 가리킨다)
pub struct Bridge {
    cur: Cell<Option<Budget>>,
    fatal: Cell<bool>,
    /// 마지막 부름에서 쓴 verb 수·예산을 넘었나 (기록용)
    last_verbs: Cell<u32>,
    last_over: Cell<bool>,
}

// SAFETY: 부팅·reopen·끝내기에서 메인 코어 하나만 부른다 (겹쳐 부르지 않는다는 이 모듈의 약속).
unsafe impl Sync for Bridge {}

/// 올린 소리 블록 하나. `open` 뒤에는 **자리가 바뀌면 안 된다** (블록이 호스트 표 주소를 기억한다) — 부르는 쪽은 `'static` 자리에 둔다.
pub struct SoundBlock {
    api: &'static SoundApi,
    host: SoundHost,
    bridge: Bridge,
    guard: Option<&'static dyn TryGuard>,
    booted: Cell<bool>,
}

// SAFETY: 위 `Bridge` 와 같은 약속 (부팅·reopen·끝내기 메인 코어 하나). 표는 이미지 안 상수.
unsafe impl Sync for SoundBlock {}

fn bridge<'a>(c: Ctx) -> &'a Bridge {
    // SAFETY: `SoundBlock::open` 이 건 주소 — 블록이 살아 있는 동안 같은 자리
    unsafe { &*(c as *const Bridge) }
}

/// verb 하나를 예산·금지 규칙을 거쳐 보낸다
fn send(b: &Bridge, nid: u8, payload: u32, resp: *mut u32) -> i32 {
    let Some(mut cur) = b.cur.take() else { return VERB_BUDGET };
    let r = if cur.over {
        VERB_BUDGET
    } else if verb_forbidden(payload) {
        VERB_FORBIDDEN
    } else {
        // SAFETY: `begin` 이 건 손잡이 (이 부름이 끝나기 전에 `end` 가 거둔다)
        let io = unsafe { &mut *cur.io };
        if cur.verbs >= cur.max_verbs || io.ms().wrapping_sub(cur.start_ms) > cur.max_wall_ms {
            cur.over = true;
            VERB_BUDGET
        } else {
            cur.verbs += 1;
            match io.verb(nid, payload) {
                Some(v) => {
                    if !resp.is_null() {
                        // SAFETY: 블록이 준 쓸 수 있는 칸
                        unsafe { resp.write(v) };
                    }
                    VERB_OK
                }
                None => VERB_NO_REPLY,
            }
        }
    };
    b.cur.set(Some(cur));
    r
}

extern "efiapi" fn h_verb(c: Ctx, nid: u8, payload: u32, resp: *mut u32) -> i32 {
    send(bridge(c), nid, payload, resp)
}

extern "efiapi" fn h_coef(c: Ctx, index: u16, value: u16) -> i32 {
    // 내장 `coef()` 와 같다: 노드 0x20 에 5h(번호) → 4h(값). 첫 verb 가 응답이 없어도 둘째를 보낸다
    let b = bridge(c);
    let r1 = send(b, 0x20, 0x5_0000 | u32::from(index), core::ptr::null_mut());
    let r2 = send(b, 0x20, 0x4_0000 | u32::from(value), core::ptr::null_mut());
    if r1 <= VERB_FORBIDDEN {
        r1
    } else if r2 <= VERB_FORBIDDEN {
        r2
    } else if r1 == VERB_NO_REPLY || r2 == VERB_NO_REPLY {
        VERB_NO_REPLY
    } else {
        VERB_OK
    }
}

extern "efiapi" fn h_delay(c: Ctx, us: u32) {
    let b = bridge(c);
    let Some(mut cur) = b.cur.take() else { return };
    let us = us.min(DELAY_MAX_US);
    if cur.over || cur.delay_us + u64::from(us) > cur.max_delay_us {
        cur.over = true; // 지연 합 예산 끝 — 기다리지 않고 돌려보낸다 (뒤의 verb 는 모두 -3)
    } else {
        cur.delay_us += u64::from(us);
        // SAFETY: `begin` 이 건 손잡이
        unsafe { &mut *cur.io }.delay_us(us);
    }
    b.cur.set(Some(cur));
}

extern "efiapi" fn h_ms(c: Ctx) -> u32 {
    let b = bridge(c);
    let Some(cur) = b.cur.take() else { return 0 };
    // SAFETY: `begin` 이 건 손잡이
    let v = unsafe { &mut *cur.io }.ms();
    b.cur.set(Some(cur));
    v
}

fn put_log(c: Ctx, p: *const u8, len: usize, fatal: bool) {
    let b = bridge(c);
    if fatal {
        b.fatal.set(true);
    }
    if p.is_null() || len == 0 {
        return;
    }
    let Some(cur) = b.cur.take() else { return };
    // SAFETY: 블록이 준 읽을 수 있는 글 (이미지 안·스택)
    let s = unsafe { core::slice::from_raw_parts(p, len.min(160)) };
    if let Ok(t) = core::str::from_utf8(s) {
        // SAFETY: `begin` 이 건 손잡이
        unsafe { &mut *cur.io }.log(t);
    }
    b.cur.set(Some(cur));
}

extern "efiapi" fn h_log(c: Ctx, p: *const u8, len: usize) {
    put_log(c, p, len, false);
}
extern "efiapi" fn h_fatal(c: Ctx, p: *const u8, len: usize) {
    put_log(c, p, len, true);
}

impl SoundBlock {
    /// 올린 블록으로 상자를 만든다 (아직 `open` 전 — 자리를 `'static` 에 놓은 뒤 [`SoundBlock::open`])
    pub fn new(api: &'static SoundApi, guard: Option<&'static dyn TryGuard>) -> Self {
        Self {
            api,
            host: SoundHost {
                magic: HOST_MAGIC,
                abi_version: ABI_V1,
                size: core::mem::size_of::<SoundHost>() as u32,
                _pad: 0,
                ctx: core::ptr::null_mut(),
                verb: h_verb,
                coef_write: h_coef,
                delay_us: h_delay,
                ms: h_ms,
                log: h_log,
                fatal: h_fatal,
                reserved: [0; 16],
            },
            bridge: Bridge { cur: Cell::new(None), fatal: Cell::new(false), last_verbs: Cell::new(0), last_over: Cell::new(false) },
            guard,
            booted: Cell::new(false),
        }
    }

    /// 블록에게 호스트 표·자료 파일을 건넨다 (코덱은 아직 안 만짐). 자리가 `'static` 이어야 한다. 0 = 됨
    pub fn open(&'static mut self, files: &DrvFiles) -> Result<&'static SoundBlock, i32> {
        self.host.ctx = &self.bridge as *const Bridge as Ctx;
        let r = (self.api.open)(&self.host, files);
        if r != 0 {
            return Err(r);
        }
        Ok(self)
    }

    /// 블록 이름
    pub fn api(&self) -> &'static SoundApi {
        self.api
    }

    /// 블록 안에서 패닉이 났었나 (그 뒤로는 안 부른다)
    pub fn is_dead(&self) -> bool {
        self.bridge.fatal.get()
    }

    /// 마지막 부름의 (보낸 verb 수, 예산 넘음) — 기록용
    pub fn last(&self) -> (u32, bool) {
        (self.bridge.last_verbs.get(), self.bridge.last_over.get())
    }

    /// 한 번 부르기: 예산을 걸고 `f` 를 부른 뒤 거두고 (음수·예산 넘김·패닉이면 false)
    fn call(&self, io: &mut dyn BlockIo, max_verbs: u32, max_delay_ms: u32, max_wall_ms: u32, f: impl FnOnce() -> i32) -> bool {
        // SAFETY: 이 부름이 끝나기 전에 아래에서 거둔다 — `io` 보다 오래 남지 않는다 (수명 지우기)
        let p: *mut (dyn BlockIo + 'static) = unsafe { core::mem::transmute::<*mut dyn BlockIo, *mut (dyn BlockIo + 'static)>(io as *mut dyn BlockIo) };
        let start_ms = io.ms();
        self.bridge.cur.set(Some(Budget { io: p, verbs: 0, max_verbs, delay_us: 0, max_delay_us: u64::from(max_delay_ms) * 1000, start_ms, max_wall_ms, over: false }));
        let r = f();
        let cur = self.bridge.cur.take();
        let (verbs, over) = cur.map_or((0, true), |c| (c.verbs, c.over));
        self.bridge.last_verbs.set(verbs);
        self.bridge.last_over.set(over);
        r == 0 && !over && !self.bridge.fatal.get()
    }
}

impl SoundHook for SoundBlock {
    fn init(&self, c: &CodecInfo, io: &mut dyn BlockIo) -> BlockResult {
        if self.bridge.fatal.get() {
            return BlockResult::Failed;
        }
        let ci = *c;
        if (self.api.probe)(&ci) == PROBE_NO {
            return BlockResult::NotMine;
        }
        let first = !self.booted.replace(true);
        if first && let Some(g) = self.guard {
            g.enter();
        }
        let mut plan = SoundPlan::EMPTY;
        let ok = self.call(io, INIT_MAX_VERBS, INIT_MAX_DELAY_MS, INIT_MAX_WALL_MS, || (self.api.init)(&ci, &mut plan));
        if first && let Some(g) = self.guard {
            g.leave();
        }
        // v1 호스트는 되풀이 자료(이어폰 verb 목록)를 받을 길이 없다 — 비어 있지 않으면 못 받은 것으로 본다
        if ok && plan.is_empty() { BlockResult::Done } else { BlockResult::Failed }
    }

    fn close(&self, c: &CodecInfo, io: &mut dyn BlockIo) -> BlockResult {
        if self.bridge.fatal.get() {
            return BlockResult::Failed;
        }
        let ci = *c;
        if self.call(io, CLOSE_MAX_VERBS, CLOSE_MAX_DELAY_MS, INIT_MAX_WALL_MS, || (self.api.close)(&ci)) { BlockResult::Done } else { BlockResult::Failed }
    }
}

/// 한 PC 에서 같이 올려 둘 소리 블록 수 (코덱마다 하나씩: 실제 코덱 + HDMI 두어 개)
pub const SET_MAX: usize = 4;

/// [`SoundSet`] 의 한 칸: 올린 블록과 그 `BLOCK.INI` (코덱 번호로 거르는 데 씀)
#[derive(Clone, Copy)]
pub struct SetEntry {
    pub ini: &'static BlockIni,
    pub hook: &'static dyn SoundHook,
}

/// 올려 둔 소리 블록 여러 개를 `hal` 갈고리 하나로 묶는다.
///
/// 코덱 번호는 HDA 를 훑은 뒤에야 알 수 있으므로, 부팅 때(소리가 나기 전) 블록 파일을 **미리 모두 읽어 올려 두고**,
/// 코덱이 나오는 순간 `BLOCK.INI` 의 `Ids=` 가 맞는 블록에게만 묻는다 — 소리가 나는 동안에는 디스크도 블록도 만지지 않는다.
/// 맞는 블록이 없으면 [`BlockResult::NotMine`] (그러면 내장 표). 맞는 블록이 `Failed` 면 그대로 `Failed` (같은 부팅에서 내장 표).
pub struct SoundSet {
    entries: [Option<SetEntry>; SET_MAX],
    n: usize,
    /// 코덱 주소마다 켠 블록 칸 번호 + 1 (0 = 없음) — `close` 가 같은 블록을 부르게
    served: Cell<[u8; 16]>,
    /// 칸마다 비트: 코덱을 켜는 데 성공했다 / 실패했다 (PC 기억에 적을 결과)
    good: Cell<u8>,
    fail: Cell<u8>,
}

// SAFETY: 부팅·reopen·끝내기에서 메인 코어 하나만 부른다 (이 모듈의 약속). 칸은 만든 뒤 바뀌지 않는다.
unsafe impl Sync for SoundSet {}

impl Default for SoundSet {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundSet {
    pub const fn new() -> Self {
        Self { entries: [None; SET_MAX], n: 0, served: Cell::new([0; 16]), good: Cell::new(0), fail: Cell::new(0) }
    }

    /// 블록을 더한다 (칸 번호를 돌려줌, 가득 차면 `None`)
    pub fn push(&mut self, ini: &'static BlockIni, hook: &'static dyn SoundHook) -> Option<usize> {
        let slot = self.entries.get_mut(self.n)?;
        *slot = Some(SetEntry { ini, hook });
        self.n += 1;
        Some(self.n - 1)
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// 칸 `i` 블록이 지금까지 코덱을 켠 결과: 한 번이라도 실패했으면 `Some(false)`, 켰으면 `Some(true)`, 불린 적이 없으면 `None`
    pub fn outcome(&self, i: usize) -> Option<bool> {
        let bit = 1u8.checked_shl(i as u32)?;
        if self.fail.get() & bit != 0 {
            Some(false)
        } else if self.good.get() & bit != 0 {
            Some(true)
        } else {
            None
        }
    }
}

impl SoundHook for SoundSet {
    fn init(&self, c: &CodecInfo, io: &mut dyn BlockIo) -> BlockResult {
        for (i, e) in self.entries[..self.n].iter().enumerate() {
            let Some(e) = e else { continue };
            if !ini_serves_codec(e.ini, c.vid) {
                continue; // 이 코덱 것이 아님 — 블록 코드는 부르지 않는다
            }
            match e.hook.init(c, io) {
                BlockResult::Done => {
                    let mut s = self.served.get();
                    s[usize::from(c.cad) & 15] = i as u8 + 1;
                    self.served.set(s);
                    self.good.set(self.good.get() | 1 << i);
                    return BlockResult::Done;
                }
                BlockResult::Failed => {
                    self.fail.set(self.fail.get() | 1 << i);
                    return BlockResult::Failed;
                }
                BlockResult::NotMine => {}
            }
        }
        BlockResult::NotMine
    }

    fn close(&self, c: &CodecInfo, io: &mut dyn BlockIo) -> BlockResult {
        let k = self.served.get()[usize::from(c.cad) & 15];
        let Some(Some(e)) = k.checked_sub(1).and_then(|k| self.entries.get(usize::from(k))) else { return BlockResult::Failed };
        e.hook.close(c, io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
    use drvabi::sound::{PinInfo, VERB_BUDGET};
    use std::boxed::Box;
    use std::sync::Mutex;
    use std::vec::Vec;

    // ---------------------------------------------------------------- 표 확인 (가짜 이미지)
    fn image(class: u32, size: u32) -> (Vec<u8>, u64) {
        let base = 0x10_0000u64;
        let mut m = std::vec![0u8; 0x400];
        m[0x40..0x44].copy_from_slice(b"Test");
        let t = 0x100;
        m[t..t + 4].copy_from_slice(&DRV_MAGIC.to_le_bytes());
        m[t + 4..t + 8].copy_from_slice(&1u32.to_le_bytes());
        m[t + 8..t + 12].copy_from_slice(&size.to_le_bytes());
        m[t + 12..t + 16].copy_from_slice(&class.to_le_bytes());
        m[t + 24..t + 32].copy_from_slice(&(base + 0x40).to_le_bytes());
        m[t + 32..t + 40].copy_from_slice(&4u64.to_le_bytes());
        m[t + 40..t + 48].copy_from_slice(&(base + 0x50).to_le_bytes());
        for i in 0..SOUND_FNS {
            let o = t + SOUND_FN_OFF + 8 * i;
            m[o..o + 8].copy_from_slice(&(base + 0x10).to_le_bytes());
        }
        (m, base)
    }

    #[test]
    fn sound_table_rules() {
        let sz = core::mem::size_of::<SoundApi>() as u32;
        let (m, b) = image(CLASS_SOUND, sz);
        assert_eq!(check_sound_table(&m, b, 0x100), Ok(1));
        // T8: 종류가 다른 표 (무선랜 표를 소리 자리에 놓음)
        let (m2, _) = image(drvabi::CLASS_WIFI, sz);
        assert_eq!(check_sound_table(&m2, b, 0x100), Err(LoadErr::Class { want: CLASS_SOUND, got: 1 }));
        // 크기 틀림 (무선랜 크기 = 함수 21 칸짜리)
        let (m3, _) = image(CLASS_SOUND, core::mem::size_of::<drvabi::DrvApi>() as u32);
        assert_eq!(check_sound_table(&m3, b, 0x100), Err(LoadErr::Table("size")));
        let (m3, _) = image(CLASS_SOUND, sz - 8);
        assert_eq!(check_sound_table(&m3, b, 0x100), Err(LoadErr::Table("size")));
        // MMIO·DMA 를 달라는 소리 블록은 거절
        let (mut m4, _) = image(CLASS_SOUND, sz);
        m4[0x100 + 56] = 2;
        assert_eq!(check_sound_table(&m4, b, 0x100), Err(LoadErr::Table("bar")));
        let (mut m4, _) = image(CLASS_SOUND, sz);
        m4[0x100 + 72] = 1;
        assert_eq!(check_sound_table(&m4, b, 0x100), Err(LoadErr::Table("bar")));
        // 함수 칸이 이미지 밖
        let (mut m5, _) = image(CLASS_SOUND, sz);
        let o = 0x100 + SOUND_FN_OFF + 8 * 5;
        m5[o..o + 8].copy_from_slice(&0u64.to_le_bytes());
        assert_eq!(check_sound_table(&m5, b, 0x100), Err(LoadErr::Table("fn")));
        // 표지·판
        let (mut m6, _) = image(CLASS_SOUND, sz);
        m6[0x104..0x108].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(check_sound_table(&m6, b, 0x100), Err(LoadErr::Table("abi")));
        // 더 새 판(v2)이고 더 큰 표는 앞부분만 쓰고 받는다
        let (mut m7, _) = image(CLASS_SOUND, sz + 64);
        m7[0x104..0x108].copy_from_slice(&2u32.to_le_bytes());
        assert_eq!(check_sound_table(&m7, b, 0x100), Ok(2));
        // 무선랜 적재기(`check_table`)는 소리 표를 아직 받지 않는다 — 종류 규칙은 이 모듈이 맡는다
        assert_eq!(crate::load::check_table(&m, b, 0x100, CLASS_SOUND), Err(LoadErr::ClassUnsupported(CLASS_SOUND)));
    }

    #[test]
    fn codec_ids_in_block_ini() {
        let ini = crate::ini::parse(b"[Block]\r\nName=ALC298\r\nClass=SOUND\r\nIds=10EC:0298\r\nData=\r\n").expect("ini");
        assert!(ini_serves_codec(&ini, 0x10EC_0298));
        assert!(!ini_serves_codec(&ini, 0x10EC_0230));
    }

    // ---------------------------------------------------------------- 가짜 블록·가짜 코덱 길
    static SERIAL: Mutex<()> = Mutex::new(());
    static HOST: AtomicUsize = AtomicUsize::new(0);
    static MODE: AtomicU32 = AtomicU32::new(0);
    static CALLS: AtomicU32 = AtomicU32::new(0);

    const M_OK: u32 = 0;
    const M_FLOOD: u32 = 1;
    const M_SLEEP: u32 = 2;
    const M_PLAN: u32 = 3;
    const M_PANIC: u32 = 4;
    const M_NEG: u32 = 5;

    fn host<'a>() -> &'a SoundHost {
        // SAFETY: `f_open` 이 받아 둔 표 (시험이 `Box::leak` 한 것)
        unsafe { &*(HOST.load(Ordering::SeqCst) as *const SoundHost) }
    }
    extern "efiapi" fn f_open(h: *const SoundHost, _f: *const DrvFiles) -> i32 {
        HOST.store(h as usize, Ordering::SeqCst);
        0
    }
    extern "efiapi" fn f_probe(c: *const CodecInfo) -> u32 {
        // SAFETY: 호스트가 준 코덱 정보
        if unsafe { (*c).ssid } == 0xDEAD { 0 } else { 100 }
    }
    extern "efiapi" fn f_init(_c: *const CodecInfo, plan: *mut SoundPlan) -> i32 {
        CALLS.fetch_add(1, Ordering::SeqCst);
        let h = host();
        let mut r = 0u32;
        match MODE.load(Ordering::SeqCst) {
            M_FLOOD => {
                for i in 0..5000u32 {
                    (h.verb)(h.ctx, 0x20, 0x5_0000 | i, &mut r);
                }
            }
            M_SLEEP => {
                for _ in 0..5 {
                    (h.delay_us)(h.ctx, 100_000); // 100 ms 씩 5 번 = 500 ms > 300 ms
                }
            }
            M_PLAN => {
                // SAFETY: 호스트가 준 쓸 수 있는 칸
                unsafe { (*plan).hp_in_n = 1 };
            }
            M_PANIC => {
                (h.fatal)(h.ctx, b"boom".as_ptr(), 4);
                return -9;
            }
            M_NEG => return -5,
            _ => {
                assert_eq!((h.verb)(h.ctx, 0x20, 0x5_0022, &mut r), 0);
                assert_eq!(r, 0xAB, "응답이 블록까지 온다");
                assert_eq!((h.coef_write)(h.ctx, 0x23, 0x45), 0);
            }
        }
        0
    }
    extern "efiapi" fn f_pick(_c: *const CodecInfo, _p: *const PinInfo, _n: u32, _o: *mut u8) -> u32 {
        0
    }
    extern "efiapi" fn f_after(_c: *const CodecInfo, _p: *const PinInfo, _n: u32) -> i32 {
        0
    }
    extern "efiapi" fn f_close(_c: *const CodecInfo) -> i32 {
        let h = host();
        let mut r = 0u32;
        // 닫을 때는 한도가 512
        for i in 0..600u32 {
            (h.verb)(h.ctx, 0x20, 0x5_0000 | i, &mut r);
        }
        0
    }

    struct Fake(SoundApi);
    // SAFETY: 정적 상수만 가리킨다
    unsafe impl Sync for Fake {}
    static API: Fake = Fake(SoundApi {
        magic: DRV_MAGIC,
        abi_version: 1,
        size: core::mem::size_of::<SoundApi>() as u32,
        class: CLASS_SOUND,
        drv_version: 1,
        _pad: 0,
        name: b"fake".as_ptr(),
        name_len: 4,
        ids: core::ptr::null(),
        ids_len: 0,
        bar: 0,
        dma_below_4g: 0,
        bar_uc_bytes: 0,
        dma_bytes: 0,
        open: f_open,
        probe: f_probe,
        init: f_init,
        pick_pins: f_pick,
        after_paths: f_after,
        close: f_close,
        reserved: [0; 16],
    });

    /// 가짜 코덱 길: 보낸 verb 와 지연을 센다
    #[derive(Default)]
    struct Io {
        verbs: Vec<(u8, u32)>,
        delay_us: u64,
        clock_ms: u32,
        /// verb 하나마다 시계가 이만큼 간다 (코덱이 느린 PC)
        tick_per_verb: u32,
        logs: Vec<std::string::String>,
    }
    impl BlockIo for Io {
        fn verb(&mut self, nid: u8, payload: u32) -> Option<u32> {
            self.verbs.push((nid, payload));
            self.clock_ms += self.tick_per_verb;
            Some(0xAB)
        }
        fn delay_us(&mut self, us: u32) {
            self.delay_us += u64::from(us);
            self.clock_ms += us / 1000;
        }
        fn ms(&mut self) -> u32 {
            self.clock_ms
        }
        fn log(&mut self, l: &str) {
            self.logs.push(l.into());
        }
    }

    struct Guard {
        enters: AtomicU32,
        leaves: AtomicU32,
    }
    impl TryGuard for Guard {
        fn enter(&self) {
            self.enters.fetch_add(1, Ordering::SeqCst);
        }
        fn leave(&self) {
            self.leaves.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn block(guard: Option<&'static dyn TryGuard>) -> &'static SoundBlock {
        let b: &'static mut SoundBlock = Box::leak(Box::new(SoundBlock::new(&API.0, guard)));
        let files = DrvFiles { count: 0, _pad: 0, files: [drvabi::FileRef { ptr: core::ptr::null(), len: 0 }; drvabi::MAX_FILES] };
        b.open(&files).expect("open")
    }

    fn ci(ssid: u32) -> CodecInfo {
        CodecInfo { cad: 0, afg: 1, vid: 0x10EC_0298, ssid, ..CodecInfo::default() }
    }

    #[test]
    fn normal_block_is_done_and_not_mine_is_not_mine() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        MODE.store(M_OK, Ordering::SeqCst);
        let b = block(None);
        let mut io = Io::default();
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Done);
        assert_eq!(io.verbs, std::vec![(0x20, 0x5_0022), (0x20, 0x5_0023), (0x20, 0x4_0045)]);
        assert_eq!(b.last(), (3, false));
        // probe 0 → 블록 함수 init 은 부르지 않는다
        let before = CALLS.load(Ordering::SeqCst);
        let mut io = Io::default();
        assert_eq!(b.init(&ci(0xDEAD), &mut io), BlockResult::NotMine);
        assert_eq!(CALLS.load(Ordering::SeqCst), before);
        assert!(io.verbs.is_empty());
    }

    #[test]
    fn flood_is_cut_at_the_budget_then_failed() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        MODE.store(M_FLOOD, Ordering::SeqCst);
        let b = block(None);
        let mut io = Io::default();
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Failed);
        assert_eq!(io.verbs.len(), INIT_MAX_VERBS as usize, "정확히 2048 개만 코덱에 닿는다");
        assert_eq!(b.last(), (INIT_MAX_VERBS, true));
        // 닫기 한도는 512
        let mut io = Io::default();
        assert_eq!(b.close(&ci(1), &mut io), BlockResult::Failed);
        assert_eq!(io.verbs.len(), CLOSE_MAX_VERBS as usize);
        // 다음 부름은 새 예산이다
        MODE.store(M_OK, Ordering::SeqCst);
        let mut io = Io::default();
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Done);
    }

    #[test]
    fn long_sleep_and_slow_codec_are_failed() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        MODE.store(M_SLEEP, Ordering::SeqCst);
        let b = block(None);
        let mut io = Io::default();
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Failed);
        assert_eq!(io.delay_us, 300_000, "지연 합은 300 ms 까지만 실제로 기다린다");
        // 벽시계: 코덱이 느려 verb 마다 100 ms → 1000 ms 가 넘으면 끊는다
        MODE.store(M_FLOOD, Ordering::SeqCst);
        let mut io = Io { tick_per_verb: 100, ..Io::default() };
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Failed);
        assert!(io.verbs.len() <= 12, "{} verb", io.verbs.len());
    }

    #[test]
    fn plan_panic_and_negative_are_failed_and_dead_block_is_not_called_again() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        MODE.store(M_PLAN, Ordering::SeqCst);
        let b = block(None);
        let mut io = Io::default();
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Failed, "되풀이 자료는 v1 호스트가 못 받는다");
        MODE.store(M_NEG, Ordering::SeqCst);
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Failed);
        MODE.store(M_PANIC, Ordering::SeqCst);
        let b = block(None);
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Failed);
        assert!(b.is_dead());
        assert!(io.logs.iter().any(|l| l == "boom"));
        let before = CALLS.load(Ordering::SeqCst);
        MODE.store(M_OK, Ordering::SeqCst);
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Failed);
        assert_eq!(b.close(&ci(1), &mut io), BlockResult::Failed);
        assert_eq!(CALLS.load(Ordering::SeqCst), before, "패닉 난 블록은 다시 안 부른다");
    }

    #[test]
    fn try_marker_only_around_the_first_init() {
        // T7: reopen(두 번째 init)에서는 UEFI 변수 표시를 쓰지 않는다
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        MODE.store(M_OK, Ordering::SeqCst);
        let g: &'static Guard = Box::leak(Box::new(Guard { enters: AtomicU32::new(0), leaves: AtomicU32::new(0) }));
        let b = block(Some(g));
        let mut io = Io::default();
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Done);
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Done);
        assert_eq!(b.close(&ci(1), &mut io), BlockResult::Failed); // (가짜 close 는 600 verb 를 보내 한도 밖)
        assert_eq!((g.enters.load(Ordering::SeqCst), g.leaves.load(Ordering::SeqCst)), (1, 1));
        // NotMine 은 표시를 쓰지 않고 첫 부름으로 치지도 않는다
        let g2: &'static Guard = Box::leak(Box::new(Guard { enters: AtomicU32::new(0), leaves: AtomicU32::new(0) }));
        let b2 = block(Some(g2));
        assert_eq!(b2.init(&ci(0xDEAD), &mut io), BlockResult::NotMine);
        assert_eq!(g2.enters.load(Ordering::SeqCst), 0);
        assert_eq!(b2.init(&ci(1), &mut io), BlockResult::Done);
        assert_eq!(g2.enters.load(Ordering::SeqCst), 1);
        let _ = VERB_BUDGET;
    }

    // ---------------------------------------------------------------- 코덱 번호로 블록 고르기 (`SoundSet`)
    struct Mock {
        init: BlockResult,
        close: BlockResult,
        inits: AtomicU32,
        closes: AtomicU32,
    }
    impl Mock {
        fn leak(init: BlockResult, close: BlockResult) -> &'static Mock {
            Box::leak(Box::new(Mock { init, close, inits: AtomicU32::new(0), closes: AtomicU32::new(0) }))
        }
        fn counts(&self) -> (u32, u32) {
            (self.inits.load(Ordering::SeqCst), self.closes.load(Ordering::SeqCst))
        }
    }
    impl SoundHook for Mock {
        fn init(&self, _c: &CodecInfo, _io: &mut dyn BlockIo) -> BlockResult {
            self.inits.fetch_add(1, Ordering::SeqCst);
            self.init
        }
        fn close(&self, _c: &CodecInfo, _io: &mut dyn BlockIo) -> BlockResult {
            self.closes.fetch_add(1, Ordering::SeqCst);
            self.close
        }
    }

    fn ini_for(ids: &str) -> &'static BlockIni {
        let t = std::format!("[Block]\r\nName=T\r\nClass=SOUND\r\nIds={ids}\r\nData=\r\n");
        Box::leak(Box::new(crate::ini::parse(t.as_bytes()).expect("ini")))
    }

    fn ci_of(vid: u32, cad: u8) -> CodecInfo {
        CodecInfo { cad, afg: 1, vid, ssid: 1, ..CodecInfo::default() }
    }

    #[test]
    fn set_asks_only_the_block_that_serves_the_codec() {
        let (alc, hdmi) = (Mock::leak(BlockResult::Done, BlockResult::Done), Mock::leak(BlockResult::Done, BlockResult::Done));
        let mut set = SoundSet::new();
        assert_eq!(set.push(ini_for("10EC:0298"), alc), Some(0));
        assert_eq!(set.push(ini_for("8086:2882"), hdmi), Some(1));
        let mut io = Io::default();
        // 코덱이 맞는 블록만 불린다
        assert_eq!(set.init(&ci_of(0x8086_2882, 3), &mut io), BlockResult::Done);
        assert_eq!((alc.counts(), hdmi.counts()), ((0, 0), (1, 0)));
        // 코덱 불일치: 어느 블록도 안 맞음 → NotMine (내장 표), 블록 코드는 안 불림
        assert_eq!(set.init(&ci_of(0x10EC_0230, 0), &mut io), BlockResult::NotMine);
        assert_eq!((alc.counts(), hdmi.counts()), ((0, 0), (1, 0)));
        assert_eq!(set.outcome(0), None, "불린 적 없는 블록은 결과가 없다");
        assert_eq!(set.outcome(1), Some(true));
        // close 는 그 코덱을 켠 블록에게
        assert_eq!(set.close(&ci_of(0x8086_2882, 3), &mut io), BlockResult::Done);
        assert_eq!((alc.counts(), hdmi.counts()), ((0, 0), (1, 1)));
        // 켠 적 없는 코덱 주소의 close 는 Failed → hal 이 내장 `on_close` 로
        assert_eq!(set.close(&ci_of(0x10EC_0298, 0), &mut io), BlockResult::Failed);
        assert_eq!(alc.counts(), (0, 0));
    }

    #[test]
    fn set_failed_block_means_built_in_in_the_same_boot_and_is_remembered_as_fail() {
        let (bad, other) = (Mock::leak(BlockResult::Failed, BlockResult::Done), Mock::leak(BlockResult::Done, BlockResult::Done));
        let mut set = SoundSet::new();
        set.push(ini_for("10EC:0298"), bad);
        set.push(ini_for("10EC:0298"), other);
        let mut io = Io::default();
        assert_eq!(set.init(&ci_of(0x10EC_0298, 0), &mut io), BlockResult::Failed);
        assert_eq!(other.counts(), (0, 0), "실패하면 뒤 블록을 더 시험하지 않고 곧바로 내장 표");
        assert_eq!(set.outcome(0), Some(false));
        assert_eq!(set.outcome(1), None);
    }

    #[test]
    fn set_not_mine_goes_to_next_serving_block_and_empty_set_is_not_mine() {
        let (a, b) = (Mock::leak(BlockResult::NotMine, BlockResult::Done), Mock::leak(BlockResult::Done, BlockResult::Done));
        let mut set = SoundSet::new();
        assert!(set.is_empty());
        let mut io = Io::default();
        assert_eq!(set.init(&ci_of(0x10EC_0298, 0), &mut io), BlockResult::NotMine);
        set.push(ini_for("10EC:0298"), a);
        set.push(ini_for("10EC:0298"), b);
        assert_eq!(set.init(&ci_of(0x10EC_0298, 0), &mut io), BlockResult::Done);
        assert_eq!((a.counts().0, b.counts().0), (1, 1));
        assert_eq!((set.outcome(0), set.outcome(1)), (None, Some(true)));
        assert_eq!(set.close(&ci_of(0x10EC_0298, 0), &mut io), BlockResult::Done);
        assert_eq!(a.counts().1, 0);
        // 칸이 가득 차면 더 못 더한다
        for _ in 0..SET_MAX {
            let _ = set.push(ini_for("1:2"), a);
        }
        assert_eq!(set.len(), SET_MAX);
        assert_eq!(set.push(ini_for("1:2"), a), None);
    }

    #[test]
    fn set_with_real_block_failure_still_leaves_built_in_to_serve() {
        // 진짜 `SoundBlock` (예산 넘김 = Failed) 이 묶음 안에 있어도 결과는 Failed → hal 이 내장 표
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        MODE.store(M_FLOOD, Ordering::SeqCst);
        let b = block(None);
        let mut set = SoundSet::new();
        set.push(ini_for("10EC:0298"), b);
        let mut io = Io::default();
        assert_eq!(set.init(&ci(1), &mut io), BlockResult::Failed);
        assert_eq!(set.outcome(0), Some(false));
        MODE.store(M_OK, Ordering::SeqCst);
    }

    // ---------------------------------------------------------------- 켜다 멈춘 블록은 다음 부팅에 건너뛴다 (표시 → 안 되는 파일 → 고르기)
    struct Disk(std::vec::Vec<(&'static str, &'static [u8])>);
    impl crate::boot::Env for Disk {
        fn read(&mut self, file: &str, _: usize) -> Option<&'static [u8]> {
            self.0.iter().find(|f| f.0.eq_ignore_ascii_case(file)).map(|f| f.1)
        }
        fn log(&mut self, _: core::fmt::Arguments<'_>) {}
    }

    #[test]
    fn hung_block_is_skipped_on_next_boot() {
        use crate::choose::{Facts, Why};
        use crate::ini::Name;
        use crate::marker::{self, Mark};
        let v1: &'static [u8] = b"sound block one";
        let sha = crate::sha256::sha256(v1);
        let hex = std::string::String::from_utf8(crate::sha256::to_hex(&sha).to_vec()).unwrap();
        let t = std::format!("[Block]\nName=T\nClass=SOUND\nIds=10EC:0298\n[T_v1.DRV]\nSha256={hex}\nProtected=1\n");
        let ini = crate::ini::parse(t.as_bytes()).unwrap();
        let present = [Name::new("T_v1.DRV").unwrap()];
        let chip = (0x10EC, 0x0298);
        // 1) 첫 부팅: 표시를 건다 (UEFI 변수 흉내) 그리고 블록이 돌아오지 못한다 → leave 는 오지 않는다
        struct Var(Mutex<std::vec::Vec<u8>>, [u8; 32]);
        impl TryGuard for Var {
            fn enter(&self) {
                *self.0.lock().unwrap() = Mark::new(CLASS_SOUND, (0x10EC, 0x0298), &self.1).bytes().to_vec();
            }
            fn leave(&self) {
                self.0.lock().unwrap().clear();
            }
        }
        let var: &'static Var = Box::leak(Box::new(Var(Mutex::new(std::vec::Vec::new()), sha)));
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        MODE.store(M_OK, Ordering::SeqCst);
        let b = block(Some(var));
        let mut io = Io::default();
        // 멈추지 않고 돌아온 블록은 표시가 지워진다
        assert_eq!(b.init(&ci(1), &mut io), BlockResult::Done);
        assert!(var.0.lock().unwrap().is_empty());
        // 멈춘 블록: `enter` 만 오고 `leave` 가 안 온 상태 (PC 가 다시 시작됨)
        var.enter();
        let left = var.0.lock().unwrap().clone();
        assert_eq!(left.len(), marker::ENTRY);
        // 2) 다음 부팅: 남은 표시 → "안 되는 파일" 목록으로 → 고르기가 그 파일을 마지막 수단으로만 쓴다
        let m = Mark::from(&left).unwrap();
        let mut out = [0u8; marker::ENTRY * marker::MAX_BAD];
        let w = marker::bad_add(&[], &m, &mut out);
        let bad = &out[..w];
        let failed = |s: &[u8; 32]| marker::bad_has(bad, CLASS_SOUND, chip, s);
        let mut disk = Disk(std::vec![("T_v1.DRV", v1)]);
        let mut picked = [None, None];
        let facts = Facts { ini: &ini, present: &present, good: None, test_first: false };
        assert_eq!(crate::boot::pick(&facts, &failed, &mut disk, &mut picked), 1);
        assert_eq!(picked[0].unwrap().cand.why, Why::LastResort, "이 PC 에서 멈춘 파일 — 다른 것이 없을 때의 마지막 수단일 뿐 (소리는 내장 표가 받치므로 셸은 이것도 안 쓴다)");
        // 다른 PC (표시가 다른 칩) 에서는 영향이 없다
        let other = |s: &[u8; 32]| marker::bad_has(bad, CLASS_SOUND, (0x10EC, 0x0230), s);
        let mut picked = [None, None];
        assert_eq!(crate::boot::pick(&facts, &other, &mut disk, &mut picked), 1);
        assert_ne!(picked[0].unwrap().cand.why, Why::LastResort);
    }
}

/// 진짜 .DRV 시험 (호스트, Windows): 빌드한 `ALC298_v1.DRV` 바이트를 이 관리자의 PE 적재기로 실행 메모리에 올려 표를 확인하고,
/// 가짜 코덱 길 뒤에서 `probe`·`init`·`close` 를 돌린다. 파일: 환경 변수 `SOUND_DRV_FILE`, 없으면 빌드 폴더(`무선랜에 관한 모든것\블록\SOUND\ALC298\`), 둘 다 없으면 건너뜀.
#[cfg(all(test, windows))]
mod real_file {
    use super::*;
    use std::boxed::Box;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualAlloc(addr: *mut core::ffi::c_void, size: usize, ty: u32, prot: u32) -> *mut core::ffi::c_void;
    }

    fn exec_mem(n: usize) -> &'static mut [u8] {
        // SAFETY: MEM_COMMIT|MEM_RESERVE, PAGE_EXECUTE_READWRITE
        let p = unsafe { VirtualAlloc(core::ptr::null_mut(), n, 0x3000, 0x40) } as *mut u8;
        assert!(!p.is_null());
        // SAFETY: 방금 받은 n 바이트
        unsafe { core::slice::from_raw_parts_mut(p, n) }
    }

    #[derive(Default)]
    struct Io {
        verbs: std::vec::Vec<(u8, u32)>,
    }
    impl BlockIo for Io {
        fn verb(&mut self, nid: u8, payload: u32) -> Option<u32> {
            self.verbs.push((nid, payload));
            Some(0)
        }
        fn delay_us(&mut self, _us: u32) {}
        fn ms(&mut self) -> u32 {
            0
        }
    }

    #[test]
    fn real_alc298_drv_loads_and_runs_through_the_bridge() {
        let path = std::env::var("SOUND_DRV_FILE").unwrap_or_else(|_| {
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../../무선랜에 관한 모든것/블록/SOUND/ALC298/ALC298_v1.DRV").into()
        });
        let Ok(bytes) = std::fs::read(&path) else {
            std::eprintln!("{path} 가 없어 건너뜀");
            return;
        };
        let img: &'static [u8] = Box::leak(bytes.into_boxed_slice());
        let info = pe::parse(img).expect("pe");
        // SAFETY: 실행 메모리, 시험 끝까지 둔다
        let l = unsafe { load_sound(img, exec_mem(info.image_size)) }.expect("load_sound");
        assert_eq!((l.abi, l.api.class), (1, CLASS_SOUND));
        assert_eq!(l.ids, [PciId { vendor: 0x10EC, device: 0x0298 }]);
        assert!(l.name.contains("ALC298"), "{}", l.name);
        // 소리 파일을 무선랜 자리(종류 검사 — 무선랜 적재기)로 올리면 거절
        // SAFETY: 위와 같음
        let e = unsafe { crate::load::load(img, exec_mem(info.image_size), drvabi::CLASS_WIFI) };
        assert!(matches!(e, Err(LoadErr::Class { want: 1, got: 2 })), "{:?}", e.err());
        let b: &'static mut SoundBlock = Box::leak(Box::new(SoundBlock::new(l.api, None)));
        let files = DrvFiles { count: 0, _pad: 0, files: [drvabi::FileRef { ptr: core::ptr::null(), len: 0 }; drvabi::MAX_FILES] };
        let b = b.open(&files).expect("open");
        let ci = |ssid| CodecInfo { cad: 0, afg: 1, vid: 0x10EC_0298, ssid, ..CodecInfo::default() };
        let mut io = Io::default();
        assert_eq!(b.init(&ci(0x1854_051E), &mut io), BlockResult::Done);
        assert_eq!(io.verbs.len(), 524);
        assert_eq!(b.close(&ci(0x1854_051E), &mut io), BlockResult::Done);
        assert_eq!(io.verbs.len(), 524 + 56);
        let mut io = Io::default();
        assert_eq!(b.init(&ci(0x144D_C870), &mut io), BlockResult::Done);
        assert_eq!(io.verbs.len(), 280);
        assert_eq!(b.init(&ci(0x17AA_383A), &mut io), BlockResult::NotMine);
        assert_eq!(io.verbs.len(), 280);
    }
}
