// made in Kim.T.W. 수정일 : 2026-12-12
//! 공유 거울 창 (저장장치 개편 R1, 기획안 §8-15 설계 1·2): 예약 코어(쓰는 쪽 1개)가 읽은 블록을 `N` 칸에 두고,
//! 메인 코어(읽는 쪽 1개)는 **기다리거나 쓰지 않고** 복사만 한다. 락 없음.
//!
//! # 프로토콜: 칸마다 seqlock
//! 칸 = (`seq` 세대, `block` 블록 번호, `touch` 사용 표시, 데이터 `W` 개의 `u64` 낱말).
//! `seq` 가 **홀수**이면 쓰는 쪽이 그 칸을 고치는 중이다.
//!
//! * 쓰는 쪽: `seq = 홀수`(Relaxed) → `fence(Release)` → 데이터·`block` 쓰기(Relaxed) → `seq = 짝수`(**Release**).
//! * 읽는 쪽: `s1 = seq`(**Acquire**) → `block` 확인 → 데이터 복사(Relaxed) → `fence(Acquire)` → `s2 = seq`(Relaxed).
//!   `s1` 이 홀수이거나 `s1 != s2` 이면 복사본은 버리고 `Retry`. 같고 짝수일 때만 `Hit`.
//!
//! # 왜 데이터가 `AtomicU64` 인가 (UB 없는 복사)
//! 쓰는 쪽이 고치는 도중의 메모리를 일반 참조로 읽으면 데이터 경합 = UB 이다(결과를 버려도). 그래서 데이터
//! 칸을 전부 `AtomicU64`(Relaxed 읽기·쓰기)로 두었다. 경합하는 접근이 모두 원자적이라 **정의된 동작**이고, 찢어진
//! 값이 나올 수는 있어도 위 `s1`/`s2` 검사가 그 복사본을 **받아들이지 않게** 한다(Boehm 의 seqlock 규칙: 데이터는
//! 원자적 Relaxed + 읽기 쪽 Acquire fence). `unsafe` 가 필요 없어 크레이트의 `forbid(unsafe_code)` 를 그대로 둔다.
//! 비용: 섹터 512 B = 낱말 64 번 읽기. x86 에서 Relaxed `u64` 읽기·쓰기는 일반 `mov` 다.
//!
//! # 두 번째 쓰는 쪽은 없다: 메인의 쓰기는 [`WriteOverlay`]
//! 메인이 섹터를 쓸 때 거울을 직접 고치면 쓰는 쪽이 둘이 된다(seqlock 은 쓰는 쪽 1개 전제, 락 없이 두 쓰는 쪽을
//! 맞추려면 CAS 칸 점유가 필요하고 메인이 기다릴 수도 있게 된다). 그래서 **메인은 거울에 쓰지 않는다.** 대신 메인
//! 소유의 작은 `(LBA → 512 B)` 표 [`WriteOverlay`] 에 쓴 섹터를 두고, 읽을 때 **거울보다 먼저** 이 표를 본다
//! ([`read_sector`]). 항목은 쓰기 링에 실려 가 서버가 디스크에 쓰고 거울을 갱신(또는 무효화)했다고 알려 올 때
//! ([`WriteOverlay::ack`]) 비로소 빠진다. 거울은 한 쓰는 쪽(예약 코어)만 고치므로 seqlock 이 그대로 유효하다.
//!
//! 한계: 세대는 `u32` 라 복사 하나가 도는 사이 같은 칸이 2^31 번 다시 채워지면 속는다(현실적으로 불가능).

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};

/// 빈 칸 표시(블록 번호로 쓸 수 없는 값).
pub const EMPTY: u64 = u64::MAX;

/// 칸에 담는 값 = 블록 번호 + 1 (빈 칸 `EMPTY` 는 0). 처음 값이 모두 0 이라 큰 정적 거울이 실행 파일에 실리지 않는다 (2026-12-12).
const fn enc(block: u64) -> u64 {
    block.wrapping_add(1)
}

