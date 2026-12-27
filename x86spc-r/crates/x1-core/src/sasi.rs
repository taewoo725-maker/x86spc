//! turbo 의 SASI 하드디스크 (I/O 0FD0~0FD3). 드라이브 0~3 = ID0 LUN0·1, ID1 LUN0·1. 섹터는 256바이트.
//! 0FD0 데이터, 0FD1 쓰기=선택 해제·읽기=상태(bit0 REQ 1 BSY 2 I/O 3 C/D 4 MSG), 0FD2 버스 리셋, 0FD3 쓰기=선택.

/// 파일에 바로 읽고 쓰는 쪽 (앱이 구현)
pub trait HdIo {
    /// 드라이브의 256바이트 섹터 하나. 성공이면 참
    fn read(&mut self, drive: usize, lba: u32, buf: &mut [u8; 256]) -> bool;
    fn write(&mut self, drive: usize, lba: u32, buf: &[u8; 256]) -> bool;
}

const FREE: u8 = 0;
const SELWAIT: u8 = 1;
const CMD: u8 = 2;
const DIN: u8 = 3;
const DOUT: u8 = 4;
const STATUS: u8 = 5;
const MSG: u8 = 6;
/// `pos` 값: 짧은 응답·SPECIFY 파라미터
const POS_REPLY: u32 = 0xFFFF_FFFF;
const POS_PARAM: u32 = 0xFFFF_FFFE;

pub struct Sasi {
    /// 드라이브마다 256바이트 섹터 수 (0 = 없음)
    pub(crate) secs: [u32; 4],
    pub(crate) mem: [Option<&'static mut [u8]>; 4],
    pub(crate) io: Option<&'static mut dyn HdIo>,
    pub dirty: bool,
    /// 섹터를 읽고 쓴 횟수 (접근 소리·불)
    pub(crate) used: u32,
    /// 드라이브마다 아직 가져가지 않은 쓴 섹터 범위 [처음, 끝) — 메모리 이미지만
    pub(crate) span: [(u32, u32); 4],
    buf: [u8; 256],
    bi: u16,
    phase: u8,
    id: u8,
    cmd: [u8; 16],
    cmd_n: u8,
    sense: u8,
    stat: u8,
    lun: u8,
    pos: u32,
    left: u32,
    tmp: [u8; 16],
    tmp_i: u8,
}

impl Sasi {
    pub(crate) fn free(&mut self) {
        self.phase = FREE;
    }

    pub(crate) fn state(&mut self, v: &mut dyn chips::state::Visit) {
        chips::items!(v; self.buf, self.bi, self.phase, self.id, self.cmd, self.cmd_n, self.sense, self.stat, self.lun, self.pos, self.left,
            self.tmp, self.tmp_i);
    }

    /// DMA 의 RDY: REQ 가 서 있는 단계
    pub(crate) fn drq(&self) -> bool {
        self.phase >= CMD
    }

    fn status(&self) -> u8 {
        match self.phase {
            SELWAIT => 0x02,
            CMD => 0x0B,
            DIN => 0x07,
            DOUT => 0x03,
            STATUS => 0x0F,
            MSG => 0x1F,
            _ => 0,
        }
    }

    fn drive(&self) -> usize {
        usize::from((self.id * 2 + ((self.cmd[1] >> 5) & 1)) & 3)
    }

    fn xfer(&mut self, write: bool) -> bool {
        let (d, lba) = (self.drive(), self.pos);
        if lba >= self.secs[d] {
            return false;
        }
        self.used = self.used.wrapping_add(1);
        if let Some(m) = self.mem[d].as_deref_mut() {
            let Some(s) = m.get_mut(lba as usize * 256..).and_then(|s| s.get_mut(..256)) else { return false };
            if write {
                s.copy_from_slice(&self.buf);
                self.dirty = true;
                let (a, b) = self.span[d];
                self.span[d] = if a == b { (lba, lba + 1) } else { (a.min(lba), b.max(lba + 1)) };
            } else {
                self.buf.copy_from_slice(s);
            }
            return true;
        }
        let Some(io) = self.io.as_deref_mut() else { return false };
        if write {
            self.dirty = true;
            io.write(d, lba, &self.buf)
        } else {
            io.read(d, lba, &mut self.buf)
        }
    }

    fn finish(&mut self, status: u8, sense: u8) {
        self.stat = status;
        self.sense = sense;
        self.phase = STATUS;
    }

