// made in Kim.T.W. 수정일 : 2026-12-07
//! ASIX AX88772/772A/772B (USB2 100M) · AX88179/178A (USB3 기가) USB 유선 랜 드라이버 — 9.0.23 `uefi/usbnic_asix.c` 의 Rust 이식.
//!
//! **9.0.23 에서도 "미시험"(장치 없음)이었던 드라이버다.** 칩에 가는 제어 전송·벌크 전송·기록의 순서와 값이 C 와 한 건도 다르지 않다는 것을
//! C 원본을 가짜 장치에 붙여 뽑은 기준값(`testdata/asix_ref_expected.txt`, 3칩 × USB 2.0/3.0 × 4가지 상태 = 24건의 해시,
//! 만드는 도구 `rust\tools\asix_ref`)과 같은 가짜 장치로 맞춰 확인한다(아래 시험). 실기에서 맞는지는 아직 모른다.
//!
//! 레지스터 번호·비트 값은 ASIX 칩의 사실이다(9.0.23 이 U-Boot `asix.c`·`asix88179.c` 를 참고해 정한 값 — 코드는 C 판에서 옮김).
//! 제조사 전용 인터페이스(클래스 FF)만 맡는다. 하드웨어를 만지지 않는다: 전송·시간·기록은 [`Env`] 로 받는다. `unsafe` 없음.
//!
//! 받기: C 는 빈 끝점 읽기의 시간 제한 처리가 느려 25 ms 마다 한 번만 읽는다 — 그 간격도 그대로 옮겼다(속도는 느릴 수 있음).

use crate::r8152::{Attach, BulkErr};

/// 받기 버퍼 크기 (C `RX_BUF`) — AX88179 는 묶음 하나가 최대 24 KiB
pub const RX_BUF: usize = 24576;

/// 이 드라이버가 맡는 USB 장치 ID (9.0.23 `nicdb.c` 의 `DRV_ASIX` 줄)
pub fn is_asix(vid: u16, pid: u16) -> bool {
    matches!(
        (vid, pid),
        (0x0B95, 0x772A | 0x772B | 0x7720 | 0x7E2B | 0x1790 | 0x178A)
            | (0x2001, 0x4A00 | 0x1A02 | 0x3C05)
            | (0x0DF6, 0x0072)
            | (0x04E8, 0xA100)
            | (0x17EF, 0x304B)
            | (0x04B4, 0x3610)
            | (0x05AC, 0x1402)
            | (0x07D1, 0x3C05)
            | (0x0DB0, 0xA877)
            | (0x1557, 0x7720)
    )
}

/// AX88179/178A 계열인가 (C `do_match` 의 `is179`: 장치 번호만 본다)
pub fn is_ax88179(pid: u16) -> bool {
    matches!(pid, 0x1790 | 0x178A | 0x4A00 | 0x0072 | 0xA100 | 0x304B | 0x3610)
}

/// 칩 이름 (9.0.23 `nicdb.c` 의 칩 이름 칸)
pub fn chip_name(vid: u16, pid: u16) -> &'static str {
    match (vid, pid) {
        (0x0B95, 0x772A) => "ASIX AX88772A",
        (0x0B95, 0x772B | 0x7E2B) => "ASIX AX88772B",
        (0x0B95, 0x7720) => "ASIX AX88772",
        (0x0B95, 0x1790) => "ASIX AX88179",
        (0x0B95, 0x178A) => "ASIX AX88178A",
        (0x2001, 0x4A00) => "D-Link DUB-1312 (AX88179)",
        (0x0DF6, 0x0072) => "Sitecom (AX88179)",
        (0x04E8, 0xA100) => "Samsung (AX88179)",
        (0x17EF, 0x304B) => "Lenovo (AX88179)",
        (0x04B4, 0x3610) => "Cypress GX3 (AX88179)",
        (0x05AC, 0x1402) => "Apple USB Ethernet (AX88772)",
        (0x2001, 0x1A02) => "D-Link DUB-E100 C1 (AX88772)",
        (0x2001 | 0x07D1, 0x3C05) => "D-Link DUB-E100 (AX88772)",
        (0x0DB0, 0xA877) => "MSI (AX88772A)",
        (0x1557, 0x7720) => "0Q0 (AX88772)",
        _ => "ASIX AX88xxx",
    }
}

/// 드라이버가 바깥에 요구하는 것: Realtek 드라이버의 [`crate::r8152::Env`](벌크·시간·기록·끝점 멈춤 풀기) + 제조사 요청 번호를 고를 수 있는 제어 전송.
pub trait Env: crate::r8152::Env {
    /// 제조사 전용 제어 전송 (요청 형식 0x40 쓰기 / 0xC0 읽기, 요청 번호 `cmd`). `buf` 가 비면 자료 없음. 실패하면 `Err(상태 하위 16비트)`.
    fn vreq(&mut self, write: bool, cmd: u8, value: u16, index: u16, buf: &mut [u8]) -> Result<(), u32>;
}

// ---- AX88772 제조사 요청
const A7_SET_SW_MII: u8 = 0x06;
const A7_READ_MII: u8 = 0x07;
const A7_WRITE_MII: u8 = 0x08;
const A7_SET_HW_MII: u8 = 0x0a;
const A7_READ_EEPROM: u8 = 0x0b;
const A7_WRITE_RX_CTL: u8 = 0x10;
const A7_WRITE_IPG0: u8 = 0x12;
const A7_READ_NODE_ID: u8 = 0x13;
const A7_WRITE_NODE_ID: u8 = 0x14;
const A7_READ_PHY_ID: u8 = 0x19;
const A7_WRITE_MEDIUM: u8 = 0x1b;
const A7_WRITE_GPIOS: u8 = 0x1f;
const A7_SW_RESET: u8 = 0x20;
const A7_SW_PHY_SELECT: u8 = 0x22;
/// FD | RFC | TFC | PS | AC | RE
const A7_MEDIUM_DEFAULT: u16 = 0x0336;