struct Slot<const W: usize> {
    seq: AtomicU32,
    block: AtomicU64,
    /// 읽는 쪽이 `Hit` 때 남기는 틱 — 쓰는 쪽이 쫓아낼 칸(LRU)을 고르는 데 쓴다.
    touch: AtomicU32,
    data: [AtomicU64; W],
}

impl<const W: usize> Slot<W> {
    const fn new() -> Self {
        Self { seq: AtomicU32::new(0), block: AtomicU64::new(enc(EMPTY)), touch: AtomicU32::new(0), data: [const { AtomicU64::new(0) }; W] }
    }
}

/// 거울 창: `N` 칸 × 블록 `W*8` 바이트. `static` 으로 만들고 [`Mirror::open`] 으로 두 손잡이를 받는다.
pub struct Mirror<const N: usize, const W: usize> {
    slots: [Slot<W>; N],
    taken: AtomicBool,
}

impl<const N: usize, const W: usize> Default for Mirror<N, W> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize, const W: usize> Mirror<N, W> {
    /// 블록 하나의 바이트 수.
    pub const BLOCK: usize = W * 8;

    pub const fn new() -> Self {
        assert!(N > 0 && W > 0);
        Self { slots: [const { Slot::new() }; N], taken: AtomicBool::new(false) }
    }

    /// 쓰는 쪽(예약 코어)과 읽는 쪽(메인)의 손잡이. 이미 나눠졌으면 `None`.
    pub fn open(&self) -> Option<(MirrorWriter<'_, N, W>, MirrorReader<'_, N, W>)> {
        if self.taken.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some((MirrorWriter { m: self, cursor: 0 }, MirrorReader { m: self, tick: 0 }))
    }
}

/// 거울 조회 결과.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    /// `out` 에 일관된 복사본이 들어 있다.
    Hit,
    /// 그 블록은 거울에 없다(서버에 읽기 요청을 보낼 차례).
    Miss,
    /// 복사 중 쓰는 쪽이 그 칸을 고쳤다 — `out` 은 버리고 다시 시도(기다리지 말고 다음 기회에).
    Retry,
}

/// 읽는 쪽(메인). 기다리지도 거울을 쓰지도 않는다(칸의 `touch` 표시만 남김).
pub struct MirrorReader<'a, const N: usize, const W: usize> {
    m: &'a Mirror<N, W>,
    tick: u32,
}

impl<const N: usize, const W: usize> MirrorReader<'_, N, W> {
    /// `block` 의 `offset..offset+out.len()` 바이트를 `out` 에 복사한다. 범위가 블록을 넘으면 `Miss`.
    /// `Hit` 일 때만 `out` 이 유효하다(`Miss`/`Retry` 일 때 내용은 불특정).
    pub fn lookup_copy(&mut self, block: u64, offset: usize, out: &mut [u8]) -> Lookup {
        debug_assert!(block != EMPTY);
        if block == EMPTY || offset.checked_add(out.len()).is_none_or(|e| e > Mirror::<N, W>::BLOCK) {
            return Lookup::Miss;
        }
        for s in &self.m.slots {
            let s1 = s.seq.load(Ordering::Acquire);
            if s.block.load(Ordering::Relaxed) != enc(block) {
                continue;
            }
            if s1 & 1 != 0 {
                return Lookup::Retry; // 이 칸이 지금 고쳐지는 중
            }
            copy_out(&s.data, offset, out);
            fence(Ordering::Acquire);
            if s.seq.load(Ordering::Relaxed) != s1 {
                return Lookup::Retry;
            }
            self.tick = self.tick.wrapping_add(1);
            s.touch.store(self.tick, Ordering::Relaxed);
            return Lookup::Hit;
        }
        Lookup::Miss
    }

    /// [`lookup_copy`](Self::lookup_copy) 를 `Retry` 면 최대 `tries` 번 되풀이한다(그래도 `Retry` 일 수 있음).
    pub fn lookup_copy_retry(&mut self, block: u64, offset: usize, out: &mut [u8], tries: u32) -> Lookup {
        let mut r = Lookup::Retry;
        for _ in 0..tries.max(1) {
            r = self.lookup_copy(block, offset, out);
            if r != Lookup::Retry {
                break;
            }
            core::hint::spin_loop();
        }
        r
    }
}

