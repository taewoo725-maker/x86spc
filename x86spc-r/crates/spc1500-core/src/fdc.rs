//! SD-1500A 디스크 카드: 본체 Z80 이 uPD765A 를 직접 구동한다 (펌웨어 ROM·서브 CPU 없음). C 판 `spcfdd.c` 의 FDC 부분.
//! uPD765A·D88 코드는 `spc-core/src/fdd.rs` 를 복사 — 다른 점: 유닛 1·2 = 드라이브 A·B (IPL 이 US=1 을 씀),
//! 데이터 포트를 쉴 때 읽으면 0x80, 본체가 [`Fdd::run`] 으로 시각을 알려 줌.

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

/// uPD765A 와 드라이브 두 개
pub struct Fdd {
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
    /// 0 = A, 1 = B. 쓰기가 있었는지는 `drive[d].dirty`
    pub drive: [Drive; 2],
    now: u64,
}

/// 유닛 번호 → 드라이브
fn unit(us: usize) -> usize {
    us.wrapping_sub(1) & 1
}

impl Fdd {
    fn msr(&self) -> u8 {
        match self.phase {
            0 => if self.cmd_n != 0 { 0x90 } else { 0x80 },
            1 => if self.buf_write { 0xB0 } else { 0xF0 },
            _ => if self.res_i < self.res_n { 0xD0 } else { 0x80 },
        }
    }

    fn drv(&mut self, us: usize) -> &mut Drive {
        &mut self.drive[unit(us)]
    }

    fn ready(&self, us: usize) -> bool {
        (1..=2).contains(&us) && self.drive[unit(us)].data.is_some()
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
        let Some((off, len)) = self.drive[unit(us)].locate(c, h, r, n) else {
            self.result7(0x40 | (hd << 2) | us, 0x04, 0);
            return;
        };
        if self.buf_write && self.drive[unit(us)].wp {
            self.result7(0x40 | (hd << 2) | us, 0x02, 0);
            return;
        }
        self.buf_n = len;
        self.buf_i = 0;
        if !self.buf_write
            && let Some(d) = self.drive[unit(us)].data.as_deref()
        {
            self.buf[..len].copy_from_slice(&d[off..off + len]);
        }
        self.phase = 1;
        self.irq = true;
    }