// ---- AX88179 제조사 요청
const G_MAC: u8 = 0x01;
const G_PHY: u8 = 0x02;
const G_PHYID: u16 = 0x03;
/// 벌크 IN 묶음 설정 4종 (RX_BULKIN_QCTRL 에 쓰는 5바이트): USB3 · USB2 고속 · 100M · 그 밖
const G_BULKIN: [[u8; 5]; 4] = [[7, 0x4f, 0, 0x12, 0xff], [7, 0x20, 3, 0x16, 0xff], [7, 0xae, 7, 0x18, 0xff], [7, 0xcc, 0x4c, 0x18, 8]];

/// 드라이버 상태 (C 의 정적 변수들)
pub struct Asix {
    ep_in: u8,
    ep_out: u8,
    mps_out: u16,
    pid: u16,
    is179: bool,
    super_speed: bool,
    phase: u8,
    nerr: u32,
    link_up: bool,
    tx_n: u32,
    tx_bad: u32,
    rx_n: u32,
    rx_bad: u32,
    phy_id: u8,
    embd_phy: bool,
    was_started: bool,
    /// C 의 `io != 0` (켜져 있음)
    active: bool,
    link_next: u32,
    rx_next: u32,
    macaddr: [u8; 6],
    txb: [u8; 2048],
    rxb: [u8; RX_BUF],
    rx_len: usize,
    rx_pos: usize,
    /// AX88179: 남은 패킷 수 / 패킷 머리 위치
    rx_cnt: usize,
    rx_hdr: usize,
}

impl Default for Asix {
    fn default() -> Self {
        Self::new()
    }
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

impl Asix {
    pub const fn new() -> Self {
        Self {
            ep_in: 0,
            ep_out: 0,
            mps_out: 512,
            pid: 0,
            is179: false,
            super_speed: false,
            phase: 0,
            nerr: 0,
            link_up: false,
            tx_n: 0,
            tx_bad: 0,
            rx_n: 0,
            rx_bad: 0,
            phy_id: 0,
            embd_phy: false,
            was_started: false,
            active: false,
            link_next: 0,
            rx_next: 0,
            macaddr: [0; 6],
            txb: [0; 2048],
            rxb: [0; RX_BUF],
            rx_len: 0,
            rx_pos: 0,
            rx_cnt: 0,
            rx_hdr: 0,
        }
    }

    pub fn mac(&self) -> [u8; 6] {
        self.macaddr
    }

    fn vreq(&mut self, env: &mut dyn Env, wr: bool, cmd: u8, value: u16, index: u16, buf: &mut [u8]) -> bool {
        match env.vreq(wr, cmd, value, index, buf) {
            Ok(()) => true,
            Err(s) => {
                if self.nerr < 6 {
                    env.log_hex("NET.usb asix ctl_err cmd", u32::from(cmd));
                    env.log_hex("NET.usb asix ctl_err val", u32::from(value));
                    env.log_hex("NET.usb asix ctl_err st", s & 0xFFFF);
                }
                self.nerr += 1;
                false
            }
        }
    }

    /// 자료 없는 쓰기 요청
    fn cmd(&mut self, env: &mut dyn Env, cmd: u8, value: u16, index: u16) -> bool {
        self.vreq(env, true, cmd, value, index, &mut [])
    }

    fn mdelay(env: &mut dyn Env, ms: u32) {
        env.stall_us(ms * 1000);
    }

    fn log_mac(&self, env: &mut dyn Env) {
        let a = self.macaddr;
        env.log_hex("NET.usb asix mac_hi", u32::from(a[0]) << 16 | u32::from(a[1]) << 8 | u32::from(a[2]));
        env.log_hex("NET.usb asix mac_lo", u32::from(a[3]) << 16 | u32::from(a[4]) << 8 | u32::from(a[5]));
    }

    // ---------------------------------------------------------------- AX88772

    fn a7_mii_r(&mut self, env: &mut dyn Env, phy: u8, reg: u16) -> u16 {
        let mut b = [0u8; 2];
        self.cmd(env, A7_SET_SW_MII, 0, 0);
        self.vreq(env, false, A7_READ_MII, u16::from(phy), reg, &mut b);
        self.cmd(env, A7_SET_HW_MII, 0, 0);
        u16::from_le_bytes(b)
    }

    fn a7_mii_w(&mut self, env: &mut dyn Env, phy: u8, reg: u16, v: u16) {
        let mut b = v.to_le_bytes();
        self.cmd(env, A7_SET_SW_MII, 0, 0);
        self.vreq(env, true, A7_WRITE_MII, u16::from(phy), reg, &mut b);
        self.cmd(env, A7_SET_HW_MII, 0, 0);
    }