fn copy_out<const W: usize>(data: &[AtomicU64; W], offset: usize, out: &mut [u8]) {
    let (mut pos, mut o) = (offset, 0);
    while o < out.len() {
        let w = data[pos / 8].load(Ordering::Relaxed).to_le_bytes();
        let s = pos % 8;
        let n = (8 - s).min(out.len() - o);
        out[o..o + n].copy_from_slice(&w[s..s + n]);
        pos += n;
        o += n;
    }
}

/// 쓰는 쪽(예약 코어).
pub struct MirrorWriter<'a, const N: usize, const W: usize> {
    m: &'a Mirror<N, W>,
    cursor: usize,
}

impl<const N: usize, const W: usize> MirrorWriter<'_, N, W> {
    /// `block` 이 들어 있는 칸(쓰는 쪽은 유일한 쓴이라 일관되게 읽는다).
    pub fn slot_of(&self, block: u64) -> Option<usize> {
        self.m.slots.iter().position(|s| s.block.load(Ordering::Relaxed) == enc(block))
    }

    /// 새 블록을 넣을 칸: 빈 칸 우선, 없으면 `touch` 가 가장 오래된 칸(같으면 돌아가며).
    pub fn pick_victim(&mut self) -> usize {
        if let Some(i) = self.m.slots.iter().position(|s| s.block.load(Ordering::Relaxed) == enc(EMPTY)) {
            return i;
        }
        let max = self.max_touch();
        // 가장 오래된 = max 에서 가장 멀리 떨어진 touch (틱 되감김에도 견디게 뺄셈으로 비교)
        let mut best = self.cursor % N;
        let mut best_age = 0u32;
        for k in 0..N {
            let i = (self.cursor + k) % N;
            let age = max.wrapping_sub(self.m.slots[i].touch.load(Ordering::Relaxed));
            if age > best_age {
                best_age = age;
                best = i;
            }
        }
        self.cursor = (best + 1) % N;
        best
    }

    fn max_touch(&self) -> u32 {
        // 틱은 되감길 수 있어 단순 max 대신 "아무 칸의 값"을 기준점으로 삼고 가장 앞선 것을 찾는다.
        let mut max = self.m.slots[0].touch.load(Ordering::Relaxed);
        for s in &self.m.slots[1..] {
            let t = s.touch.load(Ordering::Relaxed);
            if t.wrapping_sub(max) as i32 > 0 {
                max = t;
            }
        }
        max
    }

    /// `slot` 을 `block` 으로 채우기 시작한다(세대를 홀수로). 같은 블록을 가진 다른 칸은 먼저 비운다.
    /// 돌려받은 [`Fill`] 에 쓰고 [`Fill::commit`] 해야 보이게 된다. 그냥 버리면 그 칸은 빈 칸이 된다.
    pub fn begin_fill(&mut self, slot: usize, block: u64) -> Fill<'_, N, W> {
        assert!(slot < N && block != EMPTY);
        for j in 0..N {
            if j != slot && self.m.slots[j].block.load(Ordering::Relaxed) == enc(block) {
                self.empty_slot(j);
            }
        }
        let max = self.max_touch();
        let s = &self.m.slots[slot];
        let g = s.seq.load(Ordering::Relaxed);
        debug_assert!(g & 1 == 0);
        s.seq.store(g.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        s.touch.store(max, Ordering::Relaxed); // 새로 채운 칸은 "방금 쓴" 칸
        Fill { s, g, block, done: false }
    }

    /// `block` 을 거울에서 없앤다. 있었으면 `true`.
    pub fn invalidate(&mut self, block: u64) -> bool {
        match self.slot_of(block) {
            Some(i) => {
                self.empty_slot(i);
                true
            }
            None => false,
        }
    }

    fn empty_slot(&self, i: usize) {
        let s = &self.m.slots[i];
        let g = s.seq.load(Ordering::Relaxed);
        s.seq.store(g.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        s.block.store(enc(EMPTY), Ordering::Relaxed);
        s.seq.store(g.wrapping_add(2), Ordering::Release);
    }
}

