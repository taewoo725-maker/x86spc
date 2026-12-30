//! SD-725 디스크 확장 카드. C 판 `x86spc1000/src/spcfdd.c` 를 옮김 (정답지):
//! 카드의 서브 Z80 이 펌웨어 ROM(sd725a.bin)을 그대로 실행하고, uPD765A 와 디스크 이미지만 흉내 낸다.

use chips::z80::{Bus, Cycles, Z80};

pub const ROM_SIZE: usize = 4096;
const EOT_TC_WINDOW: u64 = 2000;
const D88_TRACKS: usize = 164;
const D88_PER_TRACK: usize = 32;
const D88_HDR: usize = 0x2B0;

#[derive(Default)]
pub struct Drive {
    pub data: Option<&'static mut [u8]>,
    /// D88 직접 모드 (읽기 전용: 섞인 섹터 크기·번호)
    d88: bool,
    pub wp: bool,
    tracks: usize,
    heads: usize,
    spt: usize,
    ssize: usize,
    pcn: usize,
    /// 쓰기가 있었음
    pub dirty: bool,
    idpos: usize,
}

struct Sector {
    off: usize,
    c: u8,
    h: u8,
    r: u8,
    n: u8,
}

fn le32(d: &[u8], p: usize) -> usize {
    u32::from_le_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]) as usize
}

/// D88 트랙 `t` 의 `k` 번째 섹터
fn d88_sector(d: &[u8], t: usize, k: usize) -> Option<Sector> {
    let mut p = le32(d, 0x20 + 4 * t);
    if p == 0 {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([d[p + 4], d[p + 5]]));
    if k >= count {
        return None;
    }
    for _ in 0..k {
        p += 16 + usize::from(u16::from_le_bytes([d[p + 14], d[p + 15]]));
    }
    Some(Sector { off: p + 16, c: d[p], h: d[p + 1], r: d[p + 2], n: d[p + 3] })
}

fn d88_count(d: &[u8], t: usize) -> usize {
    let p = le32(d, 0x20 + 4 * t);
    if p == 0 { 0 } else { usize::from(u16::from_le_bytes([d[p + 4], d[p + 5]])) }
}

/// D88 검사. 가장 높은 트랙 번호
fn d88_check(d: &[u8]) -> Option<usize> {
    if d.len() < D88_HDR {
        return None;
    }
    let (mut total, mut max) = (0, None);
    for t in 0..D88_TRACKS {
        let mut p = le32(d, 0x20 + 4 * t);
        if p == 0 {
            continue;
        }
        if p < D88_HDR || p > d.len() || d.len() - p < 16 {
            return None;
        }
        let ns = usize::from(u16::from_le_bytes([d[p + 4], d[p + 5]]));
        if ns > D88_PER_TRACK || total + ns > D88_TRACKS * D88_PER_TRACK {
            return None;
        }
        for _ in 0..ns {
            if p > d.len() || d.len() - p < 16 {
                return None;
            }
            let len = usize::from(u16::from_le_bytes([d[p + 14], d[p + 15]]));
            let n = d[p + 3];
            if n > 3 || len != 128 << n || d.len() - p - 16 < len {
                return None;
            }
            p += 16 + len;
        }
        total += ns;
        if ns > 0 {
            max = Some(t);
        }
    }
    max
}

impl Drive {
    /// 섹터 위치와 길이
    fn locate(&self, c: usize, h: usize, r: usize, n: usize) -> Option<(usize, usize)> {
        let d = self.data.as_deref()?;
        if self.d88 {
            if h > 1 || n > 3 || c * 2 + h >= D88_TRACKS {
                return None;
            }
            let t = c * 2 + h;
            for k in 0..d88_count(d, t) {
                let s = d88_sector(d, t, k)?;
                if usize::from(s.r) == r && usize::from(s.n) == n {
                    return Some((s.off, 128 << n));
                }
            }
            return None;
        }
        if n != 1 || c >= self.tracks || h >= self.heads || r < 1 || r > self.spt {
            return None;
        }
        Some((((c * self.heads + h) * self.spt + (r - 1)) * self.ssize, self.ssize))
    }
}

