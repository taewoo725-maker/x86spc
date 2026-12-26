// made in Kim.T.W. 수정일 : 2026-12-19
//! BOARD 관리자 쪽 시험: SMBIOS 풀이·Ids 맞추기·표 확인·블록 값 확인·패닉 뒤 쓰지 않기·호스트 표(포트 칸)

use std::boxed::Box;
use std::cell::RefCell;
use std::string::String;
use std::vec::Vec;

use super::*;
use drvabi::board::*;

/// 기록하는 가짜 포트
#[derive(Default)]
pub struct Rec {
    pub log: RefCell<Vec<String>>,
}
// SAFETY 아님: 시험은 한 스레드에서만 쓴다 (`&'static dyn BoardIo` 를 만들려고 Sync 를 약속)
unsafe impl Sync for Rec {}
impl BoardIo for Rec {
    fn inb(&self, port: u16) -> u8 {
        self.log.borrow_mut().push(std::format!("inb {port:#x}"));
        0x5A
    }
    fn inw(&self, port: u16) -> u16 {
        self.log.borrow_mut().push(std::format!("inw {port:#x}"));
        0x1234
    }
    fn inl(&self, port: u16) -> u32 {
        self.log.borrow_mut().push(std::format!("inl {port:#x}"));
        0xDEAD_BEEF
    }
    fn outb(&self, port: u16, v: u8) {
        self.log.borrow_mut().push(std::format!("outb {port:#x} {v:#x}"));
    }
    fn outw(&self, port: u16, v: u16) {
        self.log.borrow_mut().push(std::format!("outw {port:#x} {v:#x}"));
    }
    fn outl(&self, port: u16, v: u32) {
        self.log.borrow_mut().push(std::format!("outl {port:#x} {v:#x}"));
    }
    fn mmio_r32(&self, _: u64) -> u32 {
        7
    }
    fn mmio_w32(&self, a: u64, v: u32) {
        self.log.borrow_mut().push(std::format!("mmio {a:#x} {v:#x}"));
    }
    fn ms(&self) -> u32 {
        42
    }
    fn delay_us(&self, us: u32) {
        self.log.borrow_mut().push(std::format!("delay {us}"));
    }
    fn log(&self, line: &[u8]) {
        self.log.borrow_mut().push(std::format!("log {}", String::from_utf8_lossy(line)));
    }
}