    fn a7_step(&mut self, env: &mut dyn Env) -> i32 {
        match self.phase {
            0 => {
                let mut b = [0u8; 2];
                if !self.cmd(env, A7_WRITE_GPIOS, 0xB0, 0) {
                    return -1; // RSE | GPO_2 | GPO2EN
                }
                Self::mdelay(env, 5);
                self.vreq(env, false, A7_READ_PHY_ID, 0, 0, &mut b);
                self.embd_phy = b[1] & 0x1f == 0x10;
                env.log_hex("NET.usb asix phyid", u32::from(b[1]));
                self.cmd(env, A7_SW_PHY_SELECT, u16::from(self.embd_phy), 0);
                self.phase = 1;
                0
            }
            1 => {
                self.cmd(env, A7_SW_RESET, 0x48, 0); // IPPD | PRL
                Self::mdelay(env, 150);
                self.phase = 2;
                0
            }
            2 => {
                self.cmd(env, A7_SW_RESET, 0x00, 0);
                Self::mdelay(env, 150);
                self.phase = 3;
                0
            }
            3 => {
                self.cmd(env, A7_SW_RESET, if self.embd_phy { 0x20 } else { 0x04 }, 0); // IPRL / PRTE
                Self::mdelay(env, 150);
                self.phase = 4;
                0
            }
            4 => {
                let mut b = [0u8; 2];
                self.cmd(env, A7_WRITE_RX_CTL, 0, 0);
                self.vreq(env, false, A7_READ_PHY_ID, 0, 0, &mut b);
                self.phy_id = b[1];
                let p = self.phy_id;
                self.a7_mii_w(env, p, 0, 0x8000); // BMCR_RESET
                Self::mdelay(env, 50);
                self.a7_mii_w(env, p, 4, 0x01E1); // ADVERTISE_ALL | CSMA
                let bm = self.a7_mii_r(env, p, 0);
                if bm & 0x1000 != 0 {
                    self.a7_mii_w(env, p, 0, bm | 0x0200); // 자동 협상 다시 시작
                }
                self.cmd(env, A7_WRITE_MEDIUM, A7_MEDIUM_DEFAULT, 0);
                self.cmd(env, A7_WRITE_IPG0, 0x15 | 0x0c, 0x12);
                self.phase = 5;
                0
            }
            5 => {
                let mut m = [0u8; 6];
                if self.pid == 0x772B {
                    // 772B: MAC 이 EEPROM 04h 부터
                    for i in 0..3u16 {
                        let mut t = [0u8; 2];
                        self.vreq(env, false, A7_READ_EEPROM, 4 + i, 0, &mut t);
                        m[usize::from(i) * 2] = t[0];
                        m[usize::from(i) * 2 + 1] = t[1];
                    }
                } else {
                    self.vreq(env, false, A7_READ_NODE_ID, 0, 0, &mut m);
                }
                self.macaddr = m;
                self.log_mac(env);
                let mut w = self.macaddr;
                self.vreq(env, true, A7_WRITE_NODE_ID, 0, 0, &mut w);
                self.cmd(env, A7_WRITE_RX_CTL, 0x0088, 0); // SO | AB
                let (i, o) = (self.ep_in, self.ep_out);
                env.clear_halt(i);
                env.clear_halt(o);
                self.phase = 6;
                1
            }
            _ => 1,
        }
    }

    // ---------------------------------------------------------------- AX88179

    fn g_w(&mut self, env: &mut dyn Env, reg: u8, d: &[u8]) -> bool {
        let mut b = [0u8; 8];
        let n = d.len().min(8);
        b[..n].copy_from_slice(&d[..n]);
        self.vreq(env, true, G_MAC, u16::from(reg), n as u16, &mut b[..n])
    }

    fn g_r(&mut self, env: &mut dyn Env, reg: u8, d: &mut [u8]) -> bool {
        let n = d.len() as u16;
        self.vreq(env, false, G_MAC, u16::from(reg), n, d)
    }

    fn g_pr(&mut self, env: &mut dyn Env, reg: u16) -> u16 {
        let mut b = [0u8; 2];
        self.vreq(env, false, G_PHY, G_PHYID, reg, &mut b);
        u16::from_le_bytes(b)
    }

    fn g_pw(&mut self, env: &mut dyn Env, reg: u16, v: u16) {
        let mut b = v.to_le_bytes();
        self.vreq(env, true, G_PHY, G_PHYID, reg, &mut b);
    }

    fn w16(&mut self, env: &mut dyn Env, reg: u8, v: u16) {
        self.g_w(env, reg, &v.to_le_bytes());
    }

    fn w8(&mut self, env: &mut dyn Env, reg: u8, v: u8) {
        self.g_w(env, reg, &[v]);
    }