    /// 명령 6바이트가 모임
    fn exec(&mut self) {
        let d = self.drive();
        let lba = u32::from(self.cmd[1] & 0x1F) << 16 | u32::from(self.cmd[2]) << 8 | u32::from(self.cmd[3]);
        let nb = if self.cmd[4] != 0 { u32::from(self.cmd[4]) } else { 256 };
        let cap = self.secs[d];
        let op = self.cmd[0];
        self.lun = (self.cmd[1] >> 5) & 7;
        if op == 0x03 {
            // 요청 센스: 4바이트
            let last = cap.saturating_sub(1);
            self.tmp[..4].copy_from_slice(&[self.sense, (self.lun << 5) | ((last >> 16) & 0x1F) as u8, (last >> 8) as u8, last as u8]);
            self.tmp_i = 0;
            self.left = 4;
            self.pos = POS_REPLY;
            self.sense = 0;
            self.phase = DIN;
            return;
        }
        if cap == 0 {
            self.finish(0x02, 0x04);
            return;
        }
        if op == 0x08 || op == 0x0A {
            if u64::from(lba) + u64::from(nb) > u64::from(cap) {
                self.finish(0x02, 0x21);
                return;
            }
            self.pos = lba;
            self.left = nb * 256;
            self.bi = if op == 0x08 { 256 } else { 0 };
            self.phase = if op == 0x08 { DIN } else { DOUT };
            return;
        }
        if op == 0x0C {
            // 드라이브 파라미터: 10바이트 받음
            self.tmp_i = 0;
            self.left = 10;
            self.pos = POS_PARAM;
            self.phase = DOUT;
            return;
        }
        self.finish(0, 0);
    }

    pub(crate) fn read(&mut self, reg: u16) -> u8 {
        if reg == 1 {
            return self.status();
        }
        if reg != 0 {
            return 0xFF;
        }
        match self.phase {
            DIN => {
                let v = if self.pos == POS_REPLY {
                    self.tmp_i += 1;
                    self.tmp[usize::from((self.tmp_i - 1) & 15)]
                } else {
                    if self.bi >= 256 {
                        if !self.xfer(false) {
                            self.buf = [0; 256];
                        }
                        self.pos += 1;
                        self.bi = 0;
                    }
                    self.bi += 1;
                    self.buf[usize::from((self.bi - 1) & 255)]
                };
                self.left = self.left.wrapping_sub(1);
                if self.left == 0 {
                    self.phase = STATUS;
                }
                v
            }
            STATUS => {
                self.phase = MSG;
                self.stat
            }
            MSG => {
                self.phase = FREE;
                0
            }
            _ => 0xFF,
        }
    }

    pub(crate) fn write(&mut self, reg: u16, v: u8) {
        if reg == 2 {
            self.phase = FREE;
            return;
        }
        if reg == 1 {
            // 선택 해제: 응답했으면 명령 단계로
            if self.phase == SELWAIT {
                self.phase = CMD;
                self.cmd_n = 0;
            }
            return;
        }
        if reg == 3 || (reg == 0 && self.phase == FREE) {
            // 선택 시작: v = 대상 ID 비트마스크
            if self.phase != FREE {
                return;
            }
            if let Some(id) = (0..2).find(|&id| v & (1 << id) != 0 && (self.secs[id * 2] != 0 || self.secs[id * 2 + 1] != 0)) {
                self.id = id as u8;
                self.stat = 0;
                self.phase = SELWAIT;
            }
            return;
        }
        if reg != 0 {
            return;
        }
        if self.phase == CMD {
            self.cmd[usize::from(self.cmd_n & 15)] = v;
            self.cmd_n = self.cmd_n.wrapping_add(1);
            if self.cmd_n >= 6 {
                self.exec();
            }
        } else if self.phase == DOUT {
            if self.pos == POS_PARAM {
                self.tmp[usize::from(self.tmp_i & 15)] = v;
                self.tmp_i = self.tmp_i.wrapping_add(1);
            } else {
                self.buf[usize::from(self.bi & 255)] = v;
                self.bi += 1;
                if self.bi >= 256 {
                    self.xfer(true);
                    self.pos += 1;
                    self.bi = 0;
                }
            }
            self.left = self.left.wrapping_sub(1);
            if self.left == 0 {
                self.finish(0, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 선택 → 명령 6바이트(쓰기 0x0A, 섹터 2, 1개) → 256바이트 → 이미지와 쓴 범위
    #[test]
    fn write_one_sector_marks_the_span() {
        let mem: &'static mut [u8] = Box::leak(vec![0u8; 8 * 256].into_boxed_slice());
        let mut s = Sasi { secs: [8, 0, 0, 0], mem: [Some(mem), None, None, None], io: None, dirty: false, used: 0, span: [(0, 0); 4], buf: [0; 256], bi: 0, phase: FREE, id: 0, cmd: [0; 16], cmd_n: 0, sense: 0, stat: 0, lun: 0, pos: 0, left: 0, tmp: [0; 16], tmp_i: 0 };
        s.write(3, 1);
        s.write(1, 0);
        for b in [0x0A, 0, 0, 2, 1, 0] {
            s.write(0, b);
        }
        for _ in 0..256 {
            s.write(0, 0x5A);
        }
        assert_eq!((s.span[0], s.used, s.read(0)), ((2, 3), 1, 0));
        assert!(s.mem[0].as_deref().is_some_and(|m| m[512..768].iter().all(|&b| b == 0x5A) && m[768] == 0));
    }
}