/// 채우는 중인 칸(쓰는 쪽 전용). 이 값이 살아 있는 동안 그 칸의 세대는 홀수다.
pub struct Fill<'a, const N: usize, const W: usize> {
    s: &'a Slot<W>,
    g: u32,
    block: u64,
    done: bool,
}

impl<const N: usize, const W: usize> Fill<'_, N, W> {
    /// 블록 안 `offset` 부터 `data` 를 쓴다. 범위를 넘으면 패닉.
    pub fn write(&mut self, offset: usize, data: &[u8]) {
        assert!(offset + data.len() <= Mirror::<N, W>::BLOCK);
        let (mut pos, mut i) = (offset, 0);
        while i < data.len() {
            let s = pos % 8;
            let n = (8 - s).min(data.len() - i);
            let cell = &self.s.data[pos / 8];
            if n == 8 {
                cell.store(u64::from_le_bytes(data[i..i + 8].try_into().unwrap()), Ordering::Relaxed);
            } else {
                let mut w = cell.load(Ordering::Relaxed).to_le_bytes();
                w[s..s + n].copy_from_slice(&data[i..i + n]);
                cell.store(u64::from_le_bytes(w), Ordering::Relaxed);
            }
            pos += n;
            i += n;
        }
    }

    /// 보이게 한다: `block` 번호를 쓰고 세대를 짝수로(Release).
    pub fn commit(mut self) {
        self.finish(self.block);
    }

    fn finish(&mut self, block: u64) {
        self.done = true;
        self.s.block.store(enc(block), Ordering::Relaxed);
        self.s.seq.store(self.g.wrapping_add(2), Ordering::Release);
    }
}