    fn g_step(&mut self, env: &mut dyn Env) -> i32 {
        match self.phase {
            0 => {
                let mut m = [0u8; 6];
                self.g_r(env, 0x10, &mut m); // AX_NODE_ID
                self.macaddr = m;
                self.log_mac(env);
                self.w16(env, 0x26, 0x0000); // PHYPWR_RSTCTL: 0, IPRL
                self.w16(env, 0x26, 0x0020);
                Self::mdelay(env, 200);
                self.phase = 1;
                0
            }
            1 => {
                self.w8(env, 0x33, 0x03); // CLK_SELECT: ACS | BCS
                Self::mdelay(env, 200);
                self.phase = 2;
                0
            }
            2 => {
                self.g_w(env, 0x2e, &G_BULKIN[0]); // RX_BULKIN_QCTRL
                self.w8(env, 0x54, 0x52); // 물 높이 HIGH
                self.w8(env, 0x55, 0x34); // LOW
                self.w8(env, 0x34, 0x67); // RXCOE_CTL: IP|TCP|UDP|TCPV6|UDPV6
                self.w8(env, 0x35, 0x67); // TXCOE_CTL
                self.w16(env, 0x0b, 0x03AA); // RX_CTL: DROPCRCERR|IPE|START|AP|AMALL|AB
                self.w8(env, 0x24, 0x64); // MONITOR_MOD: PMETYPE|PMEPOL|RWMP
                self.w16(env, 0x22, 0x8173); // MEDIUM: RE|TXFC|RXFC|FD|GIGA|JUMBO
                self.phase = 3;
                0
            }
            3 => {
                self.g_pw(env, 0, 0x8000); // PHY 리셋
                for _ in 0..10 {
                    Self::mdelay(env, 50);
                    if self.g_pr(env, 0) & 0x8000 == 0 {
                        break;
                    }
                }
                self.g_pw(env, 4, 0x01E1 | 0x0C00); // ADVERTISE_ALL | CSMA | PAUSE
                self.g_pw(env, 9, 0x0200); // 1000 FULL
                let bm = self.g_pr(env, 0);
                self.g_pw(env, 0, bm | 0x1200); // 자동 협상 시작
                let (i, o) = (self.ep_in, self.ep_out);
                env.clear_halt(i);
                env.clear_halt(o);
                self.phase = 4;
                1
            }
            _ => 1,
        }
    }

    /// 링크가 올라오면: 속도에 맞춰 medium·벌크 IN 묶음 크기
    fn g_link_config(&mut self, env: &mut dyn Env) {
        let mut sts = [0u8; 1];
        let physr = self.g_pr(env, 0x11);
        let mut mode: u16 = 0x0130;
        self.g_r(env, 0x02, &mut sts);
        let s = sts[0];
        let q = if physr & 0xc000 == 0x8000 {
            mode |= 0x0001 | 0x0008 | 0x8040;
            if s & 4 != 0 {
                G_BULKIN[0]
            } else if s & 2 != 0 {
                G_BULKIN[1]
            } else {
                G_BULKIN[3]
            }
        } else if physr & 0xc000 == 0x4000 {
            mode |= 0x0200;
            if s & 6 != 0 { G_BULKIN[2] } else { G_BULKIN[3] }
        } else {
            G_BULKIN[3]
        };
        self.g_w(env, 0x2e, &q);
        if physr & 0x2000 != 0 {
            mode |= 0x0002; // 전이중
        }
        self.w16(env, 0x22, mode);
        env.log_hex("NET.usb asix physr", u32::from(physr));
        env.log_hex("NET.usb asix usbsts", u32::from(s));
    }

    // ---------------------------------------------------------------- Nic

    /// 장치를 찾았다고 알리고 시작 준비를 한다(끝점은 부르는 쪽이 서술자에서 찾아 넘긴다 — C `do_match`). 성공하면 `true` → [`Asix::step`] 을 0 이 아닐 때까지.
    pub fn probe(&mut self, env: &mut dyn Env, a: Attach) -> bool {
        let Attach { vid, pid, bcd_usb, ep_in, ep_out, mps_out } = a;
        env.log_hex("NET.usb asix vid", u32::from(vid));
        env.log_hex("NET.usb asix pid", u32::from(pid));
        env.log_hex("NET.usb asix ep_in", u32::from(ep_in));
        env.log_hex("NET.usb asix ep_out", u32::from(ep_out));
        env.log_hex("NET.usb asix bcdUSB", u32::from(bcd_usb));
        if ep_in == 0 || ep_out == 0 {
            env.log("NET.usb asix skip why=no_bulk_endpoints");
            env.log("NET.usb asix res=none");
            return false;
        }
        self.ep_in = ep_in;
        self.ep_out = ep_out;
        self.mps_out = if mps_out != 0 { mps_out } else { 512 };
        self.pid = pid;
        self.super_speed = bcd_usb >= 0x0300;
        self.is179 = is_ax88179(pid);
        self.active = true;
        self.phase = 0;
        self.nerr = 0;
        self.link_up = false;
        self.link_next = 0;
        self.rx_next = 0;
        self.rx_len = 0;
        self.rx_pos = 0;
        self.rx_cnt = 0;
        self.tx_n = 0;
        self.tx_bad = 0;
        self.rx_n = 0;
        self.rx_bad = 0;
        if self.was_started
            && let Some(r) = env.port_reset()
        {
            env.log_hex("NET.usb asix port_reset res", r & 0xFFFF);
            Self::mdelay(env, 300);
        }
        self.was_started = true;
        env.log(if self.is179 { "NET.usb asix chip=AX88179" } else { "NET.usb asix chip=AX88772" });
        env.log("NET.usb asix res=found");
        true
    }

    /// 초기화를 나눠 한다. 0 = 아직(다시 부름), 1 = 끝, -1 = 실패.
    pub fn step(&mut self, env: &mut dyn Env) -> i32 {
        let r = if self.is179 { self.g_step(env) } else { self.a7_step(env) };
        if r > 0 {
            env.log("NET.usb asix step=enabled");
            env.log_hex("NET.usb asix ctl_errors", self.nerr);
        }
        if self.nerr > 20 {
            return -1;
        }
        r
    }