pub fn leak_slot(io: &'static Rec) -> &'static HostSlot {
    Box::leak(Box::new(HostSlot::new(io))).init_leaked()
}

impl HostSlot {
    /// 시험용: 상자에 담아 자리가 정해진 뒤 `init`
    fn init_leaked(&'static mut self) -> &'static HostSlot {
        self.init()
    }
}

/// SMBIOS 구조 표를 만든다: 형식 1 (제조사·제품·버전·UUID) + 형식 2 (보드) + 끝
pub fn smbios(vendor: &str, product: &str, version: &str, board: &str) -> Vec<u8> {
    let mut t = Vec::new();
    // 형식 1: 길이 0x1B
    let mut h = std::vec![0u8; 0x1B];
    (h[0], h[1], h[2], h[3]) = (1, 0x1B, 1, 0);
    (h[4], h[5], h[6], h[7]) = (1, 2, 3, 4);
    h[8..24].copy_from_slice(&[0x11; 16]);
    t.extend_from_slice(&h);
    for s in [vendor, product, version, "SN123"] {
        t.extend_from_slice(s.as_bytes());
        t.push(0);
    }
    t.push(0);
    // 형식 2: 길이 8
    t.extend_from_slice(&[2, 8, 2, 0, 1, 2, 3, 4]);
    for s in ["BoardVendor", board, "ver", "sn"] {
        t.extend_from_slice(s.as_bytes());
        t.push(0);
    }
    t.push(0);
    t.extend_from_slice(&[127, 4, 0xFF, 0xFF, 0, 0]);
    t
}

pub fn facts(vendor: &str, product: &str, version: &str, sub_host: u32, sub_audio: u32) -> BoardFacts {
    let mut f = BoardFacts::EMPTY;
    smbios_facts(&smbios(vendor, product, version, "LNVNB161216"), &mut f);
    f.sub_host = sub_host;
    f.sub_audio = sub_audio;
    f
}

#[test]
fn smbios_strings_are_found() {
    let mut f = BoardFacts::EMPTY;
    smbios_facts(&smbios("LG Electronics", "16Z90S-GA5VK", "0.1", "16Z90S"), &mut f);
    assert_eq!(cstr(&f.smbios_vendor), b"LG Electronics");
    assert_eq!(cstr(&f.smbios_product), b"16Z90S-GA5VK");
    assert_eq!(cstr(&f.smbios_version), b"0.1");
    assert_eq!(cstr(&f.smbios_board), b"16Z90S");
    assert_eq!(f.uuid, [0x11; 16]);
    // 긴 글은 잘리고 0 으로 끝난다
    let long = "X".repeat(100);
    let mut f = BoardFacts::EMPTY;
    smbios_facts(&smbios(&long, "p", "v", "b"), &mut f);
    assert_eq!(cstr(&f.smbios_vendor).len(), 31);
    // 깨진 표(길이가 표 밖)·빈 표는 아무것도 안 하고 패닉하지 않는다
    for t in [&[][..], &[1, 0xFF, 0, 0][..], &[1, 0x1B, 1, 0, 1, 2][..], &[2, 3][..]] {
        let mut f = BoardFacts::EMPTY;
        smbios_facts(t, &mut f);
        assert_eq!(f.smbios_vendor[0], 0);
    }
    // 글 번호 0(없음)·번호가 글 수 밖이면 비움
    let mut t = smbios("A", "B", "C", "D");
    t[4] = 0;
    t[5] = 9;
    let mut f = BoardFacts::EMPTY;
    smbios_facts(&t, &mut f);
    assert_eq!((f.smbios_vendor[0], f.smbios_product[0]), (0, 0));
    assert_eq!(cstr(&f.smbios_version), b"C");
}

#[test]
fn glob_rules() {
    assert!(glob(b"16Z90S*", b"16Z90S-GA5VK"));
    assert!(glob(b"lenovo", b"LENOVO"));
    assert!(glob(b"*V14*", b"Lenovo V14-ARE"));
    assert!(glob(b"8?TV", b"80TV"));
    assert!(glob(b"*", b""));
    assert!(!glob(b"16Z90S", b"16Z90S-GA5VK"));
    assert!(!glob(b"82DQ*", b"80TV"));
    assert!(glob(b"a*b*c", b"aXXbYYc"));
    assert!(!glob(b"a*b*c", b"aXXbYY"));
}

#[test]
fn ids_matching_by_pc() {
    let lg = facts("LG Electronics", "16Z90S-GA5VK", "0.1", 0x051E_1854, 0x051E_1854);
    let v14 = facts("LENOVO", "82DQ", "Lenovo V14-ARE", 0x3811_17AA, 0);
    let idea = facts("LENOVO", "80TV", "Lenovo ideapad 310-15IKB", 0x3811_17AA, 0);
    let dell = facts("Dell Inc.", "Inspiron 15 3511", "", 0x0A61_1028, 0x0A61_1028);
    let qemu = facts("QEMU", "Standard PC (Q35 + ICH9, 2009)", "pc-q35", 0x1100_1AF4, 0);

    let lg_ini = "[Block]\r\nName=LG_GRAM\r\nClass=BOARD\r\nIds=SMBIOS:LG Electronics:16Z90S*, SUB:1854:*\r\n[X.DRV]\r\nIds=SMBIOS:Dell*\r\n";
    assert_eq!(ids_score(lg_ini, &lg), 3, "SMBIOS 제조사·제품 두 칸 맞음 = 1 + 2");
    assert_eq!(ids_score(lg_ini, &v14), 0);
    assert_eq!(ids_score(lg_ini, &dell), 0, "[Block] 밖의 Ids 는 안 본다");
    assert_eq!(ids_score(lg_ini, &qemu), 0);
    // SUB 만 있어도 맞음 (SMBIOS 이름이 다른 LG 모델도)
    let other_lg = facts("LG Electronics", "15ZB95N-GP5KL", "", 0x0A0B_1854, 0);
    assert_eq!(ids_score(lg_ini, &other_lg), 1);
    // 제품까지 쓴 칸이 더 높다
    assert!(id_score("SMBIOS:LENOVO:82DQ*", &v14) > id_score("SMBIOS:LENOVO", &v14));
    assert!(id_score("SMBIOS:LENOVO:82DQ*", &v14) > id_score("SUB:17AA:*", &v14));
    assert_eq!(id_score("SMBIOS:LENOVO:82DQ*", &idea), 0);
    assert_eq!(id_score("SMBIOS:LENOVO:80TV*", &idea), 3);
    assert_eq!(id_score("SMBIOS:LENOVO:*:*V14*", &v14), 3, "버전 칸");
    assert_eq!(id_score("SUB:17AA:3811", &v14), 2);
    assert_eq!(id_score("SUB:17AA:0000", &v14), 0);
    assert_eq!(id_score("SUB:17AA:*", &dell), 0);
    // SMBIOS 글이 아예 없으면 맞다고 하지 않는다
    assert_eq!(id_score("SMBIOS:*", &BoardFacts::EMPTY), 0);
    // 모르는 모양·PCI 번호 칸은 0
    for s in ["8086:1234", "ACPI:ELAN0001", "SUB:zz:*", "SUB:1854", ""] {
        assert_eq!(id_score(s, &lg), 0, "{s}");
    }
}

// ---------------------------------------------------------------- 가짜 블록
fn name_ptr() -> (*const u8, usize) {
    static N: &str = "fake board";
    (N.as_ptr(), N.len())
}

extern "efiapi" fn f_open(host: *const HostApi, _: *const DrvFiles) -> i32 {
    // SAFETY: 시험 호스트 표
    let h = unsafe { &*host };
    assert_eq!(h.magic, drvabi::HOST_MAGIC);
    0
}
extern "efiapi" fn f_probe(f: *const BoardFacts, p: *mut BoardPlan) -> i32 {
    // SAFETY: 시험 값
    let (f, p) = unsafe { (&*f, &mut *p) };
    match cstr(&f.smbios_vendor) {
        b"LG Electronics" => {
            p.off_mode = 1;
            p.flags = PLAN_THERMAL;
            p.off_wait_ms = 99_999; // 너무 김 → 0 으로 고쳐짐
            1
        }
        b"WEIRD" => {
            p.off_mode = 77; // 모르는 방식 → 0
            1
        }
        b"SMALLPLAN" => {
            p.size = 4;
            1
        }
        b"ERR" => -5,
        _ => 0,
    }
}
extern "efiapi" fn f_power_off(i: *const OffInfo) -> i32 {
    // SAFETY: 시험 값
    let i = unsafe { &*i };
    if i.cnt[0] == 0 { OFF_NOT_MINE } else { OFF_DONE }
}
extern "efiapi" fn f_thermal(t: *const ThermIn, out: *mut u32, _budget: u32) -> i32 {
    // SAFETY: 시험 값
    let t = unsafe { &*t };
    // SAFETY: 시험 값
    unsafe { *out = if t.temp_c > 100 { 3 } else { t.now.saturating_sub(1) } };
    1
}
extern "efiapi" fn f_wifi(op: u32) -> i32 {
    if op > 1 { -1 } else { 1 }
}

fn fake_api() -> &'static DrvApi {
    let (name, name_len) = name_ptr();
    let a = Box::new(BoardApi {
        magic: drvabi::DRV_MAGIC,
        abi_version: 1,
        size: core::mem::size_of::<BoardApi>() as u32,
        class: drvabi::CLASS_BOARD,
        drv_version: 1,
        _pad: 0,
        name,
        name_len,
        ids: core::ptr::NonNull::dangling().as_ptr(),
        ids_len: 0,
        bar: 0xFFFF_FFFF,
        dma_below_4g: 0,
        bar_uc_bytes: 0,
        dma_bytes: 0,
        open: f_open,
        probe: f_probe,
        power_off: f_power_off,
        thermal_poll: f_thermal,
        wifi_switch: f_wifi,
        fn_rsv: [0; 16],
        reserved: [0; 16],
    });
    // SAFETY: BoardApi 와 DrvApi 는 같은 크기 (drvabi const 검사) — 시험에서만 이렇게 본다
    unsafe { &*(Box::leak(a) as *mut BoardApi as *const DrvApi) }
}

fn files() -> &'static DrvFiles {
    Box::leak(Box::new(DrvFiles { count: 0, _pad: 0, files: [drvabi::FileRef { ptr: core::ptr::null(), len: 0 }; drvabi::MAX_FILES] }))
}

