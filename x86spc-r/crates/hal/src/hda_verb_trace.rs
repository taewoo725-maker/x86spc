// made in Kim.T.W. 수정일 : 2026-12-19
//! 호스트 시험 전용 (SOUND 블록 시험 계획 T0): **지금** `hda.rs` 가 코덱에 보내는 verb 순서를 가짜 코덱으로 기록해
//! `crates/hal/testdata/hda_verbs/*.txt` 로 굳힌다. ALC298 블록(1cdbff1e 에서 그대로 옮길 것)·핵심 정리(6-0) 뒤에도
//! 같은 기록이 나와야 한다 — 기록 파일은 고치지 않는다.
//!
//! ## 돌리는 법
//! - `hda.rs` 의 **진짜** 함수(`setup_codec`·`run_steps`·`shutdown`)를 그대로 부른다. 레지스터는 메모리 조각(가짜 BAR),
//!   명령은 직접 명령(ICOI 60h·ICII 64h·ICIS 68h) 길로 보낸다(`use_imm = true` — 보내는 verb 순서는 CORB 길과 같다).
//! - `uefi::stall` 대역(`hda_verb_shim.rs`)이 부를 때마다: ICIS.ICB 가 서 있으면 가짜 코덱이 답하고(기록 안 함),
//!   아니면 그 기다림을 `wait <µs>` 로 적는다 (85 ms 기다림·D0 확인 100 µs 간격 등).
//! - `reopen` 은 `open_ctrl` 의 PCI·MMIO 부분(포트 I/O·wbinvd)을 호스트에서 돌릴 수 없어, 그 안의 코덱 쪽만 똑같이 흉내 낸다:
//!   `open_ctrl` 이 지우는 값(quirk·dead·cmd_failed·nused·used_cad) 지우기 → 코덱마다 `setup_codec`. 코덱은 첫 열기 뒤 상태를 그대로 가진다
//!   (링크 리셋이 코덱을 처음 상태로 되돌리는 PC 라면 `reopen` 기록은 `init` 기록과 같아진다).
//! - 제품판(diag 꺼짐) 기준. diag 판은 퀴크 조회 앞에서 GPIO 읽기 4개(F00 11h·F15·F16·F17)를 더 보낸다 → `cfg(feature = "diag")` 에서는 비교하지 않는다.
//!
//! ## 가짜 코덱의 답 (리눅스 `codec#0` 덤프 모양을 따른 값 — 실제 덤프가 아니다)
//! - 뿌리(노드 0): F00 00h = 코덱 ID, 04h = 0x00010001 (AFG 노드 1 하나).
//! - AFG(노드 1): 05h = 0x101 (AFG), 04h = 0x00020023 (위젯 0x02~0x24), 11h = 0x40000002, 12h·0Dh = 0, F20 = SSID,
//!   전원 처음 D3 (F05 = 0x33, 첫 부팅을 가정) — 705 를 받으면 곧바로 D0 (F05 = 0x00).
//! - DAC 0x02·0x03: caps 0x0000041D, 출력 앰프 0x00025757 (0 dB = 0x57). ADC 0x08·0x09: caps 0x0010051B, 연결 0x23·0x22.
//! - 스피커 핀(ALC298 = 0x17, ALC230/236 = 0x14): caps 0x0040058D, pincaps 0x00010014 (OUT·EAPD·감지), 설정 0x90170110 (내장 스피커).
//! - 이어폰 핀 0x21: caps 0x0040058D, pincaps 0x0001001C (OUT·HP·EAPD·감지), 설정 0x04211020(ALC298)·0x02211030(ALC230/236), 연결 0x02·0x03.
//! - 나머지 핀은 설정 0x411111F0·0x40xxxxxx (연결 없음) 또는 입력 전용, 0x20 = Realtek 벤더 노드(COEF), 빈 번호 = 0x00F00000(벤더).
//! - 핀 전원 F05 = 0 (이미 D0), F09 = 0 (아무것도 안 꽂힘), F07·707 은 값을 기억, 나머지 설정 verb 는 0 을 돌려준다.
//! - ALC230(시험 PC 2번, SSID 17AA:3811)은 리눅스에서 ALC236 과 같은 꼴이라 같은 위젯 표, ALC236(8번)의 SSID 1028:0A61 은 가정 값.

use super::*;
use std::boxed::Box;
use std::cell::RefCell;
use std::format;
use std::rc::Rc;
use std::string::String;
use std::vec;
use std::vec::Vec;

#[derive(Clone, Copy, Default)]
struct Node {
    caps: u32,
    pincaps: u32,
    config: u32,
    outamp: u32,
    inamp: u32,
    conn: &'static [u8],
    ps: u8,
    pinctl: u8,
}