    /// 케이블 연결 여부 (0.5초마다 PHY 의 BMSR 을 두 번 읽음 — 링크 비트는 한 번 떨어지면 걸려 있음)
    pub fn link(&mut self, env: &mut dyn Env) -> bool {
        let now = env.now_ms();
        if self.phase >= if self.is179 { 4 } else { 6 } && (now.wrapping_sub(self.link_next) as i32) >= 0 {
            self.link_next = now.wrapping_add(500);
            let bm = if self.is179 {
                self.g_pr(env, 1);
                self.g_pr(env, 1)
            } else {
                let p = self.phy_id;
                self.a7_mii_r(env, p, 1);
                self.a7_mii_r(env, p, 1)
            };
            let l = bm & 0x0004 != 0;
            if l != self.link_up {
                self.link_up = l;
                env.log_hex("NET.usb asix bmsr", u32::from(bm));
                if l && self.is179 {
                    self.g_link_config(env);
                }
            }
        }
        self.link_up
    }

    /// 프레임 하나 보내기. 0 = 보냄, -1 = 실패.
    pub fn tx(&mut self, env: &mut dyn Env, f: &[u8]) -> i32 {
        let n = f.len();
        if n == 0 || n > 1700 {
            return -1;
        }
        let mps = usize::from(self.mps_out);
        let hl = if self.is179 {
            let h2: u32 = if (n + 8).is_multiple_of(mps) { 0x8000_8000 } else { 0 };
            self.txb[0] = n as u8;
            self.txb[1] = (n >> 8) as u8;
            self.txb[2] = 0;
            self.txb[3] = 0;
            self.txb[4..8].copy_from_slice(&h2.to_le_bytes());
            8
        } else {
            let h = ((n as u32 ^ 0xffff) << 16).wrapping_add(n as u32);
            self.txb[..4].copy_from_slice(&h.to_le_bytes());
            4
        };
        self.txb[hl..hl + n].copy_from_slice(f);
        let mut l = n + hl;
        if !self.is179 && l.is_multiple_of(mps) {
            // 772: 짧은 패킷으로 끝내려고 4바이트 덧붙임
            self.txb[l..l + 4].copy_from_slice(&[0, 0, 0xff, 0xff]);
            l += 4;
        }
        let ep = self.ep_out;
        if let Err(e) = env.bulk_out(ep, &self.txb[..l], 200) {
            if self.tx_bad < 4 {
                let (s, st) = match e {
                    BulkErr::Timeout => (18, 0),
                    BulkErr::Other(s, st) => (s, st),
                };
                env.log_hex("NET.usb asix tx_err", s & 0xFFFF);
                env.log_hex("NET.usb asix tx_err st", st);
            }
            self.tx_bad += 1;
            return -1;
        }
        self.tx_n += 1;
        0
    }

    /// 다음 묶음을 `rxb` 에 채운다(25 ms 마다 한 번만 읽음). `true` = 채움.
    fn rx_fill(&mut self, env: &mut dyn Env) -> bool {
        let now = env.now_ms();
        if (now.wrapping_sub(self.rx_next) as i32) < 0 {
            return false;
        }
        self.rx_next = now.wrapping_add(25);
        let ep = self.ep_in;
        let l = match env.bulk_in(ep, &mut self.rxb, 1) {
            Ok(l) if l >= 4 => l.min(RX_BUF),
            Ok(_) | Err(BulkErr::Timeout) => return false,
            Err(BulkErr::Other(s, st)) => {
                if self.rx_bad < 4 {
                    env.log_hex("NET.usb asix rx_err", s & 0xFFFF);
                    env.log_hex("NET.usb asix rx_err st", st);
                    self.rx_bad += 1;
                }
                return false;
            }
        };
        self.rx_len = l;
        self.rx_pos = 0;
        self.rx_cnt = 0;
        if self.is179 {
            let h = le32(&self.rxb, l - 4);
            self.rx_cnt = (h & 0xffff) as usize;
            self.rx_hdr = (h >> 16) as usize;
            if self.rx_cnt == 0 || self.rx_hdr > l - 4 {
                self.rx_len = 0;
                self.rx_cnt = 0;
                return false;
            }
        }
        true
    }

    /// 받은 프레임 하나를 `out` 에 담고 길이를 돌려준다. 0 = 없음.
    pub fn rx(&mut self, env: &mut dyn Env, out: &mut [u8]) -> usize {
        if self.is179 {
            if self.rx_cnt == 0 {
                self.rx_len = 0;
                self.rx_pos = 0;
                if !self.rx_fill(env) {
                    return 0;
                }
            }
            if self.rx_hdr + 4 > self.rx_len {
                self.rx_cnt = 0;
                return 0;
            }
            let ph = le32(&self.rxb, self.rx_hdr);
            let pl = ((ph >> 16) & 0x1fff) as usize;
            let step = (pl + 7) & !7;
            if self.rx_pos + 2 + pl > self.rx_len || pl < 14 || ph & 0xA000_0000 != 0 {
                // CRC 오류·버림 표시
                self.rx_hdr += 4;
                self.rx_pos += step;
                self.rx_cnt -= 1;
                self.rx_bad += 1;
                return 0;
            }
            let r = pl.min(out.len());
            out[..r].copy_from_slice(&self.rxb[self.rx_pos + 2..self.rx_pos + 2 + r]);
            self.rx_hdr += 4;
            self.rx_pos += step;
            self.rx_cnt -= 1;
            self.rx_n += 1;
            return r;
        }
        if self.rx_pos >= self.rx_len {
            self.rx_pos = 0;
            self.rx_len = 0;
            if !self.rx_fill(env) {
                return 0;
            }
        }
        if self.rx_pos + 4 > self.rx_len {
            self.rx_pos = 0;
            self.rx_len = 0;
            return 0;
        }
        let h = le32(&self.rxb, self.rx_pos);
        if ((!h) >> 16) & 0x7ff != h & 0x7ff {
            self.rx_pos = 0;
            self.rx_len = 0;
            self.rx_bad += 1;
            return 0;
        }
        let pl = (h & 0x7ff) as usize;
        if pl < 14 || self.rx_pos + 4 + pl > self.rx_len {
            self.rx_pos = 0;
            self.rx_len = 0;
            self.rx_bad += 1;
            return 0;
        }
        let r = pl.min(out.len());
        out[..r].copy_from_slice(&self.rxb[self.rx_pos + 4..self.rx_pos + 4 + r]);
        self.rx_pos += 4 + ((pl + 1) & !1);
        self.rx_n += 1;
        r
    }