impl<const N: usize, const W: usize> Drop for Fill<'_, N, W> {
    fn drop(&mut self) {
        if !self.done {
            self.finish(EMPTY); // 중도 포기: 반쯤 쓴 칸은 빈 칸으로
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// 메인 전용: 최근 쓴 섹터 덮개

/// 섹터 크기.
pub const SECTOR: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum St {
    Free,
    /// 쓰였지만 아직 쓰기 링에 안 실림
    Dirty,
    /// 쓰기 링에 실렸고 서버의 완료(`ack`)를 기다림 — 그동안 읽기는 계속 여기서 답한다
    Sent,
}

struct Entry {
    lba: u64,
    st: St,
    /// `put` 때마다 늘어나는 번호: 이미 보낸 옛 쓰기의 `ack` 가 새로 덮어쓴 항목을 지우지 않게 한다.
    ver: u32,
    data: [u8; SECTOR],
}

/// 메인이 쓴 섹터 `(LBA → 512 B)` 의 고정 크기 표. **메인 혼자 소유**(원자 연산 없음).
/// 항목은 `put` → (`drain_to_ring` 으로 쓰기 링에 실림) → `ack`(서버가 디스크에 쓰고 거울을 맞춘 뒤) 에 빠진다.
pub struct WriteOverlay<const M: usize> {
    e: [Entry; M],
    next_ver: u32,
}

/// 표가 가득 차 새 LBA 를 못 넣었다(메인은 기다리지 않고 호출 쪽이 `BUSY` 로 처리).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

impl<const M: usize> Default for WriteOverlay<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const M: usize> WriteOverlay<M> {
    pub const fn new() -> Self {
        Self { e: [const { Entry { lba: 0, st: St::Free, ver: 0, data: [0; SECTOR] } }; M], next_ver: 0 }
    }

    fn find(&self, lba: u64) -> Option<usize> {
        self.e.iter().position(|x| x.st != St::Free && x.lba == lba)
    }

    /// 아직 서버가 끝냈다고 알리지 않은 `lba` 의 최신 내용.
    pub fn get(&self, lba: u64) -> Option<&[u8; SECTOR]> {
        self.find(lba).map(|i| &self.e[i].data)
    }

    /// 섹터를 쓴다(같은 LBA 면 덮어쓰고 다시 `Dirty`). 자리가 없으면 `Full`.
    pub fn put(&mut self, lba: u64, data: &[u8; SECTOR]) -> Result<(), Full> {
        let i = match self.find(lba) {
            Some(i) => i,
            None => self.e.iter().position(|x| x.st == St::Free).ok_or(Full)?,
        };
        self.next_ver = self.next_ver.wrapping_add(1);
        let x = &mut self.e[i];
        x.lba = lba;
        x.st = St::Dirty;
        x.ver = self.next_ver;
        x.data = *data;
        Ok(())
    }

    /// `Dirty` 항목마다 `send(lba, ver, data)` 를 부른다. `true`(쓰기 링이 받음)면 `Sent` 로 바꾸되 **항목은 남긴다**.
    /// 링이 가득 차 `false` 면 거기서 멈춘다(다음에 다시). 받은 항목 수를 돌려준다.
    /// (서버가 완료를 알릴 때 `ack(lba, ver)` 를 부르는 건 R2 의 몫.)
    pub fn drain_to_ring(&mut self, mut send: impl FnMut(u64, u32, &[u8; SECTOR]) -> bool) -> usize {
        let mut n = 0;
        for x in self.e.iter_mut().filter(|x| x.st == St::Dirty) {
            if !send(x.lba, x.ver, &x.data) {
                break;
            }
            x.st = St::Sent;
            n += 1;
        }
        n
    }

    /// 서버가 `(lba, ver)` 쓰기를 끝냈다(거울도 새 내용이거나 무효화됨). 그 뒤 새로 `put` 되지 않았을 때만 항목을 비운다.
    pub fn ack(&mut self, lba: u64, ver: u32) -> bool {
        match self.find(lba) {
            Some(i) if self.e[i].st == St::Sent && self.e[i].ver == ver => {
                self.e[i].st = St::Free;
                true
            }
            _ => false,
        }
    }

    /// 서버가 쓰기에 실패했거나 링에 실은 걸 취소할 때: `Sent` 를 `Dirty` 로 되돌려 다시 보낼 수 있게 한다.
    pub fn requeue(&mut self, lba: u64, ver: u32) {
        if let Some(i) = self.find(lba)
            && self.e[i].st == St::Sent
            && self.e[i].ver == ver
        {
            self.e[i].st = St::Dirty;
        }
    }

    /// 아직 `ack` 안 된 항목 수(flush 가 이게 0 이 될 때까지 기다린다).
    pub fn pending(&self) -> usize {
        self.e.iter().filter(|x| x.st != St::Free).count()
    }
}

/// 섹터 읽기의 표준 경로: **덮개 먼저, 없으면 거울**. `lba` 의 블록 = `lba / spb`, 블록 안 위치 = `(lba % spb) * 512`.
/// `Hit` 이면 `out` 이 채워졌다(덮개에서든 거울에서든).
pub fn read_sector<const M: usize, const N: usize, const W: usize>(
    ov: &WriteOverlay<M>,
    rd: &mut MirrorReader<'_, N, W>,
    lba: u64,
    spb: u64,
    out: &mut [u8; SECTOR],
) -> Lookup {
    if let Some(d) = ov.get(lba) {
        *out = *d;
        return Lookup::Hit;
    }
    rd.lookup_copy(lba / spb, (lba % spb) as usize * SECTOR, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::AtomicBool;

    const W: usize = 256; // 블록 2048 B
    const BLK: usize = W * 8;
    type M = Mirror<4, W>;

    fn pat(block: u64, ver: u32, p: usize) -> u8 {
        if p % 8 < 4 { (ver >> (8 * (p % 8))) as u8 } else { ((block as u32 * 1000 + (p / 8) as u32) >> (8 * (p % 8 - 4))) as u8 }
    }

    fn fill(wr: &mut MirrorWriter<'_, 4, W>, slot: usize, block: u64, ver: u32) {
        let mut f = wr.begin_fill(slot, block);
        for w in 0..W {
            let b: [u8; 8] = core::array::from_fn(|k| pat(block, ver, w * 8 + k));
            f.write(w * 8, &b);
        }
        f.commit();
    }

    /// 복사본이 (block, 어떤 한 version) 하나의 내용인지 확인하고 그 version 을 돌려준다.
    fn check(block: u64, offset: usize, out: &[u8]) -> u32 {
        let mut vb = [None::<u8>; 4];
        for (i, &b) in out.iter().enumerate() {
            let p = offset + i;
            if p % 8 < 4 {
                match vb[p % 8] {
                    None => vb[p % 8] = Some(b),
                    Some(x) => assert_eq!(x, b, "torn version byte at {p}"),
                }
            } else {
                assert_eq!(b, pat(block, 0, p), "torn block-id byte at {p}");
            }
        }
        let v = u32::from_le_bytes(core::array::from_fn(|k| vb[k].expect("range too short")));
        for (i, &b) in out.iter().enumerate() {
            assert_eq!(b, pat(block, v, offset + i), "mixed versions at {}", offset + i);
        }
        v
    }

    #[test]
    fn semantics() {
        let m = M::new();
        let (mut wr, mut rd) = m.open().unwrap();
        assert!(m.open().is_none());
        let mut out = [0u8; 512];
        assert_eq!(rd.lookup_copy(7, 0, &mut out), Lookup::Miss);

        let s = wr.pick_victim();
        assert_eq!(s, 0);
        fill(&mut wr, s, 7, 1);
        assert_eq!(rd.lookup_copy(7, 512, &mut out), Lookup::Hit);
        assert_eq!(check(7, 512, &out), 1);
        // 안 맞는 위치(8 의 배수 아님)·블록 끝
        let mut o3 = [0u8; 13];
        assert_eq!(rd.lookup_copy(7, BLK - 13, &mut o3), Lookup::Hit);
        assert_eq!(rd.lookup_copy(7, BLK - 12, &mut o3), Lookup::Miss); // 범위 초과
        assert_eq!(rd.lookup_copy(8, 0, &mut out), Lookup::Miss);

        // 같은 블록 다시 채우기(새 버전) — 다른 칸에 채워도 옛 칸은 비워진다
        let s2 = wr.pick_victim();
        assert_eq!(s2, 1);
        fill(&mut wr, s2, 7, 2);
        assert_eq!(wr.slot_of(7), Some(1));
        assert_eq!(rd.lookup_copy(7, 0, &mut out), Lookup::Hit);
        assert_eq!(check(7, 0, &out), 2);

        // 무효화
        assert!(wr.invalidate(7));
        assert!(!wr.invalidate(7));
        assert_eq!(rd.lookup_copy(7, 0, &mut out), Lookup::Miss);

        // 중도 포기하면 빈 칸
        let s = wr.pick_victim();
        drop(wr.begin_fill(s, 9));
        assert_eq!(rd.lookup_copy(9, 0, &mut out), Lookup::Miss);
        assert_eq!(wr.slot_of(9), None);
    }

    #[test]
    fn eviction_lru() {
        let m = M::new();
        let (mut wr, mut rd) = m.open().unwrap();
        let mut out = [0u8; 16];
        for b in 0..4u64 {
            let s = wr.pick_victim();
            assert_eq!(s, b as usize); // 빈 칸부터
            fill(&mut wr, s, b, 1);
        }
        // 블록 0,2,3 을 읽어 두면 가장 안 쓴 칸은 블록 1
        for b in [0u64, 2, 3] {
            assert_eq!(rd.lookup_copy(b, 0, &mut out), Lookup::Hit);
        }
        let v = wr.pick_victim();
        assert_eq!(wr.slot_of(1), Some(v));
        fill(&mut wr, v, 10, 1);
        assert_eq!(rd.lookup_copy(1, 0, &mut out), Lookup::Miss);
        assert_eq!(rd.lookup_copy(10, 0, &mut out), Lookup::Hit);
        // 방금 채운 10 은 "최근" — 다음 쫓아낼 칸은 10 이 아니다
        let v2 = wr.pick_victim();
        assert_ne!(wr.slot_of(10), Some(v2));
    }

    #[test]
    fn retry_while_filling() {
        let m = M::new();
        let (mut wr, mut rd) = m.open().unwrap();
        fill(&mut wr, 0, 5, 1);
        let mut out = [0u8; 512];
        let mut f = wr.begin_fill(0, 5); // 같은 칸 재채움 중
        f.write(0, &[1, 2, 3]);
        assert_eq!(rd.lookup_copy(5, 0, &mut out), Lookup::Retry);
        assert_eq!(rd.lookup_copy_retry(5, 0, &mut out, 3), Lookup::Retry);
        f.commit();
        assert_eq!(rd.lookup_copy(5, 0, &mut out), Lookup::Hit);
    }

    #[test]
    fn stress_no_torn_reads() {
        const BLOCKS: u64 = 12; // 칸(4) 보다 많아 쫓아냄이 계속 일어난다
        let m = M::new();
        let (mut wr, mut rd) = m.open().unwrap();
        let reads: u64 = if cfg!(miri) { 300 } else { 1_000_000 };
        let stop = AtomicBool::new(false);
        let (fills, stats) = std::thread::scope(|sc| {
            let stop = &stop;
            let w = sc.spawn(move || {
                let (mut seed, mut fills) = (0x9E37_79B9_7F4A_7C15u64, 0u64);
                let mut ver = [0u32; BLOCKS as usize];
                while !stop.load(Ordering::Relaxed) {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    let b = seed % BLOCKS;
                    if seed >> 60 == 0 {
                        wr.invalidate(b);
                        continue;
                    }
                    ver[b as usize] += 1;
                    let slot = wr.slot_of(b).unwrap_or_else(|| wr.pick_victim());
                    let mut f = wr.begin_fill(slot, b);
                    for w in 0..W {
                        let bytes: [u8; 8] = core::array::from_fn(|k| pat(b, ver[b as usize], w * 8 + k));
                        f.write(w * 8, &bytes);
                        if (seed >> 40) % 64 == 0 && w % 32 == 0 {
                            std::thread::yield_now(); // 고치는 창을 넓힌다
                        }
                    }
                    f.commit();
                    fills += 1;
                }
                fills
            });
            let r = sc.spawn(move || {
                let (mut seed, mut last) = (0xD1B5_4A32_D192_ED03u64, [0u32; BLOCKS as usize]);
                let (mut hit, mut miss, mut retry) = (0u64, 0u64, 0u64);
                let mut out = [0u8; 512];
                for _ in 0..reads {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    let b = seed % BLOCKS;
                    // 절반은 섹터 단위, 절반은 임의 위치(안 맞는 위치)
                    let off = if seed >> 63 == 0 { ((seed >> 20) as usize % (BLK / 512)) * 512 } else { (seed >> 20) as usize % (BLK - 512) };
                    match rd.lookup_copy(b, off, &mut out) {
                        Lookup::Hit => {
                            let v = check(b, off, &out);
                            // 쓰는 쪽은 블록마다 버전을 늘리기만 한다 → 한 읽는 쪽이 본 버전은 줄지 않는다(무효화 뒤 재채움 포함)
                            assert!(v >= last[b as usize], "version went back: {v} < {}", last[b as usize]);
                            last[b as usize] = v;
                            hit += 1;
                        }
                        Lookup::Miss => miss += 1,
                        Lookup::Retry => retry += 1,
                    }
                }
                stop.store(true, Ordering::Relaxed);
                (hit, miss, retry)
            });
            let st = r.join().unwrap();
            (w.join().unwrap(), st)
        });
        std::eprintln!("mirror stress: reads={reads} hit={} miss={} retry={} writer_fills={fills}", stats.0, stats.1, stats.2);
        assert!(cfg!(miri) || (stats.0 > 0 && fills > 0)); // Miri 의 스케줄은 한쪽을 굶길 수 있다
    }

    #[test]
    fn overlay_precedence_and_ack() {
        const SPB: u64 = (BLK / 512) as u64; // 블록당 섹터 4
        let m = M::new();
        let (mut wr, mut rd) = m.open().unwrap();
        fill(&mut wr, 0, 3, 1); // 블록 3 = LBA 12..16, 거울은 옛 버전(1)
        let mut ov = WriteOverlay::<2>::new();
        let mut out = [0u8; SECTOR];
        let mut sec = [0u8; SECTOR];

        assert_eq!(read_sector(&ov, &mut rd, 13, SPB, &mut out), Lookup::Hit);
        assert_eq!(check(3, 512, &out), 1);

        sec.fill(0xAB);
        ov.put(13, &sec).unwrap();
        assert_eq!(read_sector(&ov, &mut rd, 13, SPB, &mut out), Lookup::Hit);
        assert_eq!(out, sec); // 덮개가 거울보다 먼저
        assert_eq!(read_sector(&ov, &mut rd, 14, SPB, &mut out), Lookup::Hit);
        assert_eq!(check(3, 1024, &out), 1); // 이웃 섹터는 거울에서
        assert_eq!(read_sector(&ov, &mut rd, 40, SPB, &mut out), Lookup::Miss); // 둘 다 없음

        // 보낸 뒤에도 ack 전까지는 덮개가 답한다
        let mut sent = std::vec::Vec::new();
        assert_eq!(ov.drain_to_ring(|l, v, d| { sent.push((l, v, d[0])); true }), 1);
        assert_eq!(sent.len(), 1);
        assert_eq!(ov.drain_to_ring(|_, _, _| true), 0); // 이미 Sent
        assert_eq!(ov.get(13).unwrap()[0], 0xAB);
        // 보낸 뒤 같은 LBA 를 또 쓰면 옛 ack 는 새 항목을 못 지운다
        sec.fill(0xCD);
        ov.put(13, &sec).unwrap();
        assert!(!ov.ack(13, sent[0].1));
        assert_eq!(ov.get(13).unwrap()[0], 0xCD);
        // 새로 보내고 그 ack 로 비움 — 서버가 거울을 맞춘 뒤라 거울에서 새 내용이 나와야 한다
        let mut v2 = 0;
        ov.drain_to_ring(|_, v, _| { v2 = v; true });
        fill(&mut wr, 0, 3, 2); // (서버가 거울을 새로 채움)
        assert!(ov.ack(13, v2));
        assert_eq!(ov.pending(), 0);
        assert_eq!(read_sector(&ov, &mut rd, 13, SPB, &mut out), Lookup::Hit);
        assert_eq!(check(3, 512, &out), 2);

        // 가득 참 / 링이 막히면 Dirty 유지 / requeue
        ov.put(1, &sec).unwrap();
        ov.put(2, &sec).unwrap();
        assert_eq!(ov.put(3, &sec), Err(Full));
        assert!(ov.put(2, &sec).is_ok()); // 같은 LBA 는 덮어씀
        assert_eq!(ov.drain_to_ring(|_, _, _| false), 0);
        let mut vs = std::vec::Vec::new();
        assert_eq!(ov.drain_to_ring(|l, v, _| { vs.push((l, v)); true }), 2);
        ov.requeue(vs[0].0, vs[0].1);
        assert_eq!(ov.drain_to_ring(|_, _, _| true), 1);
    }
}