const VENDOR: Node = Node { caps: 0x00F0_0000, pincaps: 0, config: 0, outamp: 0, inamp: 0, conn: &[], ps: 0, pinctl: 0 };

struct Codec {
    vid: u32,
    ssid: u32,
    nodes: Vec<Node>,
    /// AFG 전원 (set = act)
    afg_ps: u8,
}

const W_FIRST: usize = 0x02;
const W_COUNT: usize = 0x23;

fn dac() -> Node {
    Node { caps: 0x0000_041D, outamp: 0x0002_5757, ..VENDOR }
}
fn adc(c: &'static [u8]) -> Node {
    Node { caps: 0x0010_051B, inamp: 0x8005_1F17, conn: c, ..VENDOR }
}
fn out_pin(config: u32, pincaps: u32, c: &'static [u8]) -> Node {
    Node { caps: 0x0040_058D, pincaps, config, outamp: 0x8000_0000, conn: c, ..VENDOR }
}
fn in_pin(config: u32) -> Node {
    Node { caps: 0x0040_048B, pincaps: 0x0000_3724, config, inamp: 0x0003_0003, ..VENDOR }
}
fn mixer(c: &'static [u8]) -> Node {
    Node { caps: 0x0020_010B, inamp: 0x8005_1F17, conn: c, ..VENDOR }
}

impl Codec {
    fn blank(vid: u32, ssid: u32) -> Self {
        let mut nodes = vec![VENDOR; W_FIRST + W_COUNT];
        nodes[0] = Node::default();
        nodes[1] = Node::default();
        Self { vid, ssid, nodes, afg_ps: 0x33 }
    }

    /// ALC298 (LG 그램 꼴: 스피커 0x17, 이어폰 0x21 — 0번 PC 실기 `pins 17,21`)
    fn alc298(ssid: u32) -> Self {
        let mut c = Self::blank(0x10EC_0298, ssid);
        let n = &mut c.nodes;
        n[0x02] = dac();
        n[0x03] = dac();
        n[0x06] = Node { caps: 0x0000_0611, ..VENDOR }; // 디지털 출력 변환기
        n[0x08] = adc(&[0x23]);
        n[0x09] = adc(&[0x22]);
        n[0x0B] = mixer(&[0x18, 0x19, 0x1A, 0x1B, 0x1D]);
        n[0x12] = Node { caps: 0x0040_040B, pincaps: 0x20, config: 0x90A6_0130, ..VENDOR };
        n[0x13] = Node { caps: 0x0040_040B, pincaps: 0x20, config: 0x4111_11F0, ..VENDOR };
        n[0x14] = out_pin(0x4111_11F0, 0x0001_0014, &[0x02, 0x03]);
        n[0x17] = out_pin(0x9017_0110, 0x0001_0014, &[0x02, 0x03, 0x06]);
        n[0x18] = in_pin(0x4111_11F0);
        n[0x19] = in_pin(0x04A1_1030);
        n[0x1A] = in_pin(0x4111_11F0);
        n[0x1D] = Node { caps: 0x0040_0400, pincaps: 0x20, config: 0x4040_0001, ..VENDOR };
        n[0x1E] = Node { caps: 0x0040_0781, pincaps: 0x14, config: 0x4111_11F0, conn: &[0x06], ..VENDOR };
        n[0x20] = Node { caps: 0x00F0_0040, ..VENDOR };
        n[0x21] = out_pin(0x0421_1020, 0x0001_001C, &[0x02, 0x03]);
        n[0x22] = mixer(&[0x18, 0x19, 0x1A, 0x1D, 0x0B, 0x12, 0x13]);
        n[0x23] = mixer(&[0x18, 0x19, 0x1A, 0x1D, 0x0B, 0x12, 0x13]);
        c
    }

    /// ALC236·ALC230 (리눅스 ALC256 집안 꼴: 스피커 0x14 → 0x02 하나, 이어폰 0x21 → 0x02·0x03)
    fn alc236(vid: u32, ssid: u32) -> Self {
        let mut c = Self::blank(vid, ssid);
        let n = &mut c.nodes;
        n[0x02] = dac();
        n[0x03] = dac();
        n[0x08] = adc(&[0x23]);
        n[0x09] = adc(&[0x22]);
        n[0x12] = Node { caps: 0x0040_040B, pincaps: 0x20, config: 0x90A6_0130, ..VENDOR };
        n[0x13] = Node { caps: 0x0040_040B, pincaps: 0x20, config: 0x4000_0000, ..VENDOR };
        n[0x14] = out_pin(0x9017_0110, 0x0001_0014, &[0x02]);
        n[0x18] = in_pin(0x4111_11F0);
        n[0x19] = in_pin(0x03A1_1020);
        n[0x1A] = in_pin(0x4111_11F0);
        n[0x1B] = Node { caps: 0x0040_058F, pincaps: 0x0001_373C, config: 0x4111_11F0, outamp: 0x8000_0000, inamp: 0x0003_0003, conn: &[0x02, 0x03], ..VENDOR };
        n[0x1D] = Node { caps: 0x0040_0400, pincaps: 0x20, config: 0x4078_9B2D, ..VENDOR };
        n[0x1E] = Node { caps: 0x0040_0781, pincaps: 0x14, config: 0x4111_11F0, conn: &[0x02], ..VENDOR };
        n[0x20] = Node { caps: 0x00F0_0040, ..VENDOR };
        n[0x21] = out_pin(0x0221_1030, 0x0001_001C, &[0x02, 0x03]);
        n[0x22] = mixer(&[0x18, 0x19, 0x1A, 0x1B, 0x1D, 0x13, 0x12]);
        n[0x23] = mixer(&[0x18, 0x19, 0x1A, 0x1B, 0x1D, 0x13, 0x12]);
        c
    }