/// 카드의 CPU 밖 (ROM·RAM·8255·uPD765A·드라이브)
pub struct Card {
    pub rom: [u8; ROM_SIZE],
    ram: [u8; 16384],
    host_data: u8,
    host_ctl: u8,
    portb: u8,
    portc: u8,
    phase: u8,
    cmd: [u8; 10],
    cmd_n: usize,
    cmd_len: usize,
    res: [u8; 8],
    res_n: usize,
    res_i: usize,
    buf: [u8; 1024],
    buf_n: usize,
    buf_i: usize,
    buf_write: bool,
    ex_c: usize,
    ex_h: usize,
    ex_r: usize,
    ex_n: usize,
    ex_eot: usize,
    ex_us: usize,
    ex_op: u8,
    fmt_left: i32,
    irq: bool,
    eot_wait: bool,
    eot_deadline: u64,
    sis_st0: [u8; 4],
    sis_pcn: [u8; 4],
    sis_pending: u8,
    pub drive: [Drive; 2],
    pub motor: bool,
    now: u64,
}

impl Bus for Card {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0..=0x0FFF => self.rom[usize::from(a)],
            0x4000..=0x7FFF => self.ram[usize::from(a - 0x4000)],
            _ => 0xFF,
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        if (0x4000..0x8000).contains(&a) {
            self.ram[usize::from(a - 0x4000)] = v;
        }
    }
    fn input(&mut self, port: u16) -> u8 {
        match port & 0xFF {
            0xF8 => {
                self.tc();
                0xFF
            }
            0xFA => self.msr(),
            0xFB => self.read_data(),
            0xFC => self.host_data,
            0xFD => self.portb,
            0xFE => (self.host_ctl >> 4) | (self.portc & 0xF0),
            _ => 0xFF,
        }
    }
    fn output(&mut self, port: u16, v: u8) {
        match port & 0xFF {
            0xF8 => self.motor = v & 1 != 0,
            0xFB => self.write_data(v),
            0xFD => self.portb = v,
            0xFE => self.portc = (self.portc & 0x0F) | (v & 0xF0),
            0xFF => {
                if v & 0x80 != 0 {
                    self.portc = 0;
                    self.portb = 0;
                } else {
                    let bit = (v >> 1) & 7;
                    if v & 1 != 0 {
                        self.portc |= 1 << bit;
                    } else {
                        self.portc &= !(1 << bit);
                    }
                }
            }
            _ => {}
        }
    }
    fn begin(&mut self, cycles: Cycles, _sp: u16) -> Option<(bool, u8)> {
        self.now = cycles;
        Some((self.irq, 0xFF))
    }
}

impl Card {
    fn msr(&self) -> u8 {
        match self.phase {
            0 => if self.cmd_n != 0 { 0x90 } else { 0x80 },
            1 => if self.buf_write { 0xB0 } else { 0xF0 },
            _ => if self.res_i < self.res_n { 0xD0 } else { 0x80 },
        }
    }

    fn drv(&mut self, us: usize) -> &mut Drive {
        &mut self.drive[us & 1]
    }

    fn ready(&self, us: usize) -> bool {
        us < 2 && self.drive[us].data.is_some()
    }

    fn result7(&mut self, st0: usize, st1: u8, st2: u8) {
        self.res = [st0 as u8, st1, st2, self.ex_c as u8, self.ex_h as u8, self.ex_r as u8, self.ex_n as u8, 0];
        self.res_n = 7;
        self.res_i = 0;
        self.phase = 2;
        self.irq = true;
    }

    fn idle(&mut self) {
        self.phase = 0;
        self.cmd_n = 0;
        self.res_n = 0;
        self.res_i = 0;
    }

