// made in Kim.T.W. 수정일 : 2026-12-19
//! 진짜 BOARD .DRV 파일 시험 (호스트, Windows): `tools\build_drv.ps1` 가 만든 `…\블록\BOARD\<이름>\<이름>_v1.DRV` 를 이 관리자의 PE 적재기로
//! 실행 메모리에 올려 진입점을 부르고, 표(머리·크기·함수 칸)를 확인한 뒤 진짜 함수들을 호스트 표 포트 칸 뒤에서 돌린다.
//! 파일이 없으면 그 블록은 건너뛴다 (`BOARD_DRV_DIR` 로 폴더를 바꿀 수 있다). 올리기 규칙(`load::load`)은 BOARD 를 아직 모르므로 같은 순서를 여기서 직접 한다.

use std::boxed::Box;
use std::string::String;

use super::tests::{Rec, facts, leak_slot};
use super::*;
use crate::{load, pe};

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

fn dir() -> String {
    std::env::var("BOARD_DRV_DIR").unwrap_or_else(|_| String::from("H:\\msx\\NEWmsx\\무선랜에 관한 모든것\\블록\\BOARD"))
}

/// 파일을 올려 표를 확인하고 `(표, 이미지 크기, 재배치 수)` 를 돌려준다. 파일이 없으면 `None`
fn load_board(name: &str) -> Option<(&'static DrvApi, usize)> {
    let path = std::format!("{}\\{name}\\{name}_v1.DRV", dir());
    let Ok(bytes) = std::fs::read(&path) else {
        std::eprintln!("{path} 없음 — 건너뜀");
        return None;
    };
    let img: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    let info = pe::parse(img).expect("PE 머리");
    let mem = exec_mem(info.image_size);
    let base = mem.as_ptr() as u64;
    let relocs = pe::map(img, mem, base).expect("펼치기");
    assert!(relocs > 0, "재배치가 있어야 표 주소가 맞다");
    // SAFETY: 진입점은 방금 펼치고 재배치한 이미지 안의 `efi_main` (drvabi 모양)
    let entry: drvabi::EntryFn = unsafe { core::mem::transmute::<usize, drvabi::EntryFn>(base as usize + info.entry) };
    // 표지가 다르면 아무것도 안 하고 0 (펌웨어가 실수로 실행해도 안전)
    assert_eq!(entry(0x1234, 1), 0);
    assert_eq!(entry(drvabi::ENTRY_MAGIC, 0), 0);
    let t = entry(drvabi::ENTRY_MAGIC, u64::from(drvabi::ABI_MAX));
    assert_ne!(t, 0);
    let off = (t as u64).checked_sub(base).expect("표 자리") as usize;
    // SAFETY: 이미지 메모리 (드라이버가 정적 값을 바꿨을 수 있어 새로 본다)
    let now: &[u8] = unsafe { core::slice::from_raw_parts(base as usize as *const u8, info.image_size) };
    // 공통 머리·BOARD 함수 칸: 공통 적재기가 BOARD 를 받게 되면 `check_table` 이 `Ok` 를 준다 (지금은 종류를 몰라 `ClassUnsupported`)
    match load::check_table(now, base, off, drvabi::CLASS_BOARD) {
        Ok(_) | Err(load::LoadErr::ClassUnsupported(drvabi::CLASS_BOARD)) => {}
        Err(e) => panic!("머리가 틀림: {}", e.word()),
    }
    let (abi, size) = (u32::from_le_bytes(now[off + 4..off + 8].try_into().unwrap()), u32::from_le_bytes(now[off + 8..off + 12].try_into().unwrap()) as usize);
    check_fns(now, base, off, abi, size).expect("BOARD 함수 칸");
    assert_eq!(u32::from_le_bytes(now[off + 12..off + 16].try_into().unwrap()), drvabi::CLASS_BOARD);
    // SAFETY: 위에서 확인한 표 (이미지는 풀지 않는다)
    Some((unsafe { &*(t as *const DrvApi) }, info.image_size))
}

fn open(api: &'static DrvApi, io: &'static Rec) -> BoardBlock {
    let files: &'static DrvFiles = Box::leak(Box::new(DrvFiles { count: 0, _pad: 0, files: [drvabi::FileRef { ptr: core::ptr::null(), len: 0 }; drvabi::MAX_FILES] }));
    // SAFETY: `check_fns` 를 통과한 표
    unsafe { BoardBlock::open(api, leak_slot(io), files) }.expect("open")
}