    fn store(&mut self) {
        let (c, h, r, n) = (self.ex_c, self.ex_h, self.ex_r, self.ex_n);
        let drive = &mut self.drive[unit(self.ex_us)];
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
                self.ex_c = self.drive[unit(us)].pcn;
                self.ex_r = 1;
                self.ex_n = 1;
                if !self.ready(us) {
                    self.result7(0x40 | (hd << 2) | us | 0x08, 1, 0);
                    return;
                }
                let d = &mut self.drive[unit(us)];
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
                self.ex_c = self.drive[unit(us)].pcn;
                self.ex_r = 1;
                if !self.ready(us) {
                    self.result7(0x40 | (hd << 2) | us | 0x08, 0, 0);
                    return;
                }
                // 보호된 디스크(D88 포함)는 쓰기처럼 NW
                if self.drive[unit(us)].wp {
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

    /// 터미널 카운트: 실행 중인 전송을 끝냄 (제어 레지스터 bit3 상승)
    pub(crate) fn tc(&mut self) {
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
                let drive = &mut self.drive[unit(self.ex_us)];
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

impl Fdd {
    /// 0 으로 채운 새 메모리에 만든다
    pub fn init_in(slot: &mut core::mem::MaybeUninit<Self>) -> &mut Self {
        let p = slot.as_mut_ptr();
        // SAFETY: 0 이 올바른 값(배열·정수·bool)이고, 드라이브(Option)는 바로 아래에서 다시 쓴다
        unsafe {
            core::ptr::write_bytes(p.cast::<u8>(), 0, core::mem::size_of::<Self>());
            core::ptr::addr_of_mut!((*p).drive).write([Drive::default(), Drive::default()]);
            &mut *p
        }
    }

    /// 컨트롤러만 리셋 (디스크는 그대로)
    pub fn reset(&mut self) {
        self.phase = 0;
        self.cmd_n = 0;
        (self.res_n, self.res_i, self.buf_n, self.buf_i) = (0, 0, 0, 0);
        (self.irq, self.eot_wait) = (false, false);
        self.eot_deadline = 0;
        self.sis_pending = 0;
        self.drive[0].pcn = 0;
        self.drive[1].pcn = 0;
    }

    /// 원시 이미지(크기로 모양을 정함). `None` = 뺌
    pub fn insert(&mut self, d: usize, data: Option<&'static mut [u8]>, wp: bool) -> bool {
        let Some(drive) = self.drive.get_mut(d) else { return false };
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
        let Some(drive) = self.drive.get_mut(d) else { return false };
        *drive = Drive { pcn: drive.pcn, d88: true, wp, heads: 2, tracks: max / 2 + 1, data: Some(data), ..Drive::default() };
        true
    }

    pub fn has_disk(&self, d: usize) -> bool {
        self.drive.get(d).is_some_and(|x| x.data.is_some())
    }

    pub(crate) fn irq(&self) -> bool {
        self.irq
    }

    /// reg 0 = 주 상태, 1 = 데이터
    pub(crate) fn read(&mut self, reg: u8) -> u8 {
        if reg & 1 == 0 {
            self.msr()
        } else if self.phase == 0 && self.cmd_n == 0 && !self.eot_wait {
            0x80
        } else {
            self.read_data()
        }
    }

    pub(crate) fn write(&mut self, reg: u8, v: u8) {
        if reg & 1 != 0 {
            self.write_data(v);
        }
    }

    /// 본체 시각을 알림 (트랙 끝 뒤 TC 기다림의 시간 제한)
    #[inline]
    pub(crate) fn run(&mut self, now: u64) {
        self.now = now;
        if self.eot_wait && now >= self.eot_deadline {
            self.eot_timeout();
        }
    }

    /// 디스크 내용은 담지 않는다 (파일이 따로 있음)
    pub(crate) fn state(&mut self, v: &mut dyn chips::state::Visit) {
        chips::items!(v; self.phase, self.cmd, self.cmd_n, self.cmd_len, self.res, self.res_n, self.res_i, self.buf, self.buf_n,
            self.buf_i, self.buf_write, self.ex_c, self.ex_h, self.ex_r, self.ex_n, self.ex_eot, self.ex_us, self.ex_op,
            self.fmt_left, self.irq, self.eot_wait, self.eot_deadline, self.sis_st0, self.sis_pcn, self.sis_pending, self.now);
        for d in &mut self.drive {
            chips::items!(v; d.pcn, d.idpos);
        }
        // 망가진 값이 와도 배열 밖을 건드리지 않게
        self.cmd_n = self.cmd_n.min(9);
        self.res_n = self.res_n.min(8);
        self.res_i = self.res_i.min(self.res_n);
        self.buf_n = self.buf_n.min(1024);
        self.buf_i = self.buf_i.min(self.buf_n.saturating_sub(1));
        self.ex_us &= 3;
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn fdd() -> &'static mut Fdd {
        Fdd::init_in(Box::leak(Box::new_uninit()))
    }

    fn command(f: &mut Fdd, c: &[u8]) {
        for &b in c {
            f.write(1, b);
        }
    }

    #[test]
    fn 유닛_1_2_가_드라이브_A_B() {
        let f = fdd();
        assert!(f.insert(1, Some(vec![0x5A; 327_680].leak()), false));
        command(f, &[0x04, 0x01]); // 드라이브 A: 비어 있음
        assert_eq!(f.read(1) & 0x20, 0);
        command(f, &[0x04, 0x02]); // 드라이브 B: 준비됨
        assert_eq!(f.read(1) & 0x23, 0x22);
    }

    #[test]
    fn 트랙_끝에_TC_가_없으면_EN() {
        let f = fdd();
        assert!(f.insert(0, Some(vec![0x5A; 327_680].leak()), false));
        command(f, &[0x06, 0x01, 0, 0, 16, 1, 16, 0x1B, 0xFF]); // 마지막 섹터 하나 읽기
        for _ in 0..256 {
            assert_eq!(f.read(1), 0x5A);
        }
        f.run(1999);
        assert_eq!(f.read(0), 0xF0);
        f.run(2000);
        assert_eq!(f.read(0), 0xD0);
        assert_eq!((f.read(1), f.read(1)), (0x41, 0x80));
    }

    #[test]
    fn 보호된_디스크의_포맷은_NW() {
        let f = fdd();
        assert!(f.insert(0, Some(vec![0x5A; 327_680].leak()), true));
        command(f, &[0x0D, 0x01, 1, 16, 0x1B, 0xE5]);
        assert_eq!(f.read(0), 0xD0);
        assert_eq!((f.read(1), f.read(1)), (0x41, 0x02));
        assert!(!f.drive[0].dirty);
    }

    #[test]
    fn 쓰고_TC_로_끝냄() {
        let f = fdd();
        assert!(f.insert(0, Some(vec![0; 327_680].leak()), false));
        command(f, &[0x05, 0x01, 0, 0, 1, 1, 16, 0x1B, 0xFF]);
        command(f, &[1, 2, 3]);
        f.tc();
        assert_eq!(f.read(1) & 0xC0, 0);
        assert!(f.drive[0].dirty);
        assert_eq!(f.drive[0].data.as_deref().map(|d| d[..4].to_vec()), Some(vec![1, 2, 3, 0]));
    }
}