    fn start_sector(&mut self) {
        let (us, hd) = (self.ex_us, self.ex_h & 1);
        if !self.ready(us) {
            self.result7(0x40 | (hd << 2) | us | 0x08, 0, 0);
            return;
        }
        let (c, h, r, n) = (self.ex_c, self.ex_h, self.ex_r, self.ex_n);
        let Some((off, len)) = self.drive[us & 1].locate(c, h, r, n) else {
            self.result7(0x40 | (hd << 2) | us, 0x04, 0);
            return;
        };
        if self.buf_write && self.drive[us & 1].wp {
            self.result7(0x40 | (hd << 2) | us, 0x02, 0);
            return;
        }
        self.buf_n = len;
        self.buf_i = 0;
        if !self.buf_write
            && let Some(d) = self.drive[us & 1].data.as_deref()
        {
            self.buf[..len].copy_from_slice(&d[off..off + len]);
        }
        self.phase = 1;
        self.irq = true;
    }

    fn store(&mut self) {
        let (c, h, r, n) = (self.ex_c, self.ex_h, self.ex_r, self.ex_n);
        let drive = &mut self.drive[self.ex_us & 1];
        if let Some((off, len)) = drive.locate(c, h, r, n)
            && let Some(d) = drive.data.as_deref_mut()
        {
            d[off..off + len].copy_from_slice(&self.buf[..len]);
            drive.dirty = true;
        }
    }

    fn finish_sector(&mut self) {
        let hd = self.ex_h & 1;
        if self.buf_write {
            self.store();
        }
        self.ex_r += 1;
        if self.ex_r > self.ex_eot {
            // 트랙 끝: 펌웨어가 마지막 바이트 뒤에 TC 를 거는지 잠깐 기다림
            self.eot_wait = true;
            self.eot_deadline = self.now + EOT_TC_WINDOW;
            let _ = hd;
            return;
        }
        self.start_sector();
    }

    fn eot_timeout(&mut self) {
        self.eot_wait = false;
        self.result7(0x40 | ((self.ex_h & 1) << 2) | self.ex_us, 0x80, 0);
    }

    fn command(&mut self) {
        let op = self.cmd[0] & 0x1F;
        let us = if self.cmd_len > 1 { usize::from(self.cmd[1] & 3) } else { 0 };
        let hd = if self.cmd_len > 1 { usize::from((self.cmd[1] >> 2) & 1) } else { 0 };
        match op {
            0x03 => self.idle(),
            0x04 => {
                let ready = self.ready(us);
                let d = self.drv(us);
                let st = us as u8 | ((hd as u8) << 2) | if d.heads == 2 { 0x08 } else { 0 } | if d.pcn == 0 { 0x10 } else { 0 } | if ready { 0x20 } else { 0 } | if d.wp { 0x40 } else { 0 };
                self.res[0] = st;
                self.res_n = 1;
                self.res_i = 0;
                self.phase = 2;
            }
            0x07 | 0x0F => {
                let pcn = if op == 0x07 { 0 } else { self.cmd[2] };
                self.drv(us).pcn = usize::from(pcn);
                self.sis_st0[us] = (0x20 | if op == 0x07 { 0 } else { hd << 2 } | us) as u8;
                self.sis_pcn[us] = pcn;
                self.sis_pending |= 1 << us;
                self.idle();
                self.irq = true;
            }
            0x08 => {
                if let Some(u) = (0..4).find(|u| self.sis_pending & (1 << u) != 0) {
                    self.sis_pending &= !(1 << u);
                    self.res[0] = self.sis_st0[u];
                    self.res[1] = self.sis_pcn[u];
                    self.res_n = 2;
                } else {
                    self.res[0] = 0x80;
                    self.res_n = 1;
                }
                self.res_i = 0;
                self.phase = 2;
                if self.sis_pending == 0 {
                    self.irq = false;
                }
            }
            0x0A => {
                self.ex_us = us;
                self.ex_h = hd;
                self.ex_c = self.drive[us & 1].pcn;
                self.ex_r = 1;
                self.ex_n = 1;
                if !self.ready(us) {
                    self.result7(0x40 | (hd << 2) | us | 0x08, 1, 0);
                    return;
                }
                let d = &mut self.drive[us & 1];
                if d.d88 {
                    let t = d.pcn * 2 + hd;
                    let count = if t < D88_TRACKS { d.data.as_deref().map_or(0, |x| d88_count(x, t)) } else { 0 };
                    if count == 0 {
                        self.result7(0x40 | (hd << 2) | us, 0x01, 0);
                        return;
                    }
                    let k = d.idpos % count;
                    d.idpos += 1;
                    if let Some(s) = d.data.as_deref().and_then(|x| d88_sector(x, t, k)) {
                        self.ex_c = usize::from(s.c);
                        self.ex_h = usize::from(s.h);
                        self.ex_r = usize::from(s.r);
                        self.ex_n = usize::from(s.n);
                    }
                }
                self.result7((hd << 2) | us, 0, 0);
            }
            0x05 | 0x09 | 0x06 | 0x0C => {
                self.ex_us = us;
                self.ex_op = op;
                self.ex_c = usize::from(self.cmd[2]);
                self.ex_h = hd;
                self.ex_r = usize::from(self.cmd[4]);
                self.ex_n = usize::from(self.cmd[5]);
                self.ex_eot = usize::from(self.cmd[6]);
                self.buf_write = op == 0x05 || op == 0x09;
                self.start_sector();
            }
            0x0D => {
                self.ex_us = us;
                self.ex_h = hd;
                self.ex_n = usize::from(self.cmd[2]);
                self.ex_eot = usize::from(self.cmd[3]);
                self.ex_op = op;
                self.fmt_left = self.ex_eot as i32;
                self.ex_c = self.drive[us & 1].pcn;
                self.ex_r = 1;
                if !self.ready(us) {
                    self.result7(0x40 | (hd << 2) | us | 0x08, 0, 0);
                    return;
                }
                // 보호된 디스크(D88 포함)는 쓰기처럼 NW
                if self.drive[us & 1].wp {
                    self.result7(0x40 | (hd << 2) | us, 0x02, 0);
                    return;
                }
                self.buf_write = true;
                self.buf_n = 4;
                self.buf_i = 0;
                self.phase = 1;
                self.irq = true;
            }
            _ => {
                self.res[0] = 0x80;
                self.res_n = 1;
                self.res_i = 0;
                self.phase = 2;
            }
        }
    }