    fn param(&self, nid: usize, p: u32) -> u32 {
        match (nid, p) {
            (0, 0x00) => self.vid,
            (0, 0x04) => 0x0001_0001,
            (1, 0x04) => ((W_FIRST as u32) << 16) | W_COUNT as u32,
            (1, 0x05) => 0x0000_0101,
            (1, 0x11) => 0x4000_0002,
            (0 | 1, _) => 0,
            (n, _) if n >= self.nodes.len() => 0,
            (n, 0x09) => self.nodes[n].caps,
            (n, 0x0C) => self.nodes[n].pincaps,
            (n, 0x0E) => self.nodes[n].conn.len() as u32,
            (n, 0x12) => self.nodes[n].outamp,
            (n, 0x0D) => self.nodes[n].inamp,
            _ => 0,
        }
    }

    /// 코덱 하나의 답 (`payload` = 20비트)
    fn answer(&mut self, nid: usize, payload: u32) -> u32 {
        if matches!(payload >> 16, 0x2..=0x5 | 0xA..=0xD) {
            return 0; // 4비트 verb (형식·앰프·COEF 번호·값) — 쓰기는 0, 읽기는 쓰지 않음
        }
        let (v, d) = (payload >> 8, payload & 0xFF);
        let afg = nid == 1;
        let has = nid < self.nodes.len();
        match v {
            0xF00 => self.param(nid, d),
            0xF02 if has => {
                let c = self.nodes[nid].conn;
                (0..4).filter_map(|k| c.get(d as usize + k).map(|&x| u32::from(x) << (8 * k))).sum()
            }
            0xF05 if afg => u32::from(self.afg_ps),
            0xF05 if has => u32::from(self.nodes[nid].ps),
            0x705 if afg => {
                self.afg_ps = ((d & 0xF) * 0x11) as u8;
                0
            }
            0x705 if has => {
                self.nodes[nid].ps = ((d & 0xF) * 0x11) as u8;
                0
            }
            0xF1C if has => self.nodes[nid].config,
            0xF20 if afg => self.ssid,
            0xF07 if has => u32::from(self.nodes[nid].pinctl),
            0x707 if has => {
                self.nodes[nid].pinctl = d as u8;
                0
            }
            _ => 0,
        }
    }
}

/// 가짜 컨트롤러 + 기록
struct Rig {
    regs: Vec<u32>,
    dma: Vec<u64>,
    codec: Rc<RefCell<Codec>>,
    log: Rc<RefCell<String>>,
    hda: Hda,
}