fn open_fake() -> (BoardBlock, &'static Rec) {
    let io: &'static Rec = Box::leak(Box::new(Rec::default()));
    let slot = leak_slot(io);
    // SAFETY: 위 가짜 표는 규칙대로 만들었다
    (unsafe { BoardBlock::open(fake_api(), slot, files()) }.unwrap(), io)
}

#[test]
fn probe_plan_is_checked() {
    let (b, _) = open_fake();
    let lg = facts("LG Electronics", "x", "", 0, 0);
    let Probe::Mine(p) = b.probe(&lg) else { panic!("mine") };
    assert_eq!((p.off_mode, p.flags, p.off_wait_ms), (1, PLAN_THERMAL, 0), "긴 기다림은 0(기본)으로");
    let Probe::Mine(p) = b.probe(&facts("WEIRD", "", "", 0, 0)) else { panic!() };
    assert_eq!(p.off_mode, 0, "모르는 끄기 방식은 코어 기본");
    assert_eq!(b.probe(&facts("SMALLPLAN", "", "", 0, 0)), Probe::Failed(-101));
    assert_eq!(b.probe(&facts("ERR", "", "", 0, 0)), Probe::Failed(-5));
    assert_eq!(b.probe(&facts("Dell Inc.", "", "", 0, 0)), Probe::NotMine);
}