    fn tc(&mut self) {
        if self.phase != 1 {
            return;
        }
        let (us, hd) = (self.ex_us, self.ex_h & 1);
        if self.eot_wait {
            self.eot_wait = false;
            self.ex_c += 1;
            self.ex_r = 1;
            self.result7((hd << 2) | us, 0, 0);
            return;
        }
        if self.ex_op == 0x0D {
            self.result7((self.ex_h << 2) | us, 0, 0);
            return;
        }
        if self.buf_write && self.buf_i > 0 {
            let (i, n) = (self.buf_i, self.buf_n);
            self.buf[i..n].fill(0);
            self.store();
            self.ex_r += 1;
        } else if !self.buf_write && self.buf_i >= self.buf_n {
            self.ex_r += 1;
        }
        self.result7((hd << 2) | us, 0, 0);
    }

    fn read_data(&mut self) -> u8 {
        if self.eot_wait {
            return 0xFF;
        }
        if self.phase == 1 && !self.buf_write {
            let v = self.buf[self.buf_i];
            self.buf_i += 1;
            self.irq = false;
            if self.buf_i >= self.buf_n {
                self.finish_sector();
            } else {
                self.irq = true;
            }
            return v;
        }
        if self.phase == 2 && self.res_i < self.res_n {
            let v = self.res[self.res_i];
            self.res_i += 1;
            if self.res_i == 1 {
                self.irq = self.sis_pending != 0;
            }
            if self.res_i >= self.res_n {
                self.idle();
            }
            return v;
        }
        0xFF
    }