    /// 상태를 기록으로 남긴다.
    pub fn diag(&mut self, env: &mut dyn Env) {
        env.log_hex("NET.usb asix tx_ok", self.tx_n);
        env.log_hex("NET.usb asix tx_bad", self.tx_bad);
        env.log_hex("NET.usb asix rx_ok", self.rx_n);
        env.log_hex("NET.usb asix rx_bad", self.rx_bad);
        env.log_hex("NET.usb asix ctl_errors", self.nerr);
        if self.is179 {
            let v = self.g_pr(env, 1);
            env.log_hex("NET.usb asix bmsr", u32::from(v));
            let v = self.g_pr(env, 0x11);
            env.log_hex("NET.usb asix physr", u32::from(v));
        } else {
            let p = self.phy_id;
            let v = self.a7_mii_r(env, p, 1);
            env.log_hex("NET.usb asix bmsr", u32::from(v));
        }
    }

    /// 끄기 전에 받기를 멈춘다.
    pub fn stop(&mut self, env: &mut dyn Env) {
        if !self.active || self.phase < 4 {
            return;
        }
        if self.is179 {
            self.w16(env, 0x0b, 0);
            self.w16(env, 0x22, 0);
        } else {
            self.cmd(env, A7_WRITE_RX_CTL, 0, 0);
        }
        self.active = false;
        self.phase = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::r8152;
    use std::fmt::Write as _;

    #[test]
    fn id_table_matches_nicdb() {
        assert!(is_asix(0x0B95, 0x1790) && is_ax88179(0x1790));
        assert!(is_asix(0x0B95, 0x772B) && !is_ax88179(0x772B));
        assert!(is_asix(0x04E8, 0xA100) && is_ax88179(0xA100));
        assert!(is_asix(0x05AC, 0x1402) && !is_ax88179(0x1402));
        assert!(!is_asix(0x0B95, 0x1234), "그 밖의 ASIX 는 드라이버 없음");
        assert!(!is_asix(0x0BDA, 0x8153));
        assert!(!r8152::is_r8152(0x0B95, 0x1790));
        assert_eq!(chip_name(0x2001, 0x4A00), "D-Link DUB-1312 (AX88179)");
    }

    // ---- rust\tools\asix_ref\asix_ref.c 의 가짜 장치와 해시 방식을 그대로 옮긴 것
    const PIDS: [u16; 3] = [0x7720, 0x772B, 0x1790];
    struct Fake {
        hh: u64,
        chip: usize,
        seed: u32,
        mii: [u16; 32],
        gphy: [u16; 32],
        nctl: u32,
        nbulk: u32,
        nbin: u32,
        net_t: u32,
    }

    impl Fake {
        fn hp(&mut self, s: &str) {
            for b in s.bytes() {
                self.hh = (self.hh ^ u64::from(b)).wrapping_mul(1099511628211);
            }
        }
        fn ctl_common(&mut self, rt: u8, rq: u8, v: u16, i: u16, buf: &mut [u8]) -> Result<(), u32> {
            self.nctl += 1;
            if self.seed == 3 && self.nctl == 5 {
                self.hp(&format!("VRFAIL rq={rq:02X}\n"));
                return Err(7);
            }
            let mut s = format!("VR rt={rt:02X} rq={rq:02X} v={v:04X} i={i:04X} n={}", buf.len());
            if rt == 0x40 {
                for b in buf.iter() {
                    write!(s, " {b:02X}").unwrap();
                }
                s.push('\n');
                self.hp(&s);
                if buf.len() == 2 {
                    let w = u16::from_le_bytes([buf[0], buf[1]]);
                    if rq == 0x08 {
                        self.mii[usize::from(i & 31)] = w;
                    }
                    if rq == 0x02 && v == 3 {
                        self.gphy[usize::from(i & 31)] = w;
                    }
                }
                return Ok(());
            }
            if rt == 0xC0 {
                buf.fill(0);
                let reg = usize::from(i & 31);
                if self.chip < 2 {
                    match rq {
                        0x19 if buf.len() >= 2 => {
                            buf[0] = 0xE0;
                            buf[1] = if self.seed & 1 != 0 { 0x10 } else { 0x03 };
                        }
                        0x07 if buf.len() >= 2 => {
                            let mut w = self.mii[reg];
                            if reg == 0 {
                                w &= !0x8000;
                                self.mii[0] = w;
                            }
                            if reg == 1 {
                                w = if self.seed != 0 { 0x782D } else { 0x7809 };
                            }
                            buf[..2].copy_from_slice(&w.to_le_bytes());
                        }
                        0x13 => {
                            let m = [0x00, 0x0E, 0xC6, 0xA7, 0xB8, 0xC9];
                            let n = buf.len().min(6);
                            buf[..n].copy_from_slice(&m[..n]);
                        }
                        0x0B if buf.len() >= 2 => {
                            let w: [u8; 2] = match v {
                                4 => [0x00, 0x0E],
                                5 => [0xC6, 0x7B],
                                6 => [0x8C, 0x9D],
                                _ => [0xFF, 0xFF],
                            };
                            buf[..2].copy_from_slice(&w);
                        }
                        _ => {}
                    }
                } else {
                    match rq {
                        0x01 if v == 0x10 => {
                            let m = [0x00, 0x0E, 0xC6, 0x17, 0x90, 0xAB];
                            let n = buf.len().min(6);
                            buf[..n].copy_from_slice(&m[..n]);
                        }
                        0x01 if v == 0x02 && !buf.is_empty() => buf[0] = ((self.seed * 2) & 6) as u8,
                        0x02 if buf.len() >= 2 => {
                            let mut w = self.gphy[reg];
                            if reg == 0 {
                                w &= !0x8000;
                                self.gphy[0] = w;
                            }
                            if reg == 1 {
                                w = if self.seed != 0 { 0x796D } else { 0x7949 };
                            }
                            if reg == 0x11 {
                                w = [0x0000, 0xA000, 0x6000, 0x8000][self.seed as usize & 3];
                            }
                            buf[..2].copy_from_slice(&w.to_le_bytes());
                        }
                        _ => {}
                    }
                }
                s.push_str(" ->");
                for b in buf.iter().take(8) {
                    write!(s, " {b:02X}").unwrap();
                }
                s.push('\n');
                self.hp(&s);
                return Ok(());
            }
            s.push('\n');
            self.hp(&s);
            Ok(())
        }
    }

    impl r8152::Env for Fake {
        fn ctl(&mut self, _w: bool, _v: u16, _i: u16, _b: &mut [u8]) -> Result<(), u32> {
            unreachable!("ASIX 는 요청 0x05 를 쓰지 않음")
        }
        fn clear_halt(&mut self, ep: u8) -> u32 {
            let _ = self.ctl_common(0x02, 0x01, 0, u16::from(ep), &mut []);
            0
        }
        fn port_reset(&mut self) -> Option<u32> {
            self.hp("PORTRESET\n");
            Some(0)
        }
        fn bulk_out(&mut self, ep: u8, data: &[u8], _t: u32) -> Result<(), BulkErr> {
            self.nbulk += 1;
            let mut s = format!("BOUT ep={ep:02X} n={}:", data.len());
            for b in data {
                write!(s, " {b:02X}").unwrap();
            }
            s.push('\n');
            self.hp(&s);
            Ok(())
        }
        fn bulk_in(&mut self, ep: u8, buf: &mut [u8], t: u32) -> Result<usize, BulkErr> {
            self.nbulk += 1;
            self.nbin += 1;
            self.hp(&format!("BIN ep={ep:02X} to={t} max={}\n", buf.len()));
            if self.seed == 3 && self.nbin == 1 {
                return Err(BulkErr::Other(7, 0x20));
            }
            if self.nbin != if self.seed == 3 { 2 } else { 1 } {
                return Err(BulkErr::Timeout);
            }
            let n = fill_rx(self.chip >= 2, buf);
            Ok(n)
        }
        fn stall_us(&mut self, us: u32) {
            self.hp(&format!("STALL {us}\n"));
        }
        fn now_ms(&mut self) -> u32 {
            self.net_t = self.net_t.wrapping_add(3);
            self.net_t
        }
        fn log(&mut self, s: &str) {
            self.hp(&format!("LOG {s}\n"));
        }
        fn log_hex(&mut self, k: &str, v: u32) {
            self.hp(&format!("LOG {k}={v:X}\n"));
        }
    }

    impl Env for Fake {
        fn vreq(&mut self, write: bool, cmd: u8, value: u16, index: u16, buf: &mut [u8]) -> Result<(), u32> {
            self.ctl_common(if write { 0x40 } else { 0xC0 }, cmd, value, index, buf)
        }
    }

    /// 가짜 받기 묶음 (C `fill_rx` 와 같음)
    fn fill_rx(g179: bool, b: &mut [u8]) -> usize {
        if !g179 {
            let mut p = 0;
            for (k, len) in [60usize, 61].into_iter().enumerate() {
                let h = len as u32 | ((!(len as u32) & 0x7ff) << 16);
                b[p..p + 4].copy_from_slice(&h.to_le_bytes());
                for i in 0..len {
                    b[p + 4 + i] = (i * 7 + 1 + k) as u8;
                }
                p += 4 + ((len + 1) & !1);
            }
            b[p..p + 4].copy_from_slice(&0x1234_5678u32.to_le_bytes()); // 깨진 머리
            p += 4;
            b[p..p + 20].fill(0xEE);
            return p + 20;
        }
        b[..208].fill(0);
        for (pos, len, k) in [(0usize, 60usize, 0usize), (64, 70, 1), (136, 50, 2)] {
            for i in 0..len {
                b[pos + 2 + i] = (i * 5 + 3 + k) as u8;
            }
        }
        let hdr = 192;
        for (i, ph) in [60u32 << 16, 70 << 16, (50 << 16) | 0x2000_0000].into_iter().enumerate() {
            b[hdr + i * 4..hdr + i * 4 + 4].copy_from_slice(&ph.to_le_bytes());
        }
        b[204..208].copy_from_slice(&(3u32 | (hdr as u32) << 16).to_le_bytes());
        208
    }

    #[test]
    fn matches_the_9_0_23_transfer_hashes_for_all_24_cases() {
        let expected: Vec<&str> = include_str!("../testdata/asix_ref_expected.txt").lines().collect();
        assert_eq!(expected.len(), 24);
        let mut fake = Box::new(Fake { hh: 0, chip: 0, seed: 0, mii: [0; 32], gphy: [0; 32], nctl: 0, nbulk: 0, nbin: 0, net_t: 0 });
        let mut drv = Box::new(Asix::new()); // C 의 정적 변수처럼 24건에 걸쳐 상태가 이어진다
        let mut idx = 0;
        for (chip, &pid) in PIDS.iter().enumerate() {
            for sp in 0..2u32 {
                for seed in 0..4u32 {
                    fake.chip = chip;
                    fake.seed = seed;
                    fake.mii = [0; 32];
                    fake.gphy = [0; 32];
                    fake.nctl = 0;
                    fake.nbulk = 0;
                    fake.hh = 1469598103934665603;
                    let mps = if sp == 1 { 1024 } else { 512 };
                    for _round in 0..2 {
                        fake.nbin = 0;
                        let a = Attach { vid: 0x0B95, pid, bcd_usb: if sp == 1 { 0x0300 } else { 0x0200 }, ep_in: 0x82, ep_out: 0x03, mps_out: mps };
                        if !drv.probe(&mut *fake, a) {
                            fake.hp("probe fail");
                            break;
                        }
                        let mut guard = 0;
                        let r = loop {
                            let r = drv.step(&mut *fake);
                            guard += 1;
                            if r != 0 || guard >= 20 {
                                break r;
                            }
                        };
                        fake.hp(&format!("step={r}\n"));
                        let m = drv.mac();
                        fake.hp(&format!("MAC {:02X}{:02X}{:02X}{:02X}{:02X}{:02X}\n", m[0], m[1], m[2], m[3], m[4], m[5]));
                        for _ in 0..3 {
                            let l = drv.link(&mut *fake);
                            fake.hp(&format!("link={}\n", i32::from(l)));
                        }
                        let f: Vec<u8> = (0..1800).map(|i| i as u8).collect();
                        for n in [60usize, 504, 508, 1016, 1020, 1514, 0, 1701] {
                            let r = drv.tx(&mut *fake, &f[..n]);
                            fake.hp(&format!("tx={r}\n"));
                        }
                        let mut rb = [0u8; 1600];
                        for i in 0..40 {
                            let max = if i % 5 == 0 { 32 } else { 1600 };
                            let r = drv.rx(&mut *fake, &mut rb[..max]);
                            if r > 0 {
                                fake.hp(&format!("rx={r} {:02X} {:02X}\n", rb[0], rb[r - 1]));
                            } else {
                                fake.hp("rx=0\n");
                            }
                        }
                        drv.diag(&mut *fake);
                        drv.stop(&mut *fake);
                    }
                    let (c, b) = (fake.nctl, fake.nbulk);
                    fake.hp(&format!("ctl={c} bulk={b}\n"));
                    let got = format!("c{chip} sp{sp} seed{seed} {:016x}", fake.hh);
                    assert_eq!(got, expected[idx], "{chip}/{sp}/{seed}");
                    idx += 1;
                }
            }
        }
    }

    #[test]
    fn rx_parsers_never_panic_on_any_bytes() {
        struct Rnd {
            seed: u32,
            n: usize,
        }
        impl r8152::Env for Rnd {
            fn ctl(&mut self, _: bool, _: u16, _: u16, _: &mut [u8]) -> Result<(), u32> {
                Ok(())
            }
            fn clear_halt(&mut self, _: u8) -> u32 {
                0
            }
            fn port_reset(&mut self) -> Option<u32> {
                None
            }
            fn bulk_out(&mut self, _: u8, _: &[u8], _: u32) -> Result<(), BulkErr> {
                Ok(())
            }
            fn bulk_in(&mut self, _: u8, buf: &mut [u8], _: u32) -> Result<usize, BulkErr> {
                self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let n = (self.seed >> 8) as usize % (self.n + 1);
                for b in buf[..n].iter_mut() {
                    self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    *b = (self.seed >> 24) as u8;
                }
                Ok(n)
            }
            fn stall_us(&mut self, _: u32) {}
            fn now_ms(&mut self) -> u32 {
                self.seed = self.seed.wrapping_add(100);
                self.seed
            }
            fn log(&mut self, _: &str) {}
            fn log_hex(&mut self, _: &str, _: u32) {}
        }
        impl Env for Rnd {
            fn vreq(&mut self, _: bool, _: u8, _: u16, _: u16, _: &mut [u8]) -> Result<(), u32> {
                Ok(())
            }
        }
        for pid in [0x7720u16, 0x1790] {
            let mut d = Box::new(Asix::new());
            let mut e = Rnd { seed: 9, n: 600 };
            assert!(d.probe(&mut e, Attach { vid: 0x0B95, pid, bcd_usb: 0x200, ep_in: 0x82, ep_out: 3, mps_out: 512 }));
            let mut out = [0u8; 1600];
            for i in 0..20000 {
                e.n = if i % 3 == 0 { RX_BUF } else { 600 };
                let r = d.rx(&mut e, &mut out[..if i % 7 == 0 { 20 } else { 1600 }]);
                assert!(r <= 1600);
            }
        }
    }
}