#[test]
fn block_calls_are_checked() {
    let (b, _) = open_fake();
    let mut i = OffInfo { smi: 0, enable: 0, evt_len: 4, evt: [0; 2], cnt: [0x1804, 0], gpe: [0; 2], gpe_len: [0; 2], slp: [7, 0], wait_ms: 2000 };
    assert_eq!(b.power_off(&i), PowerOff::Done);
    i.cnt[0] = 0;
    assert_eq!(b.power_off(&i), PowerOff::NotMine);
    let t = ThermIn { temp_c: 70, now: 40, top: 45, floor: 20 };
    assert_eq!(b.thermal(&t, 1000), Some(39));
    assert_eq!(b.thermal(&ThermIn { temp_c: 101, ..t }, 1000), None, "바닥 아래 값은 버림");
    assert_eq!(b.wifi_switch(1), Some(1));
    assert_eq!(b.wifi_switch(9), Some(-1));
}

#[test]
fn open_failure_and_panic_stop_use() {
    // open 이 음수
    extern "efiapi" fn bad_open(_: *const HostApi, _: *const DrvFiles) -> i32 {
        -7
    }
    let io: &'static Rec = Box::leak(Box::new(Rec::default()));
    let slot = leak_slot(io);
    let api = fake_api();
    // SAFETY: 시험 — BoardApi 로 보고 open 칸을 바꾼다
    unsafe { (*(core::ptr::from_ref(api) as *mut BoardApi)).open = bad_open };
    assert!(matches!(unsafe { BoardBlock::open(api, slot, files()) }, Err(-7)));
    // 패닉을 알리면(fatal) 그 뒤로는 부르지 않는다
    let (b, io) = open_fake();
    let msg = b"boom";
    (b.slot.host.fatal)(b.slot.host.ctx, msg.as_ptr(), msg.len());
    assert!(b.slot.dead());
    assert_eq!(b.probe(&facts("LG Electronics", "", "", 0, 0)), Probe::Failed(-100));
    assert_eq!(b.power_off(&OffInfo { smi: 0, enable: 0, evt_len: 0, evt: [0; 2], cnt: [1, 0], gpe: [0; 2], gpe_len: [0; 2], slp: [0; 2], wait_ms: 0 }), PowerOff::NotMine);
    assert_eq!(b.thermal(&ThermIn { temp_c: 70, now: 40, top: 45, floor: 20 }, 1), None);
    assert_eq!(b.wifi_switch(1), None);
    assert!(io.log.borrow().iter().any(|l| l == "log boom"));
}