fn pc2() -> OffInfo {
    // SMI 없음 → 첫 줄 SCI_EN 확인 뒤 바로 깨우기 신호 → SLP (가짜 포트는 inw 로 늘 0x1234 를 돌려준다)
    OffInfo { smi: 0, enable: 0, evt_len: 4, evt: [0x1800, 0], cnt: [0x1804, 0], gpe: [0x1880, 0], gpe_len: [4, 0], slp: [7, 0], wait_ms: 1000 }
}

fn expected_off() -> std::vec::Vec<String> {
    let mut v: std::vec::Vec<String> = ["inw 0x1804", "outw 0x1802 0x0", "outw 0x1800 0xffff", "outb 0x1882 0x0", "outb 0x1880 0xff", "outb 0x1883 0x0", "outb 0x1881 0xff", "inw 0x1804", "outw 0x1804 0x1e34", "outw 0x1804 0x3e34", "delay 500000", "delay 500000"].map(String::from).to_vec();
    v.insert(0, String::from("log BOARD X: direct off"));
    v
}

fn run(name: &str, label: &str, probe_yes: &[BoardFacts], probe_no: &[BoardFacts]) -> Option<BoardBlock> {
    let (api, _) = load_board(name)?;
    let io: &'static Rec = Box::leak(Box::new(Rec::default()));
    let b = open(api, io);
    for f in probe_yes {
        assert!(matches!(b.probe(f), Probe::Mine(_)), "{name} 는 이 PC 를 알아야 한다");
    }
    for f in probe_no {
        assert_eq!(b.probe(f), Probe::NotMine, "{name} 는 이 PC 가 아니다");
    }
    // 끝내기 순서 (진짜 블록 코드, 호스트 표 포트 칸 경유)
    io.log.borrow_mut().clear();
    assert_eq!(b.power_off(&pc2()), PowerOff::Done);
    let mut want = expected_off();
    want[0] = std::format!("log BOARD {label}: direct off");
    assert_eq!(*io.log.borrow(), want, "{name}");
    // 전원 레지스터를 모르면 아무것도 안 한다
    io.log.borrow_mut().clear();
    let mut i = pc2();
    i.cnt = [0, 0];
    assert_eq!(b.power_off(&i), PowerOff::NotMine);
    assert!(io.log.borrow().is_empty());
    Some(b)
}

#[test]
fn real_lg_gram_drv() {
    let lg = facts("LG Electronics", "16Z90S-GA5VK", "0.1", 0x051E_1854, 0x051E_1854);
    let no = [facts("LENOVO", "82DQ", "Lenovo V14-ARE", 0x3811_17AA, 0), facts("Dell Inc.", "x", "", 0x0A61_1028, 0), BoardFacts::EMPTY];
    let Some(b) = run("LG_GRAM", "LG", &[lg], &no) else { return };
    // 열: 65℃ 이상이면 4 내림
    let t = ThermIn { temp_c: 70, now: 45, top: 45, floor: 20 };
    assert_eq!(b.thermal(&t, 1000), Some(41));
    assert_eq!(b.thermal(&ThermIn { temp_c: 40, now: 30, ..t }, 1000), Some(31));
    assert_eq!(b.wifi_switch(1), Some(-1));
}

#[test]
fn real_lenovo_v14_drv() {
    let v14 = facts("LENOVO", "82DQ", "Lenovo V14-ARE", 0x3811_17AA, 0);
    let no = [facts("LG Electronics", "16Z90S", "", 0x051E_1854, 0), facts("LENOVO", "80TV", "ideapad", 0x3811_17AA, 0), BoardFacts::EMPTY];
    let Some(b) = run("LENOVO_V14", "LENOVO_V14", &[v14], &no) else { return };
    assert_eq!(b.thermal(&ThermIn { temp_c: 90, now: 45, top: 45, floor: 20 }, 1000), None);
}

#[test]
fn real_lenovo_ideapad_drv() {
    let idea = facts("LENOVO", "80TV", "Lenovo ideapad 310-15IKB", 0x3811_17AA, 0);
    let no = [facts("LENOVO", "82DQ", "Lenovo V14-ARE", 0x3811_17AA, 0), facts("LG Electronics", "16Z90S", "", 0x051E_1854, 0), BoardFacts::EMPTY];
    let Some(b) = run("LENOVO_IDEAPAD", "LENOVO_IDEAPAD", &[idea], &no) else { return };
    // 가짜 포트(`Rec`)는 EC 가 아니라서 EC 가 영영 대답하지 않는 PC 와 같다 → 한도 안에서 포기하고 "모름/못 켬" (패닉·무한 반복 없음)
    let r = b.wifi_switch(drvabi::board::WIFI_SW_ON);
    assert!(matches!(r, Some(0) | Some(-3)), "{r:?}");
}
