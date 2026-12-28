//! MB8877 FDC 와 D88 이미지 (C 판 `x1.c` 의 FDC, `x1bridge.c` 의 디스크 변환). 명령은 즉시 끝나고 DRQ·BUSY 만 시간을 흉내 낸다.

use crate::tape::le32;

const DELAY: u64 = 2000;
/// 못 찾을 때 BUSY 인 시간
const RNF_TIME: u64 = 200_000;
/// 한 바이트 시간 (MFM 250 kbps)
const BYTE: u64 = 128;
/// DRQ 가 선 지 이만큼 지나도 안 읽으면 놓침
const LOST: u64 = 6000;
pub(crate) const BUF: usize = 8192;

/// 드라이브 한 대
#[derive(Default)]
pub struct Drive {
    /// D88 이미지. 쓰면 이 버퍼가 바뀐다
    pub(crate) data: Option<&'static mut [u8]>,
    pub(crate) len: usize,
    pub wp: bool,
    pub dirty: bool,
}

impl Drive {
    pub fn inserted(&self) -> bool {
        self.data.is_some()
    }

    pub fn image(&self) -> Option<&[u8]> {
        self.data.as_deref().map(|d| &d[..self.len])
    }

    /// 트랙 머리의 위치
    fn track(&self, cyl: u8, side: u8) -> Option<usize> {
        let d = self.image()?;
        let t = usize::from(cyl) * 2 + usize::from(side);
        if t >= 164 || d.len() < 0x2B0 {
            return None;
        }
        let o = le32(d, 0x20 + 4 * t) as usize;
        if o == 0 || o.checked_add(16)? > d.len() { None } else { Some(o) }
    }

    /// 섹터 찾기: `idx` 가 있으면 그 번째, 아니면 R == `sec` 이고 C == `cc`. (데이터 위치, 길이, ID, deleted)
    fn find(&self, cyl: u8, side: u8, sec: u8, cc: u8, idx: Option<usize>) -> Option<(usize, usize, [u8; 4], bool)> {
        let mut p = self.track(cyl, side)?;
        let d = self.image()?;
        let ns = usize::from(u16::from_le_bytes([d[p + 4], d[p + 5]]));
        for k in 0..ns {
            if p + 16 > d.len() {
                return None;
            }
            let sz = usize::from(u16::from_le_bytes([d[p + 14], d[p + 15]]));
            if p + 16 + sz > d.len() {
                return None;
            }
            let hit = match idx {
                Some(i) => k == i,
                None => d[p + 2] == sec && d[p] == cc,
            };
            if hit {
                return Some((p + 16, sz, [d[p], d[p + 1], d[p + 2], d[p + 3]], d[p + 7] != 0));
            }
            p += 16 + sz;
        }
        None
    }
}

pub struct Fdc {
    pub(crate) trk: u8,
    pub(crate) sec: u8,
    pub(crate) cmd: u8,
    pub(crate) data: u8,
    pub(crate) stat: u8,
    pub(crate) drv: u8,
    pub(crate) side: u8,
    pub(crate) motor: bool,
    pub(crate) cyl: [u8; 4],
    pub(crate) buf: [u8; BUF],
    pub(crate) n: usize,
    pub(crate) i: usize,
    /// 0 없음 1 섹터 읽기 2 섹터 쓰기 3 주소 읽기 5 레코드 못 찾는 중
    pub(crate) mode: u8,
    pub(crate) multi: bool,
    pub(crate) wr_off: usize,
    pub(crate) t1: bool,
    pub(crate) idx: u8,
    /// 마지막 스텝 방향 (+1 안쪽 = true)
    pub(crate) dir_in: bool,
    pub(crate) ready: u64,
    pub(crate) busy_until: u64,
    pub(crate) slot: u64,
    pub(crate) last: u64,
    pub drive: [Drive; 4],
}

impl Fdc {
    pub(crate) fn reset(&mut self) {
        self.trk = 0;
        self.sec = 0;
        self.cmd = 0;
        self.data = 0;
        self.stat = 0;
        self.drv = 0;
        self.side = 0;
        self.motor = false;
        self.cyl = [0; 4];
        self.n = 0;
        self.i = 0;
        self.mode = 0;
        self.multi = false;
        self.idx = 0;
        self.dir_in = true;
        self.last = 0;
        self.busy_until = 0;
    }