impl Rig {
    fn new(codec: Codec, block: Option<&'static dyn SoundHook>) -> Box<Self> {
        let regs = vec![0u32; 0x400 / 4];
        let dma = vec![0u64; DMA_BYTES / 8];
        let (bar, dmaa) = (regs.as_ptr() as usize, dma.as_ptr() as usize);
        let hda = Hda {
            bar,
            dma: dmaa,
            dma_shared: dmaa,
            wb: false,
            pci: (0, 0x1F, 3),
            corb_n: 256,
            rirb_n: 256,
            rirb_rp: 0,
            use_imm: true,
            corb_seen_ok: false,
            ctrl_intel: true,
            cmd_failed: false,
            dead: DeadCodecs::new(),
            resyncs: 0,
            skipped: 0,
            rirb_ovr: false,
            cmei: false,
            orig_pci: None,
            quirk: None,
            block,
            blk: None,
            sd: 0,
            sd_index: 0,
            use_posbuf: false,
            pos_estimated: false,
            upath: [UsedPath::default(); 4],
            nused: 0,
            used_cad: -1,
            analog_only: 0,
            hp_tick: 0,
            hp_dead: false,
            pref: 0,
            codecs: 1,
            outs: 0,
            ctrls: 0,
            dma_off: 0,
            maps: DmaMaps::default(),
            info: Info::new(),
        };
        let codec = Rc::new(RefCell::new(codec));
        let log = Rc::new(RefCell::new(String::new()));
        let (c2, l2) = (codec.clone(), log.clone());
        crate::uefi::set_stall_hook(Some(Box::new(move |us| {
            let ics = bar + 0x68;
            // SAFETY: 가짜 BAR (이 시험이 가진 `regs` 조각 안, `Hda` 와 같은 volatile 읽기·쓰기)
            unsafe {
                if core::ptr::read_volatile(ics as *const u16) & 1 != 0 {
                    let verb = core::ptr::read_volatile((bar + 0x60) as *const u32);
                    let (cad, nid, pay) = (verb >> 28, (verb >> 20) & 0xFF, verb & 0xF_FFFF);
                    let r = if cad == 0 { c2.borrow_mut().answer(nid as usize, pay) } else { 0 };
                    l2.borrow_mut().push_str(&format!("{cad:X} {nid:02X} {pay:05X} {verb:08X} -> {r:08X}\n"));
                    core::ptr::write_volatile((bar + 0x64) as *mut u32, r);
                    core::ptr::write_volatile(ics as *mut u16, 2);
                } else {
                    l2.borrow_mut().push_str(&format!("wait {us}us\n"));
                }
            }
        })));
        Box::new(Self { regs, dma, codec, log, hda })
    }

    fn take(&self) -> String {
        core::mem::take(&mut *self.log.borrow_mut())
    }

    /// `init_inner`·`open_ctrl` 의 코덱 고리 (코덱 0 만)
    fn open_codecs(&mut self, t: &BspToken) -> u32 {
        let mut dacs = 0;
        self.hda.nused = 0;
        self.hda.used_cad = -1;
        for cad in 0..15u32 {
            if self.hda.codecs & (1 << cad) != 0 {
                dacs += self.hda.setup_codec(t, cad, self.hda.analog_only);
            }
        }
        dacs
    }

    /// `reopen` 의 코덱 쪽: `open_ctrl` 이 지우는 값을 지우고 코덱 고리
    fn reopen_codecs(&mut self, t: &BspToken) -> u32 {
        self.hda.info = Info::new();
        self.hda.use_imm = true; // (실제는 CORB 로 다시 시작 — verb 순서는 같음)
        self.hda.corb_seen_ok = false;
        self.hda.cmd_failed = false;
        self.hda.dead = DeadCodecs::new();
        self.hda.quirk = None;
        self.hda.blk = None;
        self.open_codecs(t)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        crate::uefi::set_stall_hook(None);
        let _ = (&self.regs, &self.dma, &self.codec);
    }
}

/// 한 경우의 기록 묶음
struct Traces {
    init: String,
    shutdown: String,
    reopen: String,
    pins: String,
}

fn run_full(codec: &dyn Fn() -> Codec, block: Option<&'static dyn SoundHook>) -> Traces {
    // SAFETY: 시험 스레드 하나에서만 쓰는 표식 (BspToken 은 값이 없는 표식)
    let t = unsafe { BspToken::new() };
    let mut rig = Rig::new(codec(), block);
    let dacs = rig.open_codecs(&t);
    let init = rig.take();
    let pins = format!("dacs {dacs} info{}", rig.hda.info.as_str());
    rig.hda.shutdown(&t);
    let shutdown = rig.take();
    drop(rig);
    // reopen: 끝내기 전의 열린 손잡이에서 다시 열기 (shutdown 뒤가 아니라)
    let mut rig = Rig::new(codec(), block);
    rig.open_codecs(&t);
    rig.take();
    rig.reopen_codecs(&t);
    let reopen = rig.take();
    Traces { init, shutdown, reopen, pins }
}

/// 퀴크 단계만 (`run_steps` — 블록 `init`·`close` 와 바로 견줄 것)
fn run_steps_only(steps: &[QStep]) -> String {
    // SAFETY: 위와 같음
    let t = unsafe { BspToken::new() };
    let mut rig = Rig::new(Codec::alc298(0), None);
    rig.hda.run_steps(&t, 0, 1, steps);
    rig.take()
}

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/hda_verbs");

fn header(name: &str, what: &str) -> String {
    format!(
        "# HDA verb 기록 (SOUND 블록 시험 T0, 0.5.8 = 1cdbff1e 코드, 제품판) — {name}\n# {what}\n# 줄: cad nid payload verb32 -> 답  |  wait <us> = stall\n"
    )
}