    fn write_data(&mut self, v: u8) {
        if self.eot_wait {
            return;
        }
        if self.phase == 1 && self.buf_write {
            self.irq = false;
            self.buf[self.buf_i] = v;
            self.buf_i += 1;
            if self.buf_i < self.buf_n {
                self.irq = true;
            } else if self.ex_op == 0x0D {
                let (c, h, r, n) = (usize::from(self.buf[0]), usize::from(self.buf[1]), usize::from(self.buf[2]), usize::from(self.buf[3]));
                let fill = self.cmd[5];
                let drive = &mut self.drive[self.ex_us & 1];
                if let Some((off, len)) = drive.locate(c, h, r, n)
                    && !drive.wp
                    && let Some(d) = drive.data.as_deref_mut()
                {
                    d[off..off + len].fill(fill);
                    drive.dirty = true;
                }
                (self.ex_c, self.ex_h, self.ex_r, self.ex_n) = (c, h, r, n);
                self.buf_i = 0;
                self.fmt_left -= 1;
                if self.fmt_left <= 0 {
                    self.result7((self.ex_h << 2) | self.ex_us, 0, 0);
                    return;
                }
                self.irq = true;
            } else {
                self.finish_sector();
            }
            return;
        }
        if self.phase == 0 {
            if self.cmd_n == 0 {
                self.cmd_len = match v & 0x1F {
                    0x03 | 0x0F => 3,
                    0x04 | 0x07 | 0x0A => 2,
                    0x05 | 0x06 | 0x09 | 0x0C => 9,
                    0x0D => 6,
                    _ => 1,
                };
            }
            self.cmd[self.cmd_n] = v;
            self.cmd_n += 1;
            if self.cmd_n >= self.cmd_len {
                self.command();
            }
        }
    }
}

pub struct Fdd {
    cpu: Z80,
    pub card: Card,
}

impl Fdd {
    /// 펌웨어 ROM 과 디스크 내용은 담지 않는다 (파일이 따로 있음)
    pub(crate) fn state(&mut self, v: &mut dyn chips::state::Visit) {
        self.cpu.state(v);
        let c = &mut self.card;
        chips::items!(v; c.ram, c.host_data, c.host_ctl, c.portb, c.portc, c.phase, c.cmd, c.cmd_n, c.cmd_len, c.res, c.res_n, c.res_i,
            c.buf, c.buf_n, c.buf_i, c.buf_write, c.ex_c, c.ex_h, c.ex_r, c.ex_n, c.ex_eot, c.ex_us, c.ex_op, c.fmt_left, c.irq,
            c.eot_wait, c.eot_deadline, c.sis_st0, c.sis_pcn, c.sis_pending, c.motor, c.now);
        for d in &mut c.drive {
            chips::items!(v; d.pcn, d.idpos);
        }
        // 망가진 파일이 와도 배열 밖을 건드리지 않게
        c.cmd_n = c.cmd_n.min(9);
        c.res_n = c.res_n.min(8);
        c.res_i = c.res_i.min(c.res_n);
        c.buf_n = c.buf_n.min(1024);
        c.buf_i = c.buf_i.min(c.buf_n.saturating_sub(1));
        c.ex_us &= 3;
    }
}

impl Fdd {
    /// 0 으로 채운 새 메모리에 만든다
    pub fn init_in(slot: &mut core::mem::MaybeUninit<Self>) -> &mut Self {
        let p = slot.as_mut_ptr();
        // SAFETY: 0 이 올바른 값(배열·정수·bool)이고, CPU 와 드라이브(Option)는 바로 아래에서 다시 쓴다
        unsafe {
            core::ptr::write_bytes(p.cast::<u8>(), 0, core::mem::size_of::<Self>());
            core::ptr::addr_of_mut!((*p).cpu).write(Z80::new());
            core::ptr::addr_of_mut!((*p).card.drive).write([Drive::default(), Drive::default()]);
            &mut *p
        }
    }

    pub fn load_rom(&mut self, d: &[u8]) -> bool {
        if d.len() != ROM_SIZE {
            return false;
        }
        self.card.rom.copy_from_slice(d);
        true
    }

    /// `now` = 본체의 지금 T-state
    pub fn reset(&mut self, now: u64) {
        let c = &mut self.card;
        c.ram.fill(0);
        (c.host_data, c.host_ctl, c.portb, c.portc) = (0, 0, 0, 0);
        c.phase = 0;
        c.cmd_n = 0;
        (c.res_n, c.res_i, c.buf_n, c.buf_i) = (0, 0, 0, 0);
        (c.irq, c.eot_wait, c.motor) = (false, false, false);
        c.eot_deadline = 0;
        c.sis_pending = 0;
        c.drive[0].pcn = 0;
        c.drive[1].pcn = 0;
        self.cpu.reset();
        self.cpu.cycles = now;
    }