    pub(crate) fn state(&mut self, v: &mut dyn chips::state::Visit) {
        chips::items!(v; self.trk, self.sec, self.cmd, self.data, self.stat, self.drv, self.side, self.motor, self.cyl, self.buf, self.n, self.i,
            self.mode, self.multi, self.wr_off, self.t1, self.idx, self.dir_in, self.ready, self.busy_until, self.slot, self.last);
        self.drv &= 3;
        self.n = self.n.min(BUF);
        self.i = self.i.min(self.n.saturating_sub(1));
    }

    /// 지금 DMA 가 옮겨도 되는가 (RDY = DRQ). `reading` = FDC 데이터를 읽는 방향
    pub(crate) fn drq(&self, now: u64, reading: bool) -> bool {
        if now < self.ready {
            return false;
        }
        if reading { self.mode == 1 || self.mode == 3 } else { self.mode == 2 }
    }

    /// 모터가 돌고 방금(0.25초 안) 만졌음
    pub(crate) fn busy(&self, now: u64) -> bool {
        self.motor && self.last != 0 && now >= self.last - 1 && now - (self.last - 1) < 1_000_000
    }

    /// 드라이브 `d` 의 디스크가 바뀜: 하던 전송을 버림 (새 디스크에 쓰지 않게)
    pub(crate) fn disk_changed(&mut self, d: usize) {
        if self.mode != 0 && d == usize::from(self.drv & 3) {
            self.mode = 0;
            self.multi = false;
            self.stat = 0x10;
        }
    }

    fn cur(&mut self) -> &mut Drive {
        &mut self.drive[usize::from(self.drv & 3)]
    }

    fn type1_status(&mut self) {
        let d = usize::from(self.drv & 3);
        self.stat = if self.drive[d].inserted() { 0 } else { 0x80 } | if self.cyl[d] == 0 { 0x04 } else { 0 } | if self.cmd & 0x08 != 0 { 0x20 } else { 0 };
    }

    fn start_sector(&mut self, now: u64, write: bool) {
        let d = usize::from(self.drv & 3);
        let found = self.drive[d].find(self.cyl[d], self.side, self.sec, self.trk, None).filter(|f| f.1 <= BUF && f.1 > 0);
        let Some((off, len, _, del)) = found else {
            // 레코드 없음: 실제 칩은 몇 바퀴 찾다가 RNF — 그동안 BUSY
            self.mode = 5;
            self.stat = 0x01;
            self.busy_until = now + RNF_TIME;
            return;
        };
        self.i = 0;
        self.n = len;
        self.ready = now + DELAY;
        self.slot = self.ready;
        if write {
            self.mode = 2;
            self.wr_off = off;
            self.stat = 0x03;
        } else {
            if let Some(data) = self.drive[d].data.as_deref() {
                self.buf[..len].copy_from_slice(&data[off..off + len]);
            }
            self.mode = 1;
            self.stat = 0x03 | if del { 0x20 } else { 0 };
        }
    }