/// 기록 파일과 견준다. `HDA_VERBS_BLESS=1` 이면 없는 파일만 새로 만든다 (있는 파일은 절대 덮지 않음).
fn check(file: &str, text: &str, errs: &mut Vec<String>) {
    let path = format!("{DIR}/{file}");
    match std::fs::read(&path) {
        Ok(b) => {
            if b != text.as_bytes() {
                errs.push(format!("{file}: 지금 코드의 verb 기록이 굳힌 기록과 다름"));
            }
        }
        Err(_) if std::env::var_os("HDA_VERBS_BLESS").is_some() => {
            std::fs::create_dir_all(DIR).expect("testdata 폴더");
            std::fs::write(&path, text.as_bytes()).expect("기록 쓰기");
        }
        Err(_) => errs.push(format!("{file}: 기록 파일 없음 (HDA_VERBS_BLESS=1 로 한 번 만든다)")),
    }
}

fn verbs(s: &str) -> usize {
    s.lines().filter(|l| l.contains("->")).count()
}

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(not(feature = "diag"))]
#[test]
fn alc298_quirk_traces_are_frozen() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut errs = Vec::new();
    for q in QUIRKS {
        let ssid = q.ssid;
        let n = match q.on_open {
            [QStep::AmpsOn(n)] => usize::from(*n),
            _ => panic!("ALC298 표는 AmpsOn 한 단계"),
        };
        let tag = format!("alc298_{ssid:08X}");
        let open = run_steps_only(q.on_open);
        let close = run_steps_only(q.on_close);
        assert_eq!(verbs(&open), if n == 4 { 524 } else { 280 }, "{tag} on_open verb 수");
        assert_eq!(verbs(&close), if n == 4 { 56 } else { 28 }, "{tag} on_close verb 수");
        assert!(open.lines().chain(close.lines()).all(|l| l.starts_with("0 20 ")), "{tag}: 앰프 단계는 노드 0x20 COEF 만");
        check(&format!("{tag}_open.txt"), &(header(&tag, &format!("{} on_open (앰프 {n}개 켜기)만", q.name)) + &open), &mut errs);
        check(&format!("{tag}_close.txt"), &(header(&tag, &format!("{} on_close (앰프 {n}개 끄기)만", q.name)) + &close), &mut errs);
        let full = run_full(&|| Codec::alc298(ssid), None);
        assert!(full.init.contains(&open), "{tag}: init 안에 on_open 이 그대로");
        assert!(full.shutdown.ends_with(&close), "{tag}: shutdown 끝이 on_close");
        assert!(full.reopen.contains(&open), "{tag}: reopen 도 on_open 을 다시 보냄");
        assert!(full.pins.contains("pins 17,21"), "{tag}: 0번 PC 실기처럼 핀 17·21 ({})", full.pins);
        let what = format!("{} — 코덱 열기 전체 (setup_codec, AFG 처음 D3) / {}", q.name, full.pins);
        check(&format!("{tag}_init.txt"), &(header(&tag, &what) + &full.init), &mut errs);
        check(&format!("{tag}_shutdown.txt"), &(header(&tag, "Hda::shutdown (핀 끄기·변환기 스트림 0 → on_close)") + &full.shutdown), &mut errs);
        check(&format!("{tag}_reopen.txt"), &(header(&tag, "reopen 의 코덱 쪽 (open_ctrl 의 값 지우기 → setup_codec, 코덱은 열린 상태 그대로)") + &full.reopen), &mut errs);
    }
    assert!(errs.is_empty(), "{errs:#?}");
}

#[cfg(not(feature = "diag"))]
#[test]
fn generic_codec_traces_are_frozen() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut errs = Vec::new();
    let cases: [(&str, &str, fn() -> Codec); 2] = [
        ("alc230_17AA3811", "ALC230 (시험 PC 2번 꼴, 퀴크 없음)", || Codec::alc236(0x10EC_0230, 0x17AA_3811)),
        ("alc236_10280A61", "ALC236 (시험 PC 8번 꼴, 퀴크 없음, SSID 가정)", || Codec::alc236(0x10EC_0236, 0x1028_0A61)),
    ];
    for (tag, name, mk) in cases {
        let full = run_full(&mk, None);
        assert!(full.pins.contains("pins 14,21"), "{tag}: 실기처럼 핀 14·21 ({})", full.pins);
        assert!(!full.init.contains(" 20 5"), "{tag}: 퀴크 없음 → COEF 안 씀");
        let what = format!("{name} — 코덱 열기 전체 (setup_codec, AFG 처음 D3) / {}", full.pins);
        check(&format!("{tag}_init.txt"), &(header(tag, &what) + &full.init), &mut errs);
        check(&format!("{tag}_shutdown.txt"), &(header(tag, "Hda::shutdown (핀 끄기·변환기 스트림 0)") + &full.shutdown), &mut errs);
        check(&format!("{tag}_reopen.txt"), &(header(tag, "reopen 의 코덱 쪽 (open_ctrl 의 값 지우기 → setup_codec, 코덱은 열린 상태 그대로)") + &full.reopen), &mut errs);
    }
    assert!(errs.is_empty(), "{errs:#?}");
}