#[test]
fn host_table_port_slots_and_limits() {
    let io: &'static Rec = Box::leak(Box::new(Rec::default()));
    let slot = leak_slot(io);
    let h = &slot.host;
    // 포트 칸이 채워져 있고 모양이 맞다
    assert!(h.reserved[..SLOTS].iter().all(|&p| p != 0));
    assert!(h.reserved[SLOTS..].iter().all(|&p| p == 0));
    // SAFETY: 칸에 넣은 함수 주소를 같은 모양으로 되돌린다
    let (in16, out8, out16, in32, out32, in8): (PortIn16, PortOut8, PortOut16, PortIn32, PortOut32, PortIn8) = unsafe {
        (
            core::mem::transmute::<usize, PortIn16>(h.reserved[SLOT_IN16]),
            core::mem::transmute::<usize, PortOut8>(h.reserved[SLOT_OUT8]),
            core::mem::transmute::<usize, PortOut16>(h.reserved[SLOT_OUT16]),
            core::mem::transmute::<usize, PortIn32>(h.reserved[SLOT_IN32]),
            core::mem::transmute::<usize, PortOut32>(h.reserved[SLOT_OUT32]),
            core::mem::transmute::<usize, PortIn8>(h.reserved[SLOT_IN8]),
        )
    };
    assert_eq!(in16(h.ctx, 0x1804), 0x1234);
    out8(h.ctx, 0xB2, 0xA0);
    out16(h.ctx, 0x1804, 0x3C01);
    assert_eq!(in32(h.ctx, 0xCFC), 0xDEAD_BEEF);
    out32(h.ctx, 0xCF8, 1);
    assert_eq!(in8(h.ctx, 0x66), 0x5A);
    (h.delay_us)(h.ctx, 9_000_000);
    assert_eq!((h.ms)(h.ctx), 42);
    // 만지면 안 되는 칸은 0 읽기·버림
    assert_eq!((h.r32)(h.ctx, 0), 0);
    (h.w32)(h.ctx, 0, 5);
    assert_eq!((h.cfg_read)(h.ctx, 0), 0);
    assert_eq!((h.dma_size)(h.ctx), 0);
    let mut buf = [9u8; 8];
    (h.dma_read)(h.ctx, 0, buf.as_mut_ptr(), 8);
    assert_eq!(buf, [0; 8]);
    assert_eq!(
        *io.log.borrow(),
        ["inw 0x1804", "outb 0xb2 0xa0", "outw 0x1804 0x3c01", "inl 0xcfc", "outl 0xcf8 0x1", "inb 0x66", "delay 2000000"].map(String::from)
    );
    // ctx 가 널이면(잘못된 호출) 아무 일도 없다
    assert_eq!(in16(core::ptr::null_mut(), 1), 0);
    out8(core::ptr::null_mut(), 1, 1);
}

#[test]
fn table_fn_check() {
    let base = 0x10_0000u64;
    let mut m = std::vec![0u8; 0x400];
    let t = 0x100usize;
    let size = core::mem::size_of::<BoardApi>();
    for i in 0..BOARD_FNS {
        let o = t + V1_FN_OFF + 8 * i;
        m[o..o + 8].copy_from_slice(&(base + 0x10).to_le_bytes());
    }
    assert!(check_fns(&m, base, t, 1, size).is_ok());
    assert_eq!(check_fns(&m, base, t, 1, size - 8), Err(LoadErr::Table("size")));
    // 함수 칸이 이미지 밖
    let mut m2 = m.clone();
    m2[t + V1_FN_OFF..t + V1_FN_OFF + 8].copy_from_slice(&0xDEADu64.to_le_bytes());
    assert_eq!(check_fns(&m2, base, t, 1, size), Err(LoadErr::Table("fn")));
    // 쓰지 않는 칸에 값이 있으면 거절 (다음 판 표를 v1 으로 속임)
    let mut m3 = m.clone();
    let o = t + V1_FN_OFF + 8 * BOARD_FNS;
    m3[o..o + 8].copy_from_slice(&(base + 0x10).to_le_bytes());
    assert_eq!(check_fns(&m3, base, t, 1, size), Err(LoadErr::Table("fn-rsv")));
    // 더 새 판(abi 2)은 표가 더 커도 받는다 (앞부분만 쓴다)
    assert!(check_fns(&m, base, t, 2, size + 64).is_ok());
}