    /// 원시 이미지(크기로 모양을 정함). `None` = 뺌
    pub fn insert(&mut self, d: usize, data: Option<&'static mut [u8]>, wp: bool) -> bool {
        let Some(drive) = self.card.drive.get_mut(d) else { return false };
        *drive = Drive { pcn: drive.pcn, ..Drive::default() };
        let Some(data) = data else { return true };
        let size = data.len();
        drive.heads = if size <= 163_840 { 1 } else { 2 };
        drive.spt = 16;
        drive.ssize = 256;
        drive.tracks = size / (drive.heads * 16 * 256);
        drive.wp = wp;
        drive.data = Some(data);
        drive.tracks > 0
    }

    /// D88 파일 그대로. 쓰면 그 버퍼가 바뀐다. 머리의 보호 표시(0x1A)가 있으면 쓰기 보호
    pub fn insert_d88(&mut self, d: usize, data: &'static mut [u8]) -> bool {
        let Some(max) = d88_check(data) else { return false };
        let wp = data[0x1A] != 0;
        let Some(drive) = self.card.drive.get_mut(d) else { return false };
        *drive = Drive { pcn: drive.pcn, d88: true, wp, heads: 2, tracks: max / 2 + 1, data: Some(data), ..Drive::default() };
        true
    }

    pub(crate) fn host_read(&self, offset: u16) -> u8 {
        match offset & 3 {
            0 => 0,
            1 => self.card.portb,
            2 => (self.card.portc >> 4) & 0x0F,
            _ => 0xFF,
        }
    }

    pub(crate) fn host_write(&mut self, offset: u16, v: u8) {
        match offset & 3 {
            0 => self.card.host_data = v,
            2 => self.card.host_ctl = v,
            _ => {}
        }
    }

    /// 카드 Z80 이 본체 시계를 따라잡을 때까지
    #[inline]
    pub(crate) fn run(&mut self, host: u64) {
        while self.cpu.cycles < host {
            self.cpu.step(&mut self.card);
            if self.card.eot_wait && self.cpu.cycles >= self.card.eot_deadline {
                self.card.eot_timeout();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 트랙 0 에 256B 섹터 하나(R=1)뿐인 D88
    fn tiny_d88(protect: u8) -> Vec<u8> {
        let mut d = vec![0u8; 0x2B0 + 16 + 256];
        d[0x1A] = protect;
        d[0x20..0x24].copy_from_slice(&0x2B0u32.to_le_bytes());
        d[0x2B0 + 2] = 1; // R
        d[0x2B0 + 3] = 1; // N
        d[0x2B0 + 4] = 1; // 섹터 수
        d[0x2B0 + 14..0x2B0 + 16].copy_from_slice(&256u16.to_le_bytes());
        d
    }

    #[test]
    fn d88_is_writable_unless_its_header_protects_it() {
        let f = Fdd::init_in(Box::leak(Box::new_uninit()));
        assert!(f.insert_d88(0, tiny_d88(0).leak()));
        assert!(!f.card.drive[0].wp);
        assert!(f.insert_d88(0, tiny_d88(0x10).leak()));
        assert!(f.card.drive[0].wp);
    }

    #[test]
    fn format_on_a_protected_disk_is_not_writable() {
        let f = Fdd::init_in(Box::leak(Box::new_uninit()));
        assert!(f.insert(0, Some(vec![0x5A; 327_680].leak()), true));
        for b in [0x0D, 0x00, 1, 16, 0x1B, 0xE5] {
            f.card.write_data(b);
        }
        assert_eq!(f.card.msr(), 0xD0);
        assert_eq!((f.card.read_data(), f.card.read_data()), (0x40, 0x02));
        assert!(!f.card.drive[0].dirty);
    }
}