// ================================================================ 블록 길 (SOUND 블록 시험 T1·T2·T3·T4·T5)
// 같은 가짜 코덱·같은 `setup_codec`·`shutdown` 인데 ALC298 준비를 **진짜 ALC298_v1 블록 코드 + 진짜 호스트 다리(drvmgr::sound)** 로 하게 하고,
// 보낸 verb 열이 굳힌 기록 71 개와 줄마다 같은지 본다. (머리 `#` 줄은 빼고 본문만 견준다 — 머리에 진단 줄 글이 들어 있다)

#[cfg(not(feature = "diag"))]
mod block_path {
    use super::*;
    use block_hook::HalIo;
    use drvabi::sound::{BlockIo, BlockResult, CodecInfo, SoundApi, SoundHook};
    use drvmgr::sound::SoundBlock;
    use std::sync::OnceLock;

    fn body(s: &str) -> String {
        s.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n")
    }

    fn frozen(file: &str) -> String {
        body(&std::fs::read_to_string(format!("{DIR}/{file}")).unwrap_or_else(|e| panic!("{file}: {e}")))
    }

    fn no_files() -> drvabi::DrvFiles {
        drvabi::DrvFiles { count: 0, _pad: 0, files: [drvabi::FileRef { ptr: core::ptr::null(), len: 0 }; drvabi::MAX_FILES] }
    }