    fn command(&mut self, now: u64, c: u8) {
        let d = usize::from(self.drv & 3);
        // 바로 앞 명령이 타입 II/III 였음 (강제 인터럽트의 상태 결정)
        let was_active = (self.cmd & 0x80) != 0 && (self.cmd & 0xF0) != 0xD0;
        self.cmd = c;
        self.mode = 0;
        self.multi = false;
        self.t1 = false;
        self.busy_until = 0;
        if c & 0x80 == 0 {
            // 타입 I
            let cyl0 = self.cyl[d];
            match c & 0xF0 {
                0x00 => {
                    self.cyl[d] = 0;
                    self.trk = 0;
                }
                0x10 => {
                    self.cyl[d] = self.data.min(82);
                    self.trk = self.data;
                }
                _ => {
                    let dir_in = match c & 0xE0 {
                        0x40 => true,
                        0x60 => false,
                        _ => self.dir_in,
                    };
                    self.dir_in = dir_in;
                    self.cyl[d] = if dir_in { (self.cyl[d] + 1).min(82) } else { self.cyl[d].saturating_sub(1) };
                    if c & 0x10 != 0 {
                        self.trk = if dir_in { self.trk.wrapping_add(1) } else { self.trk.wrapping_sub(1) };
                    }
                }
            }
            self.type1_status();
            self.t1 = true;
            // 명령 뒤 한동안 BUSY: 1 ms + 이동한 트랙마다 3 ms
            self.busy_until = now + 600 + u64::from(self.cyl[d].abs_diff(cyl0)) * 60;
            return;
        }
        if c & 0xF0 == 0xD0 {
            // 강제 인터럽트
            if was_active {
                self.stat &= !0x03;
            } else {
                self.type1_status();
                self.t1 = true;
            }
            return;
        }
        if !self.drive[d].inserted() {
            self.stat = 0x80;
            return;
        }
        match c & 0xE0 {
            0x80 => {
                self.multi = c & 0x10 != 0;
                self.start_sector(now, false);
            }
            0xA0 => {
                if self.drive[d].wp {
                    self.stat = 0x40;
                    return;
                }
                self.multi = c & 0x10 != 0;
                self.start_sector(now, true);
            }
            _ if c & 0xF0 == 0xC0 => {
                // 주소 읽기: 트랙의 다음 ID
                let drive = &self.drive[d];
                let ns = match (drive.track(self.cyl[d], self.side), drive.image()) {
                    (Some(o), Some(img)) => usize::from(u16::from_le_bytes([img[o + 4], img[o + 5]])),
                    _ => 0,
                };
                let found = if ns == 0 { None } else { drive.find(self.cyl[d], self.side, 0, 0, Some(usize::from(self.idx) % ns)) };
                let Some((_, _, id, _)) = found else {
                    self.stat = 0x10;
                    return;
                };
                self.idx = self.idx.wrapping_add(1);
                self.buf[..4].copy_from_slice(&id);
                self.buf[4] = 0;
                self.buf[5] = 0;
                self.sec = id[0];
                self.n = 6;
                self.i = 0;
                self.mode = 3;
                self.stat = 0x03;
                self.ready = now + DELAY;
            }
            // 트랙 읽기·쓰기(포맷)는 없음
            _ => self.stat = 0x10,
        }
    }

    /// CPU 가 데이터를 안 읽는 명령: 밀린 시간만큼 LOST DATA 로 처리
    fn catchup(&mut self, now: u64) {
        if (self.mode != 1 && self.mode != 3) || now < self.ready {
            return;
        }
        while (self.mode == 1 || self.mode == 3) && now.wrapping_sub(self.slot) > LOST && now > self.slot {
            self.i += 1;
            self.slot += BYTE;
            if self.i >= self.n {
                if self.mode == 1 {
                    self.multi = false;
                }
                self.mode = 0;
                self.stat = 0x04;
                return;
            }
        }
    }

    fn finish_sector(&mut self, now: u64) {
        if self.multi {
            self.sec = self.sec.wrapping_add(1);
            let write = self.mode == 2;
            self.start_sector(now, write);
            if self.mode == 5 {
                // 다중 섹터는 레코드 없음으로 끝나도 정상 종료
                self.mode = 0;
                self.stat = 0;
            }
            return;
        }
        self.mode = 0;
        self.stat = 0;
    }

    pub(crate) fn read(&mut self, now: u64, reg: u16) -> u8 {
        self.last = now + 1;
        self.catchup(now);
        match reg {
            0 => {
                if self.mode == 5 {
                    if now >= self.busy_until {
                        self.mode = 0;
                        self.stat = 0x10;
                    } else {
                        return 0x01;
                    }
                }
                let mut s = self.stat;
                if self.mode != 0 && now < self.ready {
                    s &= !0x02;
                }
                if self.mode == 0 && (self.t1 || self.cmd & 0x80 == 0) {
                    // 타입 I 상태: 색인 펄스, 아직 이동 중
                    s = (s & !0x02) | if now % 800_000 < 16_000 { 0x02 } else { 0 };
                    if now < self.busy_until {
                        s |= 0x01;
                    }
                }
                // 디스크 없이 낸 명령이 남긴 NOT READY 를 지움 (지우기만 함)
                if self.cur().inserted() {
                    s &= 0x7F;
                }
                s
            }
            1 => self.trk,
            2 => self.sec,
            3 => {
                if (self.mode == 1 || self.mode == 3) && now >= self.ready {
                    let v = self.buf[self.i];
                    self.i += 1;
                    self.data = v;
                    self.slot = now;
                    if self.i >= self.n {
                        if self.mode == 1 {
                            self.finish_sector(now);
                        } else {
                            self.mode = 0;
                            self.stat = 0;
                        }
                    }
                    return v;
                }
                self.data
            }
            _ => 0xFF,
        }
    }

    pub(crate) fn write(&mut self, now: u64, reg: u16, v: u8) {
        self.last = now + 1;
        match reg {
            0 => self.command(now, v),
            1 => self.trk = v,
            2 => self.sec = v,
            3 => {
                self.data = v;
                if self.mode == 2 && now >= self.ready {
                    self.buf[self.i] = v;
                    self.i += 1;
                    if self.i >= self.n {
                        let (off, n) = (self.wr_off, self.n);
                        let d = &mut self.drive[usize::from(self.drv & 3)];
                        if let Some(data) = d.data.as_deref_mut()
                            && off + n <= d.len
                        {
                            data[off..off + n].copy_from_slice(&self.buf[..n]);
                            d.dirty = true;
                        }
                        self.finish_sector(now);
                    }
                }
            }
            4 => {
                self.drv = v & 3;
                self.side = (v >> 4) & 1;
                self.motor = v & 0x80 != 0;
            }
            _ => {}
        }
    }
}

/// D88 머리의 크기가 파일 크기와 맞는가 (머리의 크기가 더 작아도 트랙 표가 말이 되면 받음)
pub fn is_d88(d: &[u8]) -> bool {
    let n = d.len();
    if n < 0x2B0 + 16 {
        return false;
    }
    let sz = le32(d, 0x1C) as usize;
    if sz == n {
        return true;
    }
    let t0 = le32(d, 0x20) as usize;
    sz < n && sz >= 0x2B0 + 16 && t0 >= 0x2B0 && t0 + 16 <= sz
}

/// 2HD(미디어 0x20, 또는 첫 트랙이 26섹터)인가 — turbo 의 자동 부팅 장치를 고를 때
pub fn d88_is_2hd(d: &[u8]) -> bool {
    if d.len() < 0x2B0 + 16 {
        return false;
    }
    if d[0x1B] == 0x20 {
        return true;
    }
    let o = le32(d, 0x20) as usize;
    o.checked_add(16).is_some_and(|e| e <= d.len()) && u16::from_le_bytes([d[o + 4], d[o + 5]]) == 26 && d[o + 3] == 1
}

/// [`raw2d_to_d88`] 에 필요한 `out` 의 최대 크기 (160 트랙)
pub const RAW2D_D88_MAX: usize = 0x2B0 + 160 * 16 * (16 + 256);

/// 원시 2D/2DD 이미지(256 B x 16 섹터 x 트랙)를 D88 로. 바이트 수. 원본에 되쓰지 않으므로 쓰기 보호로 꽂는다.
pub fn raw2d_to_d88(raw: &[u8], out: &mut [u8]) -> Option<usize> {
    if raw.is_empty() || !raw.len().is_multiple_of(4096) {
        return None;
    }
    let tracks = raw.len() / 4096;
    let size = 0x2B0 + tracks * 16 * (16 + 256);
    if tracks > 160 || out.len() < size {
        return None;
    }
    let out = &mut out[..size];
    out.fill(0);
    out[..5].copy_from_slice(b"RAW2D");
    let mut p = 0x2B0;
    for t in 0..tracks {
        out[0x20 + 4 * t..0x24 + 4 * t].copy_from_slice(&(p as u32).to_le_bytes());
        for s in 0..16 {
            out[p..p + 6].copy_from_slice(&[(t >> 1) as u8, (t & 1) as u8, s as u8 + 1, 1, 16, 0]);
            out[p + 15] = 1;
            out[p + 16..p + 272].copy_from_slice(&raw[(t * 16 + s) * 256..][..256]);
            p += 272;
        }
    }
    out[0x1C..0x20].copy_from_slice(&(size as u32).to_le_bytes());
    Some(size)
}