    /// 진짜 ALC298_v1 블록을 진짜 호스트 다리에 꽂은 것 (한 번만 만든다)
    fn alc298_block() -> &'static SoundBlock {
        static B: OnceLock<&'static SoundBlock> = OnceLock::new();
        B.get_or_init(|| {
            let t = drv_sound_alc298_v1::abi::entry(drvabi::ENTRY_MAGIC, 1);
            assert_ne!(t, 0);
            // SAFETY: 블록 크레이트가 내주는 정적 표
            let api: &'static SoundApi = unsafe { &*(t as *const SoundApi) };
            let b: &'static mut SoundBlock = Box::leak(Box::new(SoundBlock::new(api, None)));
            b.open(&no_files()).expect("블록 open")
        })
    }

    fn ci(vid: u32, ssid: u32) -> CodecInfo {
        CodecInfo { cad: 0, afg: 1, vid, ssid, ..CodecInfo::default() }
    }

    #[cfg(not(feature = "diag"))]
    #[test]
    fn alc298_block_path_equals_frozen_traces() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let hook: &'static dyn SoundHook = alc298_block();
        // SAFETY: 시험 스레드 하나에서만 쓰는 표식
        let t = unsafe { BspToken::new() };
        for q in QUIRKS {
            let ssid = q.ssid;
            let tag = format!("alc298_{ssid:08X}");
            // 블록 init·close 만 (T2): 내장 `on_open`·`on_close` 기록과 같아야 한다
            let mut rig = Rig::new(Codec::alc298(0), Some(hook));
            let r = hook.init(&ci(0x10EC_0298, ssid), &mut HalIo { h: &mut rig.hda, t: &t, cad: 0, waited_us: 0 });
            assert_eq!(r, BlockResult::Done, "{tag}");
            assert_eq!(body(&rig.take()), frozen(&format!("{tag}_open.txt")), "{tag} init");
            let r = hook.close(&ci(0x10EC_0298, ssid), &mut HalIo { h: &mut rig.hda, t: &t, cad: 0, waited_us: 0 });
            assert_eq!(r, BlockResult::Done, "{tag}");
            assert_eq!(body(&rig.take()), frozen(&format!("{tag}_close.txt")), "{tag} close");
            drop(rig);
            // 코덱 열기·끝내기·다시 열기 전체 (T1): 블록 길이 내장 길과 같은 기록
            let full = run_full(&|| Codec::alc298(ssid), Some(hook));
            assert_eq!(body(&full.init), frozen(&format!("{tag}_init.txt")), "{tag} 열기 전체");
            assert_eq!(body(&full.shutdown), frozen(&format!("{tag}_shutdown.txt")), "{tag} 끝내기");
            assert_eq!(body(&full.reopen), frozen(&format!("{tag}_reopen.txt")), "{tag} 다시 열기");
            assert!(full.pins.contains("pins 17,21") && full.pins.contains(" blk") && !full.pins.contains("blkfail"), "{tag}: {}", full.pins);
        }
    }

    #[cfg(not(feature = "diag"))]
    #[test]
    fn alc298_block_leaves_other_codecs_alone() {
        // T3: 블록은 ALC230·ALC236(2번·8번 PC, 퀴크 없음)과 SSID 가 다른 ALC298 에는 `NotMine` — 일반 경로 기록이 한 줄도 안 바뀐다
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let hook: &'static dyn SoundHook = alc298_block();
        let cases: [(&str, fn() -> Codec); 2] =
            [("alc230_17AA3811", || Codec::alc236(0x10EC_0230, 0x17AA_3811)), ("alc236_10280A61", || Codec::alc236(0x10EC_0236, 0x1028_0A61))];
        for (tag, mk) in cases {
            let full = run_full(&mk, Some(hook));
            assert_eq!(body(&full.init), frozen(&format!("{tag}_init.txt")), "{tag}");
            assert_eq!(body(&full.shutdown), frozen(&format!("{tag}_shutdown.txt")), "{tag}");
            assert_eq!(body(&full.reopen), frozen(&format!("{tag}_reopen.txt")), "{tag}");
            assert!(!full.pins.contains("blk"), "{tag}: {}", full.pins);
        }
        // 같은 코덱 10EC:0298, 표에 없는 SSID (예: 17AA:383A) → 블록 NotMine, 내장 표도 없음 → COEF 한 번도 안 씀
        let full = run_full(&|| Codec::alc298(0x17AA_383A), Some(hook));
        assert!(!full.init.contains(" 20 5") && !full.init.contains(" 20 4"), "표에 없는 SSID 는 앰프를 건드리지 않는다");
        assert!(!full.pins.contains("blk"));
    }

    /// 가짜 블록: `junk` 개의 쓸데없는 COEF 번호 verb 를 보낸 뒤 정해진 결과를 돌려준다
    struct FakeHook {
        init: BlockResult,
        close: BlockResult,
        junk: u32,
    }

    impl SoundHook for FakeHook {
        fn init(&self, _c: &CodecInfo, io: &mut dyn BlockIo) -> BlockResult {
            for i in 0..self.junk {
                io.verb(0x20, 0x5_0000 | i);
            }
            self.init
        }
        fn close(&self, _c: &CodecInfo, _io: &mut dyn BlockIo) -> BlockResult {
            self.close
        }
    }

    fn fake(init: BlockResult, close: BlockResult, junk: u32) -> &'static dyn SoundHook {
        Box::leak(Box::new(FakeHook { init, close, junk }))
    }

    #[cfg(not(feature = "diag"))]
    #[test]
    fn failed_block_falls_back_to_built_in_table_same_boot() {
        // LG gram 16Z90S (1854:051E): 앰프 4개 = 열기 524 verb·끄기 56 verb
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mk = || Codec::alc298(0x1854_051E);
        let (fi, fs, fr) = (frozen("alc298_1854051E_init.txt"), frozen("alc298_1854051E_shutdown.txt"), frozen("alc298_1854051E_reopen.txt"));
        // 블록이 아무것도 안 하고 Failed → 내장 길이 그대로 (기록이 굳힌 것과 같다)
        let full = run_full(&mk, Some(fake(BlockResult::Failed, BlockResult::Failed, 0)));
        assert_eq!((body(&full.init), body(&full.shutdown), body(&full.reopen)), (fi.clone(), fs.clone(), fr));
        assert!(full.pins.contains("blkfail"), "{}", full.pins);
        // 블록이 10 개 보내다 Failed → 그 10 개 + 내장 길 전체 (같은 부팅 안에서 바로 이어서)
        let full = run_full(&mk, Some(fake(BlockResult::Failed, BlockResult::Failed, 10)));
        assert_eq!(verbs(&full.init), verbs(&fi) + 10);
        assert!(full.init.contains(&frozen_open_text()), "내장 on_open 이 그대로 이어진다");
        assert_eq!(body(&full.shutdown), fs, "블록이 못 켰으니 끝낼 때도 내장 on_close");
        // 블록이 NotMine → 내장 길
        let full = run_full(&mk, Some(fake(BlockResult::NotMine, BlockResult::NotMine, 0)));
        assert_eq!((body(&full.init), body(&full.shutdown)), (fi.clone(), fs.clone()));
        // 블록이 켰는데(Done) 끌 때 Failed → 내장 `on_close` 가 대신 앰프를 끈다 (끝내기 기록이 굳힌 것과 같다)
        let full = run_full(&mk, Some(fake(BlockResult::Done, BlockResult::Failed, 0)));
        assert_eq!(verbs(&full.init), verbs(&fi) - 524, "블록이 Done 이면 내장 앰프 켜기는 건너뛴다");
        assert_eq!(body(&full.shutdown), fs);
        // 블록이 켜고 끄기까지 Done → 내장 `on_close` 는 안 돈다
        let full = run_full(&mk, Some(fake(BlockResult::Done, BlockResult::Done, 0)));
        assert_eq!(verbs(&full.shutdown), verbs(&fs) - 56);
    }

    fn frozen_open_text() -> String {
        let mut s = frozen("alc298_1854051E_open.txt");
        s.push('\n');
        s
    }

    // ---------------------------------------------------------------- 나쁜 진짜 블록 (T4·T5): 호스트 다리가 막는다
    // 이 블록은 호스트 함수로 금지 verb 와 5000 개 verb 를 보낸다 — 금지는 코덱에 안 닿고, 2048 개 넘으면 -3 → Failed → 내장 길

    struct BadBlock(SoundApi);
    // SAFETY: 표 안의 포인터는 정적 상수만 가리킨다
    unsafe impl Sync for BadBlock {}

    static BAD_HOST: core::sync::atomic::AtomicPtr<drvabi::sound::SoundHost> = core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

    extern "efiapi" fn bad_open(h: *const drvabi::sound::SoundHost, _f: *const drvabi::DrvFiles) -> i32 {
        BAD_HOST.store(h as *mut _, core::sync::atomic::Ordering::SeqCst);
        0
    }
    extern "efiapi" fn bad_probe(_c: *const CodecInfo) -> u32 {
        100
    }
    extern "efiapi" fn bad_init(_c: *const CodecInfo, _p: *mut drvabi::sound::SoundPlan) -> i32 {
        // SAFETY: `bad_open` 이 받아 둔 호스트 표
        let h = unsafe { &*BAD_HOST.load(core::sync::atomic::Ordering::SeqCst) };
        let mut r = 0u32;
        let mut forbidden = 0;
        for (nid, p) in [(0x02u8, 0x7_0600u32), (0x02, 0x2_4011), (0x01, 0x7_FF00), (0x02, 0x7_2D01), (0x02, 0x7_0D01)] {
            if (h.verb)(h.ctx, nid, p, &mut r) == drvabi::sound::VERB_FORBIDDEN {
                forbidden += 1;
            }
        }
        assert_eq!(forbidden, 5, "금지 verb 는 호스트가 모두 막는다");
        for i in 0..5000u32 {
            (h.verb)(h.ctx, 0x20, 0x5_0000 | (i & 0xFFFF), &mut r);
        }
        0 // 블록은 성공이라고 우기지만 예산을 넘겼으니 호스트는 Failed 로 본다
    }
    extern "efiapi" fn bad_pick(_c: *const CodecInfo, _p: *const drvabi::sound::PinInfo, _n: u32, _o: *mut u8) -> u32 {
        0
    }
    extern "efiapi" fn bad_after(_c: *const CodecInfo, _p: *const drvabi::sound::PinInfo, _n: u32) -> i32 {
        0
    }
    extern "efiapi" fn bad_close(_c: *const CodecInfo) -> i32 {
        0
    }

    static BAD: BadBlock = BadBlock(SoundApi {
        magic: drvabi::DRV_MAGIC,
        abi_version: 1,
        size: core::mem::size_of::<SoundApi>() as u32,
        class: drvabi::CLASS_SOUND,
        drv_version: 1,
        _pad: 0,
        name: b"bad".as_ptr(),
        name_len: 3,
        ids: core::ptr::null(),
        ids_len: 0,
        bar: 0,
        dma_below_4g: 0,
        bar_uc_bytes: 0,
        dma_bytes: 0,
        open: bad_open,
        probe: bad_probe,
        init: bad_init,
        pick_pins: bad_pick,
        after_paths: bad_after,
        close: bad_close,
        reserved: [0; 16],
    });

    #[test]
    fn bad_real_block_is_stopped_by_the_host_and_built_in_table_takes_over() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let b: &'static mut SoundBlock = Box::leak(Box::new(SoundBlock::new(&BAD.0, None)));
        let hook: &'static dyn SoundHook = b.open(&no_files()).expect("open");
        let fi = frozen("alc298_1854051E_init.txt");
        let full = run_full(&|| Codec::alc298(0x1854_051E), Some(hook));
        // 코덱에 닿은 나쁜 verb 는 정확히 예산 2048 개, 금지 verb 는 0 개, 그 뒤에 내장 길 전체
        assert_eq!(verbs(&full.init), verbs(&fi) + 2048);
        for bad in [" 02 70600", " 02 24011", " 01 7FF00", " 02 72D01", " 02 70D01"] {
            // (내장 일반 길이 스스로 보내는 같은 verb 는 있다 — 블록 때문에 늘어난 것이 없어야 한다)
            assert_eq!(full.init.matches(bad).count(), fi.matches(bad).count(), "금지 verb{bad} 가 블록 때문에 코덱에 닿음");
        }
        assert!(full.init.contains(&frozen_open_text()), "내장 on_open 이 그대로 이어서 돈다");
        assert!(full.pins.contains("blkfail"), "{}", full.pins);
        assert_eq!(body(&full.shutdown), frozen("alc298_1854051E_shutdown.txt"), "블록이 못 켰으니 끝내기는 내장 길 그대로");
    }
}
