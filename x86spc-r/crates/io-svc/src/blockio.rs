// made in Kim.T.W. 수정일 : 2026-11-26
//! 저장장치 개편 R2·R3: **쓰기 링 + 인접 섹터 합치기**, **미리 읽기 + 읽기 요청 중복 제거** (기획안 §8-15). 순수 논리 — 장치는 [`BlockDev`] 뿐.
//!
//! ```text
//!  메인 (BlockClient, 기다리지 않음)                         예약 코어 (BlockServer)
//!  read_sector ── 덮개 → 거울(MirrorReader) ── Miss ─ RdReq ─▶ 블록 읽기 → begin_fill/commit (+ 미리 읽기)
//!  write_sector ─ WriteOverlay.put
//!  service ────── drain_to_ring ── WrEnt(lba,ver,512B) ─────▶ 모아서 LBA 순 정렬 → 인접 합쳐 1회 쓰기
//!                 ◀──────────── Ack(종류,상태,lba,ver) ─────── 거울 갱신 **뒤에** ack
//! ```
//!
//! # 순서 규칙(정합성의 근거)
//! 1. **거울 갱신 → ack**: 서버는 장치 쓰기가 끝나면 그 블록이 거울에 있을 때 제자리 갱신(`begin_fill` 같은 칸 → 해당 섹터만 쓰고 `commit`)한 *다음*
//!    ack 를 보낸다. 메인은 ack 를 받아야 덮개 항목을 비우므로, 덮개가 비는 순간 거울은 이미 새 내용(또는 그 블록이 거울에 없어 다음 채움이
//!    장치에서 새 내용을 읽음)이다. 즉 "덮개 → 거울" 읽기 경로에 옛 값이 보일 틈이 없다.
//! 2. 서버는 한 스레드(한 코어)라 쓰기 처리와 블록 채움이 겹치지 않는다. 채움이 옛 장치 내용을 읽어 온 뒤에 도착한 쓰기는 거울을 제자리 갱신하고,
//!    채움보다 먼저 처리된 쓰기는 장치에 이미 있다 → **밀린 쓰기를 먼저 반영하는 별도 장부가 필요 없다**(`step` 은 쓰기를 먼저 처리하기도 한다).
//! 3. 쓰기 실패: 서버가 [`RETRIES`] 번 다시 해 본 뒤 오류 ack. 메인은 `sticky_error` 를 걸고 항목을 `requeue`(덮개에 남아 읽기는 계속 새 값) —
//!    잠시 쉬었다가([`ERR_HOLD`] 프레임) 다시 보낸다. **데이터는 ack 전에는 덮개에서 안 빠진다.**
//! 4. 미리 읽기는 지금 읽는 블록과 방금 미리 읽은 블록을 **보호 목록**에 넣고 `pick_victim` 이 그 칸을 고르면 다시 고른다(못 찾으면 미리 읽기 포기).
//! 5. 같은 LBA 가 한 묶음에 여러 번(여러 버전) 있으면 가장 나중 것이 이긴다. 옛 버전의 ack 는 메인이 버전이 달라 무시한다.
//! 6. 서버는 ack 링의 빈 자리가 있을 때만 요청을 꺼낸다 → ack 를 쌓아 둘 곳이 필요 없고 ack 가 넘치지 않는다(메인이 `service` 를 안 부르면 서버가 멈출 뿐).

use crate::mirror::{EMPTY, Lookup, Mirror, MirrorReader, MirrorWriter, SECTOR, WriteOverlay};
use rt_sched::ring::{Consumer, Producer, SpscRing};

/// 장치 오류 재시도 횟수(첫 시도 뒤 추가 시도).
pub const RETRIES: u32 = 3;
/// 미리 읽을 블록 수(순차로 보일 때).
pub const PREFETCH: u64 = 2;
/// 쓰기 실패 ack 뒤 메인이 다시 보내기 전에 쉬는 `service` 호출 수.
pub const ERR_HOLD: u32 = 16;
/// 메인 쪽에서 동시에 걸어 둘 수 있는 블록 읽기 요청 수(중복 제거용).
pub const INFLIGHT: usize = 8;
const FAILED_MAX: usize = 4;

/// 상태 코드(0 = 성공). 장치가 돌려준 0 아닌 코드는 그대로 전달된다.
pub mod code {
    pub const OK: u8 = 0;
    pub const IO: u8 = 1;
    /// 장치 크기를 넘는 위치
    pub const RANGE: u8 = 0xF0;
    /// 거울에 넣을 칸을 못 구함
    pub const NO_SLOT: u8 = 0xF1;
    /// 쓰기가 허락되지 않은 이미지(`FileDev` 가 막음)
    pub const WRITE_DENIED: u8 = 0xF2;
    /// 볼륨을 빌려 오지 못함(IO 코어가 볼륨을 안 쥐고 있는 때)
    pub const NO_VOLUME: u8 = 0xF3;
    /// 파일이 열 때 알려 준 크기보다 작다(바뀌었거나 잘못 알려 줌)
    pub const BAD_SIZE: u8 = 0xF4;
    /// 이미지 파일이 없거나 파일이 아님
    pub const NOT_FOUND: u8 = 0xF5;
}

/// 예약 코어가 다루는 장치. 위치는 **바이트** 단위.
pub trait BlockDev {
    fn read(&mut self, offset: u64, out: &mut [u8]) -> Result<(), u8>;
    fn write(&mut self, offset: u64, data: &[u8]) -> Result<(), u8>;
    fn flush(&mut self) -> Result<(), u8>;
}

/// 쓰기 링 항목(메인 → 서버).
#[derive(Clone, Copy)]
pub struct WrEnt {
    pub lba: u64,
    pub ver: u32,
    pub data: [u8; SECTOR],
}

impl WrEnt {
    const EMPTY: Self = Self { lba: 0, ver: 0, data: [0; SECTOR] };
}

/// 블록 읽기 요청(메인 → 서버).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RdReq {
    pub block: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AckKind {
    /// 쓰기 하나(`lba`, `ver`)의 결과
    Write,
    /// 블록 읽기 요청(`lba` = 블록 번호)의 결과 — 채워졌거나 실패
    ReadDone,
    /// 장치 flush 끝(`ver` = 그때까지 보낸 쓰기 ack 수)
    Flushed,
}

/// 완료(서버 → 메인).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ack {
    pub kind: AckKind,
    pub status: u8,
    pub lba: u64,
    pub ver: u32,
}

/// `read_sector` 결과.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadResult {
    Ready,
    /// 서버가 가져오는 중(요청은 이미 걸려 있음) — 다음 프레임에 다시
    Pending,
    /// 장치 밖의 위치
    Range,
    /// 블록 읽기가 영구 실패(한 번 알린 뒤 다시 읽으면 재요청)
    Error(u8),
}

/// `write_sector` 결과.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteResult {
    Ok,
    /// 덮개가 가득 참 → 껍데기는 BSY
    Full,
    Range,
}

/// flush 진행 상태.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlushState {
    /// 밀린 쓰기 없음, 장치 flush 도 끝남
    Clean,
    /// 아직 진행 중(덮개에 남은 수)
    Busy(usize),
    /// 영구 쓰기/flush 실패가 걸려 있음(`sticky_error`)
    Failed(u8),
}

/// `BlockServer::step` 결과.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Did,
    Idle,
}

/// 둘이 공유하는 정적 몸체: 거울 + 링 셋. `N` 칸 × 블록 `8W` 바이트, 링 길이 `QW`(쓰기)·`QR`(읽기 요청)·`QA`(ack).
pub struct BlockShared<const N: usize, const W: usize, const QW: usize, const QR: usize, const QA: usize> {
    mirror: Mirror<N, W>,
    wr: SpscRing<WrEnt, QW>,
    rd: SpscRing<RdReq, QR>,
    ack: SpscRing<Ack, QA>,
}

impl<const N: usize, const W: usize, const QW: usize, const QR: usize, const QA: usize> Default for BlockShared<N, W, QW, QR, QA> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize, const W: usize, const QW: usize, const QR: usize, const QA: usize> BlockShared<N, W, QW, QR, QA> {
    pub const fn new() -> Self {
        Self { mirror: Mirror::new(), wr: SpscRing::new(), rd: SpscRing::new(), ack: SpscRing::new() }
    }

    /// 메인 손잡이(덮개 `M` 칸)와 서버(묶음 `S` 섹터, `S*512 >= 블록`)를 나눠 준다. 이미 나눴으면 `None`.
    #[allow(clippy::type_complexity)]
    pub fn open<D: BlockDev, const M: usize, const S: usize>(
        &self,
        dev: D,
        dev_sectors: u64,
    ) -> Option<(BlockClient<'_, M, N, W, QW, QR, QA>, BlockServer<'_, D, N, W, QW, QR, QA, S>)> {
        assert!(Mirror::<N, W>::BLOCK.is_multiple_of(SECTOR) && S * SECTOR >= Mirror::<N, W>::BLOCK && S > 0 && M > 0);
        let (mw, mr) = self.mirror.open()?;
        let (wp, wc) = self.wr.split()?;
        let (rp, rc) = self.rd.split()?;
        let (ap, ac) = self.ack.split()?;
        let client = BlockClient {
            rd: mr,
            ov: WriteOverlay::new(),
            wr: wp,
            rreq: rp,
            ack: ac,
            dev_sectors,
            inflight: [EMPTY; INFLIGHT],
            failed: [(EMPTY, 0); FAILED_MAX],
            sticky: code::OK,
            hold: 0,
            acked: 0,
            flushed: 0,
            stats: ClientStats::default(),
        };
        let server = BlockServer {
            dev,
            dev_sectors,
            mw,
            wr: wc,
            rd: rc,
            ack: ap,
            stage: [WrEnt::EMPTY; S],
            order: [0; S],
            run: [[0; SECTOR]; S],
            wcount: 0,
            need_flush: false,
            last_req: None,
            stream_end: 0,
            stats: ServerStats::default(),
        };
        Some((client, server))
    }
}

/// 메인 쪽 통계(시험·진단용).
#[derive(Clone, Copy, Default, Debug)]
pub struct ClientStats {
    pub read_reqs: u32,
    pub write_ents: u32,
}

/// 서버 쪽 통계(시험·진단용).
#[derive(Clone, Copy, Default, Debug)]
pub struct ServerStats {
    pub dev_reads: u32,
    pub dev_writes: u32,
    pub retries: u32,
    pub prefetched: u32,
    pub flushes: u32,
}

// ---------------------------------------------------------------------------------------------------------------------
// 메인

/// 메인 손잡이: 기다리지 않는다. 덮개 `M` 칸.
pub struct BlockClient<'a, const M: usize, const N: usize, const W: usize, const QW: usize, const QR: usize, const QA: usize> {
    rd: MirrorReader<'a, N, W>,
    ov: WriteOverlay<M>,
    wr: Producer<'a, WrEnt, QW>,
    rreq: Producer<'a, RdReq, QR>,
    ack: Consumer<'a, Ack, QA>,
    dev_sectors: u64,
    /// 걸어 둔(아직 ReadDone 이 안 온) 블록 요청
    inflight: [u64; INFLIGHT],
    /// 영구 실패한 블록 읽기: (블록, 상태). 다음 읽기가 한 번 알리고 지운다.
    failed: [(u64, u8); FAILED_MAX],
    sticky: u8,
    hold: u32,
    /// 받은 성공 쓰기 ack 수 / 서버가 flush 했다고 알린 수(같으면 장치 flush 까지 끝)
    acked: u32,
    flushed: u32,
    pub stats: ClientStats,
}

impl<const M: usize, const N: usize, const W: usize, const QW: usize, const QR: usize, const QA: usize> BlockClient<'_, M, N, W, QW, QR, QA> {
    const SPB: u64 = (Mirror::<N, W>::BLOCK / SECTOR) as u64;

    /// 섹터 읽기: 덮개 → 거울. 없으면 블록 읽기를 요청(이미 걸려 있으면 다시 안 보냄)하고 `Pending`.
    pub fn read_sector(&mut self, lba: u64, out: &mut [u8; SECTOR]) -> ReadResult {
        if lba >= self.dev_sectors {
            return ReadResult::Range;
        }
        if let Some(d) = self.ov.get(lba) {
            *out = *d;
            return ReadResult::Ready;
        }
        let block = lba / Self::SPB;
        match self.rd.lookup_copy_retry(block, (lba % Self::SPB) as usize * SECTOR, out, 4) {
            Lookup::Hit => ReadResult::Ready,
            Lookup::Retry => ReadResult::Pending,
            Lookup::Miss => {
                if let Some(i) = self.failed.iter().position(|f| f.0 == block) {
                    let st = self.failed[i].1;
                    self.failed[i] = (EMPTY, 0);
                    return ReadResult::Error(st);
                }
                self.request(block);
                ReadResult::Pending
            }
        }
    }

    fn request(&mut self, block: u64) {
        if self.inflight.contains(&block) {
            return; // 이미 걸려 있고 아직 안 채워짐
        }
        let Some(i) = self.inflight.iter().position(|&b| b == EMPTY) else { return };
        if self.rreq.push(RdReq { block }).is_ok() {
            self.inflight[i] = block;
            self.stats.read_reqs += 1;
        }
    }

    /// 섹터 쓰기: 덮개에 둔다(읽기는 바로 새 값). 가득 차면 `Full`.
    pub fn write_sector(&mut self, lba: u64, data: &[u8; SECTOR]) -> WriteResult {
        if lba >= self.dev_sectors {
            return WriteResult::Range;
        }
        match self.ov.put(lba, data) {
            Ok(()) => WriteResult::Ok,
            Err(_) => WriteResult::Full,
        }
    }

    /// 프레임마다: ack 처리(덮개 비우기/`requeue`) → 덮개를 쓰기 링에 싣기. 한 번에 하는 일은 링 길이로 유계.
    pub fn service(&mut self) {
        for _ in 0..(2 * QA + 8) {
            let Some(a) = self.ack.pop() else { break };
            match a.kind {
                AckKind::Write => {
                    if a.status == code::OK {
                        self.ov.ack(a.lba, a.ver);
                        self.acked = self.acked.wrapping_add(1);
                    } else {
                        self.sticky = a.status;
                        self.ov.requeue(a.lba, a.ver);
                        self.hold = ERR_HOLD;
                    }
                }
                AckKind::ReadDone => {
                    if let Some(i) = self.inflight.iter().position(|&b| b == a.lba) {
                        self.inflight[i] = EMPTY;
                    }
                    if a.status != code::OK {
                        let i = self.failed.iter().position(|f| f.0 == EMPTY).unwrap_or(0);
                        self.failed[i] = (a.lba, a.status);
                    }
                }
                AckKind::Flushed => {
                    self.flushed = a.ver;
                    if a.status != code::OK {
                        self.sticky = a.status;
                    }
                }
            }
        }
        if self.hold > 0 {
            self.hold -= 1;
            return;
        }
        let wr = &self.wr;
        let n = self.ov.drain_to_ring(|lba, ver, data| wr.push(WrEnt { lba, ver, data: *data }).is_ok());
        self.stats.write_ents += n as u32;
    }

    /// 아직 ack 못 받은 섹터 수.
    pub fn pending_writes(&self) -> usize {
        self.ov.pending()
    }

    /// 쓰기를 모두 끝냈는가(껍데기가 `Clean` 이 될 때까지 시간 제한으로 기다린다).
    pub fn flush_state(&self) -> FlushState {
        if self.sticky != code::OK {
            return FlushState::Failed(self.sticky);
        }
        let p = self.ov.pending();
        if p == 0 && self.acked == self.flushed { FlushState::Clean } else { FlushState::Busy(p) }
    }

    /// 영구 쓰기 오류(걸린 적이 있으면 상태 코드). 데이터는 덮개에 남아 있고 계속 재시도된다.
    pub fn sticky_error(&self) -> Option<u8> {
        (self.sticky != code::OK).then_some(self.sticky)
    }

    /// 사용자가 오류를 확인했다(장치를 고친 뒤 등).
    pub fn clear_sticky(&mut self) {
        self.sticky = code::OK;
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// 서버

/// 예약 코어 쪽. `S` = 한 번에 모아 처리할 섹터 수(= 합치기 최대 길이, 블록 하나 이상).
pub struct BlockServer<'a, D, const N: usize, const W: usize, const QW: usize, const QR: usize, const QA: usize, const S: usize> {
    dev: D,
    dev_sectors: u64,
    mw: MirrorWriter<'a, N, W>,
    wr: Consumer<'a, WrEnt, QW>,
    rd: Consumer<'a, RdReq, QR>,
    ack: Producer<'a, Ack, QA>,
    stage: [WrEnt; S],
    /// `stage` 인덱스를 (lba, 도착 순) 으로 정렬한 것
    order: [usize; S],
    /// 합친 쓰기 묶음 / 블록 읽기 임시 버퍼(둘이 동시에 쓰이지 않는다)
    run: [[u8; SECTOR]; S],
    wcount: u32,
    need_flush: bool,
    last_req: Option<u64>,
    /// 지금 순차 흐름에서 가져온 가장 큰 블록 번호
    stream_end: u64,
    pub stats: ServerStats,
}

impl<D: BlockDev, const N: usize, const W: usize, const QW: usize, const QR: usize, const QA: usize, const S: usize>
    BlockServer<'_, D, N, W, QW, QR, QA, S>
{
    const BLOCK: usize = Mirror::<N, W>::BLOCK;
    const SPB: u64 = (Mirror::<N, W>::BLOCK / SECTOR) as u64;

    /// 장치 손잡이(시험·진단).
    pub fn dev_mut(&mut self) -> &mut D {
        &mut self.dev
    }

    /// 한 걸음: 쓰기 묶음 하나(≤ `S` 섹터) + 읽기 요청 하나(+ 미리 읽기) 를 하고, 둘 다 없으면 장치 flush. 한 일이 없으면 `Idle`.
    pub fn step(&mut self) -> Step {
        let mut did = self.do_writes();
        did |= self.do_read();
        if !did && self.need_flush && self.ack.free() >= 1 {
            self.do_flush();
            did = true;
        }
        if did { Step::Did } else { Step::Idle }
    }

    fn send(&self, kind: AckKind, status: u8, lba: u64, ver: u32) {
        let r = self.ack.push(Ack { kind, status, lba, ver });
        debug_assert!(r.is_ok(), "ack ring overflow");
    }

    fn do_writes(&mut self) -> bool {
        let mut n = 0;
        while n < S && self.ack.free() > n {
            match self.wr.pop() {
                Some(e) => {
                    self.stage[n] = e;
                    n += 1;
                }
                None => break,
            }
        }
        if n == 0 {
            return false;
        }
        // 범위 밖은 바로 오류, 나머지는 (lba, 도착 순) 삽입 정렬
        let mut m = 0;
        for i in 0..n {
            let (lba, ver) = (self.stage[i].lba, self.stage[i].ver);
            if lba >= self.dev_sectors {
                self.send(AckKind::Write, code::RANGE, lba, ver);
                continue;
            }
            let mut j = m;
            while j > 0 && self.stage[self.order[j - 1]].lba > lba {
                self.order[j] = self.order[j - 1];
                j -= 1;
            }
            self.order[j] = i;
            m += 1;
        }
        let mut i = 0;
        while i < m {
            let start = self.stage[self.order[i]].lba;
            let (mut cnt, mut prev, mut k) = (0usize, start, i);
            while k < m {
                let idx = self.order[k];
                let lba = self.stage[idx].lba;
                if k == i {
                    cnt = 1;
                } else if lba == prev + 1 {
                    cnt += 1;
                } else if lba != prev {
                    break; // 이어지지 않음
                } // lba == prev: 같은 LBA 의 더 새 버전이 덮어쓴다
                self.run[cnt - 1] = self.stage[idx].data;
                prev = lba;
                k += 1;
            }
            let res = self.dev_write(start * SECTOR as u64, cnt * SECTOR);
            if res.is_ok() {
                self.update_mirror(start, cnt); // ← ack 보다 먼저
                self.need_flush = true;
            }
            for t in i..k {
                let e = &self.stage[self.order[t]];
                match res {
                    Ok(()) => {
                        self.wcount = self.wcount.wrapping_add(1);
                        self.send(AckKind::Write, code::OK, e.lba, e.ver);
                    }
                    Err(st) => self.send(AckKind::Write, st, e.lba, e.ver),
                }
            }
            i = k;
        }
        true
    }

    fn dev_write(&mut self, off: u64, len: usize) -> Result<(), u8> {
        let mut last = code::IO;
        for _ in 0..=RETRIES {
            match self.dev.write(off, &self.run.as_flattened()[..len]) {
                Ok(()) => {
                    self.stats.dev_writes += 1;
                    return Ok(());
                }
                Err(e) => {
                    last = e.max(1);
                    self.stats.retries += 1;
                }
            }
        }
        Err(last)
    }

    /// `run` 의 처음 `cnt` 섹터(lba `start..`)를 거울에 있는 블록에만 제자리 반영한다. 거울에 없는 블록은 건드리지 않는다
    /// (다음 채움이 장치에서 새 내용을 읽는다).
    fn update_mirror(&mut self, start: u64, cnt: usize) {
        let mut s = 0;
        while s < cnt {
            let lba = start + s as u64;
            let (block, in_blk) = (lba / Self::SPB, (lba % Self::SPB) as usize);
            let n = (Self::SPB as usize - in_blk).min(cnt - s);
            if let Some(slot) = self.mw.slot_of(block) {
                let mut f = self.mw.begin_fill(slot, block);
                f.write(in_blk * SECTOR, &self.run.as_flattened()[s * SECTOR..(s + n) * SECTOR]);
                f.commit();
            }
            s += n;
        }
    }

    fn dev_blocks(&self) -> u64 {
        self.dev_sectors.div_ceil(Self::SPB)
    }

    fn do_read(&mut self) -> bool {
        if self.ack.free() < 1 {
            return false;
        }
        let Some(req) = self.rd.pop() else { return false };
        let block = req.block;
        let seq = self.last_req.is_some_and(|l| block > l && block <= self.stream_end.saturating_add(1));
        self.last_req = Some(block);
        if !seq || block > self.stream_end {
            self.stream_end = block;
        }
        let res = self.ensure_block(block, &[block]);
        self.send(AckKind::ReadDone, res.err().unwrap_or(code::OK), block, 0);
        if seq && res.is_ok() {
            self.prefetch(block);
        }
        true
    }

    fn prefetch(&mut self, block: u64) {
        let mut prot = [EMPTY; 1 + PREFETCH as usize];
        prot[0] = block;
        for (k, np) in (1..=PREFETCH).zip(1usize..) {
            let nb = block + k;
            if nb >= self.dev_blocks() || (k >= 2 && N < 4) {
                break;
            }
            if self.mw.slot_of(nb).is_none() {
                if self.ensure_block(nb, &prot[..np]).is_err() {
                    break;
                }
                self.stats.prefetched += 1;
            }
            prot[np] = nb;
            self.stream_end = self.stream_end.max(nb);
        }
    }

    /// `block` 이 거울에 있게 한다(없으면 장치에서 읽어 `protect` 의 블록이 아닌 칸에 채움).
    fn ensure_block(&mut self, block: u64, protect: &[u64]) -> Result<(), u8> {
        if block >= self.dev_blocks() {
            return Err(code::RANGE);
        }
        if self.mw.slot_of(block).is_some() {
            return Ok(());
        }
        let off = block * Self::BLOCK as u64;
        let len = (self.dev_sectors * SECTOR as u64 - off).min(Self::BLOCK as u64) as usize;
        let mut last = code::IO;
        let mut ok = false;
        for _ in 0..=RETRIES {
            self.stats.dev_reads += 1;
            match self.dev.read(off, &mut self.run.as_flattened_mut()[..len]) {
                Ok(()) => {
                    ok = true;
                    break;
                }
                Err(e) => {
                    last = e.max(1);
                    self.stats.retries += 1;
                }
            }
        }
        if !ok {
            return Err(last);
        }
        self.run.as_flattened_mut()[len..Self::BLOCK].fill(0);
        // 칸은 읽은 *뒤에* 고른다(읽기 실패가 거울을 건드리지 않게)
        let mut slot = None;
        for _ in 0..N {
            let v = self.mw.pick_victim();
            if !protect.iter().any(|&p| self.mw.slot_of(p) == Some(v)) {
                slot = Some(v);
                break;
            }
        }
        let Some(slot) = slot else { return Err(code::NO_SLOT) };
        let mut f = self.mw.begin_fill(slot, block);
        f.write(0, &self.run.as_flattened()[..Self::BLOCK]);
        f.commit();
        Ok(())
    }

    fn do_flush(&mut self) {
        let mut st = code::OK;
        for _ in 0..=RETRIES {
            match self.dev.flush() {
                Ok(()) => {
                    st = code::OK;
                    break;
                }
                Err(e) => {
                    st = e.max(1);
                    self.stats.retries += 1;
                }
            }
        }
        self.stats.flushes += 1;
        self.need_flush = false;
        self.send(AckKind::Flushed, st, 0, self.wcount);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    const W: usize = 256; // 블록 2048 B = 4 섹터
    const SPB: usize = 4;

    #[derive(Default)]
    struct Inner {
        data: Vec<u8>,
        reads: u32,
        writes: u32,
        flushes: u32,
        /// 앞으로 N 번의 쓰기/읽기/flush 는 실패(일시)
        fail_w: u32,
        fail_r: u32,
        fail_f: u32,
        perm_w: bool,
        /// (r/w/f, offset, len)
        log: Vec<(char, u64, usize)>,
    }

    #[derive(Clone)]
    struct FakeDev(Arc<Mutex<Inner>>);

    impl FakeDev {
        fn new(sectors: usize) -> Self {
            // 초기 내용: 위치에서 정해지는 무늬(읽기 검증용)
            let data = (0..sectors * SECTOR).map(init_byte).collect();
            Self(Arc::new(Mutex::new(Inner { data, ..Default::default() })))
        }
        fn with<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
            f(&mut self.0.lock().unwrap())
        }
        fn snapshot(&self) -> Vec<u8> {
            self.with(|i| i.data.clone())
        }
    }

    fn init_byte(p: usize) -> u8 {
        (p as u32).wrapping_mul(2654435761).rotate_left(7) as u8 ^ (p >> 9) as u8
    }

    impl BlockDev for FakeDev {
        fn read(&mut self, offset: u64, out: &mut [u8]) -> Result<(), u8> {
            self.with(|i| {
                i.log.push(('r', offset, out.len()));
                if i.fail_r > 0 {
                    i.fail_r -= 1;
                    return Err(7);
                }
                let o = offset as usize;
                assert!(o + out.len() <= i.data.len(), "device read out of range");
                out.copy_from_slice(&i.data[o..o + out.len()]);
                i.reads += 1;
                Ok(())
            })
        }
        fn write(&mut self, offset: u64, data: &[u8]) -> Result<(), u8> {
            self.with(|i| {
                i.log.push(('w', offset, data.len()));
                if i.perm_w {
                    return Err(9);
                }
                if i.fail_w > 0 {
                    i.fail_w -= 1;
                    return Err(8);
                }
                let o = offset as usize;
                assert!(o + data.len() <= i.data.len(), "device write out of range");
                i.data[o..o + data.len()].copy_from_slice(data);
                i.writes += 1;
                Ok(())
            })
        }
        fn flush(&mut self) -> Result<(), u8> {
            self.with(|i| {
                i.log.push(('f', 0, 0));
                if i.fail_f > 0 {
                    i.fail_f -= 1;
                    return Err(6);
                }
                i.flushes += 1;
                Ok(())
            })
        }
    }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: u64) -> u64 {
            (self.next() >> 11) % n
        }
    }

    type Shared<const N: usize, const QW: usize> = BlockShared<N, W, QW, 8, 128>;
    type Cl<'a, const M: usize, const N: usize, const QW: usize> = BlockClient<'a, M, N, W, QW, 8, 128>;
    type Sv<'a, const N: usize, const QW: usize, const S: usize> = BlockServer<'a, FakeDev, N, W, QW, 8, 128, S>;

    /// 한 스레드에서 클라이언트·서버를 번갈아 돌리는 장비.
    struct Rig<'a, const M: usize, const N: usize, const QW: usize, const S: usize> {
        c: Cl<'a, M, N, QW>,
        s: Sv<'a, N, QW, S>,
        dev: FakeDev,
    }

    impl<'a, const M: usize, const N: usize, const QW: usize, const S: usize> Rig<'a, M, N, QW, S> {
        fn new(sh: &'a Shared<N, QW>, sectors: usize) -> Self {
            let dev = FakeDev::new(sectors);
            let (c, s) = sh.open::<FakeDev, M, S>(dev.clone(), sectors as u64).unwrap();
            Self { c, s, dev }
        }
        fn pump(&mut self, steps: usize) {
            self.c.service();
            for _ in 0..steps {
                self.s.step();
            }
            self.c.service();
        }
        fn settle(&mut self) {
            for _ in 0..10_000 {
                self.pump(1);
                if self.c.flush_state() == FlushState::Clean {
                    return;
                }
            }
            panic!("did not settle: {:?}", self.c.flush_state());
        }
        fn read(&mut self, lba: u64) -> [u8; SECTOR] {
            let mut out = [0u8; SECTOR];
            for _ in 0..100_000 {
                match self.c.read_sector(lba, &mut out) {
                    ReadResult::Ready => return out,
                    ReadResult::Pending => self.pump(1),
                    r => panic!("read {lba}: {r:?}"),
                }
            }
            panic!("read {lba} stuck");
        }
        fn write(&mut self, lba: u64, data: &[u8; SECTOR]) {
            for _ in 0..100_000 {
                match self.c.write_sector(lba, data) {
                    WriteResult::Ok => return,
                    WriteResult::Full => self.pump(1),
                    WriteResult::Range => panic!("range"),
                }
            }
            panic!("write stuck");
        }
    }

    fn sec(seed: u64) -> [u8; SECTOR] {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        core::array::from_fn(|_| r.next() as u8)
    }

    fn expect_init(lba: u64, got: &[u8; SECTOR]) {
        let base = lba as usize * SECTOR;
        for (i, b) in got.iter().enumerate() {
            assert_eq!(*b, init_byte(base + i), "lba {lba} byte {i}");
        }
    }

    #[test]
    fn sequential_read_and_second_pass() {
        // 디스크 8 블록 = 거울 8 칸 → 두 번째 패스는 전부 거울에서
        let sh = Shared::<8, 32>::new();
        let mut r = Rig::<8, 8, 32, 32>::new(&sh, 32);
        for lba in 0..32 {
            expect_init(lba, &r.read(lba));
        }
        let reads1 = r.dev.with(|i| i.reads);
        assert_eq!(reads1, 8, "each block read from the device exactly once");
        assert!(r.c.stats.read_reqs < 8, "read-ahead must cut demand requests: {}", r.c.stats.read_reqs);
        let reqs1 = r.c.stats.read_reqs;
        for lba in 0..32 {
            let mut out = [0u8; SECTOR];
            assert_eq!(r.c.read_sector(lba, &mut out), ReadResult::Ready, "second pass hits mirror");
            expect_init(lba, &out);
        }
        assert_eq!(r.dev.with(|i| i.reads), reads1);
        assert_eq!(r.c.stats.read_reqs, reqs1);
    }

    #[test]
    fn sequential_large_disk_readahead() {
        let blocks = if cfg!(miri) { 16 } else { 64 };
        let sh = Shared::<8, 32>::new();
        let mut r = Rig::<8, 8, 32, 32>::new(&sh, blocks * SPB);
        for lba in 0..(blocks * SPB) as u64 {
            expect_init(lba, &r.read(lba));
        }
        let (reads, reqs) = (r.dev.with(|i| i.reads), r.c.stats.read_reqs);
        assert!(reads <= blocks as u32 + 2, "reads {reads}");
        assert!(reqs * 2 <= blocks as u32 + 4, "demand requests {reqs} for {blocks} blocks");
        assert!(r.s.stats.prefetched > 0);
    }

    #[test]
    fn random_read_no_prefetch_dedup() {
        let sh = Shared::<4, 32>::new();
        let mut r = Rig::<8, 4, 32, 32>::new(&sh, 64);
        let mut out = [0u8; SECTOR];
        // 같은 블록을 서버가 돌기 전에 여러 번 읽어도 요청은 1개
        for _ in 0..10 {
            assert_eq!(r.c.read_sector(40, &mut out), ReadResult::Pending);
            assert_eq!(r.c.read_sector(41, &mut out), ReadResult::Pending);
        }
        assert_eq!(r.c.stats.read_reqs, 1);
        r.pump(2);
        assert_eq!(r.c.read_sector(40, &mut out), ReadResult::Ready);
        assert_eq!(r.s.stats.prefetched, 0, "a single request is not sequential");
        assert_eq!(r.dev.with(|i| i.reads), 1);
        // 요청이 INFLIGHT 개를 넘게 쌓여도 안전(Pending)
        for b in 0..12u64 {
            assert_eq!(r.c.read_sector((b + u64::from(b >= 10)) * 4, &mut out), ReadResult::Pending);
        }
        assert!(r.c.stats.read_reqs <= 1 + INFLIGHT as u32);
    }

    #[test]
    fn range_checks() {
        let sh = Shared::<4, 32>::new();
        let mut r = Rig::<4, 4, 32, 32>::new(&sh, 10); // 마지막 블록(8..12)은 일부만
        let mut out = [0u8; SECTOR];
        assert_eq!(r.c.read_sector(10, &mut out), ReadResult::Range);
        assert_eq!(r.c.write_sector(10, &out), WriteResult::Range);
        expect_init(9, &r.read(9)); // 부분 블록 읽기
        assert!(r.dev.with(|i| i.log.iter().all(|l| l.1 as usize + l.2 <= 10 * SECTOR)));
    }

    #[test]
    fn write_read_consistency_orderings() {
        for preload in [false, true] {
            let sh = Shared::<4, 32>::new();
            let mut r = Rig::<8, 4, 32, 32>::new(&sh, 32);
            if preload {
                expect_init(9, &r.read(9)); // 블록 2 를 거울에
            }
            let d = sec(1);
            assert_eq!(r.c.write_sector(10, &d), WriteResult::Ok);
            let mut out = [0u8; SECTOR];
            // 서버가 돌기 전
            assert_eq!(r.c.read_sector(10, &mut out), ReadResult::Ready);
            assert_eq!(out, d);
            // 링에 실린 뒤(Sent), 서버 전
            r.c.service();
            assert_eq!(r.c.read_sector(10, &mut out), ReadResult::Ready);
            assert_eq!(out, d);
            assert_eq!(r.c.pending_writes(), 1);
            // 서버가 처리했지만 메인이 ack 를 아직 안 봄: 덮개가 새 값, 그리고 거울도 이미 새 값(거울 갱신 → ack 순서)
            r.s.step();
            assert_eq!(r.c.pending_writes(), 1);
            assert_eq!(r.c.read_sector(10, &mut out), ReadResult::Ready);
            assert_eq!(out, d);
            let mut m = [0u8; SECTOR];
            let lk = r.c.rd.lookup_copy(2, 2 * SECTOR, &mut m);
            if preload {
                assert_eq!(lk, Lookup::Hit);
                assert_eq!(m, d, "mirror already new when ack is visible");
            } else {
                assert_eq!(lk, Lookup::Miss);
            }
            assert_eq!(r.dev.with(|i| i.data[10 * SECTOR..11 * SECTOR].to_vec()), d.to_vec());
            // ack 처리 뒤: 덮개 비고 거울/장치에서 같은 값
            r.c.service();
            assert_eq!(r.c.pending_writes(), 0);
            assert_eq!(r.read(10), d);
            // 같은 블록의 다른 섹터는 안 망가짐
            expect_init(9, &r.read(9));
            expect_init(11, &r.read(11));
        }
    }

    #[test]
    fn superseded_versions() {
        let sh = Shared::<4, 32>::new();
        let mut r = Rig::<8, 4, 32, 32>::new(&sh, 32);
        let (d1, d2, d3) = (sec(11), sec(12), sec(13));
        r.c.write_sector(5, &d1);
        r.c.service(); // v1 링에
        r.c.write_sector(5, &d2);
        r.c.service(); // v2 링에(둘 다 서버가 한 묶음에 받음)
        r.s.step(); // v1·v2 ack 둘 다 대기
        r.c.write_sector(5, &d3); // ack 보기 전에 또 씀(v3, Dirty)
        r.c.service(); // v1·v2 ack 를 소화 → v3 는 아직 덮개에 남아야 함 + 링에 실림
        assert_eq!(r.c.pending_writes(), 1);
        let mut out = [0u8; SECTOR];
        assert_eq!(r.c.read_sector(5, &mut out), ReadResult::Ready);
        assert_eq!(out, d3);
        r.settle();
        assert_eq!(r.c.pending_writes(), 0);
        assert_eq!(r.read(5), d3);
        assert_eq!(r.dev.with(|i| i.data[5 * SECTOR..6 * SECTOR].to_vec()), d3.to_vec());
    }

    #[test]
    fn coalescing() {
        let sh = Shared::<4, 128>::new();
        let mut r = Rig::<128, 4, 128, 128>::new(&sh, 256);
        // 128 섹터를 섞인 순서로
        let n: u64 = if cfg!(miri) { 24 } else { 128 };
        let mut order: Vec<u64> = (64..64 + n).collect();
        let mut rng = Rng(99);
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i as u64 + 1) as usize);
        }
        for &l in &order {
            assert_eq!(r.c.write_sector(l, &sec(l)), WriteResult::Ok);
        }
        r.settle();
        let w = r.dev.with(|i| i.writes);
        assert!(w <= 2, "{n} adjacent sectors took {w} device writes");
        r.dev.with(|i| {
            for l in 64..64 + n as usize {
                assert_eq!(&i.data[l * SECTOR..(l + 1) * SECTOR], &sec(l as u64)[..]);
            }
        });
        // 흩어진 섹터는 합쳐지지 않는다
        let before = r.dev.with(|i| i.writes);
        for l in [0u64, 2, 4] {
            r.c.write_sector(l, &sec(l + 500));
        }
        r.settle();
        assert_eq!(r.dev.with(|i| i.writes) - before, 3);
        // flush 는 쓰기가 끝난 뒤 한 번씩만
        assert!(r.dev.with(|i| i.flushes) >= 1);
    }

    #[test]
    fn permanent_write_failure_is_sticky_and_not_lost() {
        let sh = Shared::<4, 32>::new();
        let mut r = Rig::<8, 4, 32, 32>::new(&sh, 32);
        let before = r.dev.snapshot();
        r.dev.with(|i| i.perm_w = true);
        let d = sec(77);
        r.c.write_sector(3, &d);
        for _ in 0..200 {
            r.pump(1);
        }
        assert_eq!(r.c.sticky_error(), Some(9));
        assert_eq!(r.c.flush_state(), FlushState::Failed(9));
        assert_eq!(r.c.pending_writes(), 1, "data must stay in the overlay");
        let mut out = [0u8; SECTOR];
        assert_eq!(r.c.read_sector(3, &mut out), ReadResult::Ready);
        assert_eq!(out, d, "reads still see the new data");
        assert_eq!(r.dev.snapshot(), before);
        assert!(r.s.stats.retries >= RETRIES, "server retried before giving up");
        // 장치가 고쳐짐 → 오류 확인 후 계속하면 데이터가 들어간다
        r.dev.with(|i| i.perm_w = false);
        r.c.clear_sticky();
        r.settle();
        assert_eq!(r.c.sticky_error(), None);
        assert_eq!(r.dev.with(|i| i.data[3 * SECTOR..4 * SECTOR].to_vec()), d.to_vec());
    }

    #[test]
    fn transient_write_failure_retries() {
        let sh = Shared::<4, 32>::new();
        let mut r = Rig::<8, 4, 32, 32>::new(&sh, 32);
        r.dev.with(|i| i.fail_w = 2);
        let d = sec(5);
        r.c.write_sector(1, &d);
        r.settle();
        assert_eq!(r.c.sticky_error(), None, "server-side retries hide transient errors");
        assert_eq!(r.s.stats.retries, 2);
        assert_eq!(r.dev.with(|i| i.data[SECTOR..2 * SECTOR].to_vec()), d.to_vec());
        // 서버 재시도 횟수를 넘는 일시 오류: 메인이 requeue 로 다시 보내 결국 들어가되 오류는 걸린 채로 남는다
        r.dev.with(|i| i.fail_w = 5);
        let d2 = sec(6);
        r.c.write_sector(2, &d2);
        for _ in 0..200 {
            r.pump(1);
        }
        assert_eq!(r.c.pending_writes(), 0);
        assert!(r.c.sticky_error().is_some());
        assert_eq!(r.dev.with(|i| i.data[2 * SECTOR..3 * SECTOR].to_vec()), d2.to_vec());
        r.c.clear_sticky();
        r.settle();
    }

    #[test]
    fn read_failure_reported_then_recovers() {
        let sh = Shared::<4, 32>::new();
        let mut r = Rig::<8, 4, 32, 32>::new(&sh, 32);
        r.dev.with(|i| i.fail_r = 100);
        let mut out = [0u8; SECTOR];
        let mut got = None;
        for _ in 0..50 {
            match r.c.read_sector(20, &mut out) {
                ReadResult::Error(e) => {
                    got = Some(e);
                    break;
                }
                ReadResult::Pending => r.pump(1),
                x => panic!("{x:?}"),
            }
        }
        assert_eq!(got, Some(7));
        r.dev.with(|i| i.fail_r = 0);
        expect_init(20, &r.read(20));
    }

    #[test]
    fn flush_failure_is_reported() {
        let sh = Shared::<4, 32>::new();
        let mut r = Rig::<8, 4, 32, 32>::new(&sh, 32);
        r.dev.with(|i| i.fail_f = 100);
        r.c.write_sector(0, &sec(1));
        for _ in 0..50 {
            r.pump(1);
        }
        assert_eq!(r.c.flush_state(), FlushState::Failed(6));
        r.dev.with(|i| i.fail_f = 0);
        r.c.clear_sticky();
        r.c.write_sector(1, &sec(2));
        r.settle();
    }

    #[test]
    fn overlay_full_and_recovery() {
        let sh = Shared::<4, 32>::new();
        let mut r = Rig::<4, 4, 32, 32>::new(&sh, 64);
        for l in 0..4u64 {
            assert_eq!(r.c.write_sector(l * 8, &sec(l)), WriteResult::Ok);
        }
        assert_eq!(r.c.write_sector(40, &sec(9)), WriteResult::Full);
        // 이미 있는 LBA 덮어쓰기는 가득 차 있어도 된다
        assert_eq!(r.c.write_sector(8, &sec(100)), WriteResult::Ok);
        assert_eq!(r.c.pending_writes(), 4);
        let mut out = [0u8; SECTOR];
        assert_eq!(r.c.read_sector(8, &mut out), ReadResult::Ready);
        assert_eq!(out, sec(100));
        // ack 가 오면 회복
        r.pump(4);
        assert_eq!(r.c.pending_writes(), 0);
        assert_eq!(r.c.write_sector(40, &sec(9)), WriteResult::Ok);
        r.settle();
        assert_eq!(r.dev.with(|i| i.data[8 * SECTOR..9 * SECTOR].to_vec()), sec(100).to_vec());
        assert_eq!(r.dev.with(|i| i.data[40 * SECTOR..41 * SECTOR].to_vec()), sec(9).to_vec());
    }

    #[test]
    fn prefetch_does_not_evict_current_block() {
        // 거울 2 칸: 요청 0 → 요청 1(순차) 뒤 블록 1 과 2 가 모두 있어야 한다(미리 읽기가 막 읽은 1 을 안 쫓아냄)
        let sh = Shared::<2, 32>::new();
        let mut r = Rig::<4, 2, 32, 32>::new(&sh, 64);
        let mut out = [0u8; SECTOR];
        r.read(0);
        r.read(4);
        for _ in 0..4 {
            r.pump(1);
        }
        assert!(r.s.mw.slot_of(1).is_some(), "demand block survived");
        assert!(r.s.mw.slot_of(2).is_some(), "prefetched block present");
        assert_eq!(r.c.read_sector(8, &mut out), ReadResult::Ready);
        // 거울 4 칸: 앞 두 블록을 읽은 뒤 1,2,3 이 모두 있어야 한다
        let sh = Shared::<4, 32>::new();
        let mut r = Rig::<4, 4, 32, 32>::new(&sh, 64);
        // 낡은 블록들로 채워 둔다
        for b in [10u64, 11, 12, 13] {
            r.read(b * 4);
        }
        r.read(0);
        r.read(4);
        for _ in 0..4 {
            r.pump(1);
        }
        for b in 1..=3u64 {
            assert!(r.s.mw.slot_of(b).is_some(), "block {b} resident");
        }
    }

    #[test]
    fn write_to_resident_block_updates_mirror_not_stale() {
        let sh = Shared::<4, 32>::new();
        let mut r = Rig::<8, 4, 32, 32>::new(&sh, 32);
        r.read(0);
        r.read(4); // 블록 0·1 거울에
        let d = sec(3);
        r.write(2, &d);
        r.settle();
        let mut out = [0u8; SECTOR];
        assert_eq!(r.c.read_sector(2, &mut out), ReadResult::Ready);
        assert_eq!(out, d);
        let reads = r.dev.with(|i| i.reads);
        r.read(2);
        assert_eq!(r.dev.with(|i| i.reads), reads, "served from the updated mirror");
        expect_init(3, &r.read(3));
    }

    // ---- 모델 기반 무작위 ----------------------------------------------------------------------------------------

    fn iters(n: usize) -> usize {
        if cfg!(miri) { n / 40 } else { n }
    }

    fn model_run(seed: u64, ops: usize, sectors: usize) {
        let sh = Shared::<3, 8>::new();
        let mut r = Rig::<6, 3, 8, 16>::new(&sh, sectors);
        let mut model = r.dev.snapshot();
        let mut rng = Rng(seed | 1);
        for op in 0..ops {
            match rng.below(100) {
                0..=44 => {
                    let lba = rng.below(sectors as u64);
                    let got = r.read(lba);
                    assert_eq!(&got[..], &model[lba as usize * SECTOR..(lba as usize + 1) * SECTOR], "seed {seed} op {op} lba {lba}");
                }
                45..=84 => {
                    let lba = if rng.below(3) == 0 { rng.below(sectors as u64) } else { rng.below(8) + (op as u64 / 7) % (sectors as u64 - 8) };
                    let d = sec(rng.next());
                    r.write(lba, &d);
                    model[lba as usize * SECTOR..(lba as usize + 1) * SECTOR].copy_from_slice(&d);
                }
                85..=89 => {
                    r.settle();
                    assert!(r.dev.snapshot() == model, "seed {seed} op {op}: device != model after flush");
                }
                90..=92 => {
                    // 일시 장애 주입(서버 재시도 안에서 해결되는 크기)
                    r.dev.with(|i| {
                        i.fail_w = rng.below(3) as u32;
                        i.fail_r = rng.below(3) as u32;
                    });
                }
                _ => {}
            }
            // 서버를 무작위 횟수 돌림
            let k = rng.below(4) as usize;
            if rng.below(2) == 0 {
                r.c.service();
            }
            for _ in 0..k {
                r.s.step();
            }
        }
        r.dev.with(|i| (i.fail_w, i.fail_r) = (0, 0));
        r.settle();
        assert!(r.dev.snapshot() == model, "seed {seed}: final device != model");
        assert_eq!(r.c.sticky_error(), None);
    }

    #[test]
    fn model_random_single_thread() {
        let seeds = if cfg!(miri) { 2 } else { 12 };
        for seed in 1..=seeds {
            model_run(seed, iters(4000), 48);
        }
    }

    #[test]
    fn model_random_two_threads() {
        let seeds = if cfg!(miri) { 1 } else { 4 };
        for seed in 1..=seeds {
            let sectors = 48usize;
            let sh = Shared::<3, 8>::new();
            let dev = FakeDev::new(sectors);
            let (mut c, mut s) = sh.open::<FakeDev, 6, 16>(dev.clone(), sectors as u64).unwrap();
            let mut model = dev.snapshot();
            let stop = AtomicBool::new(false);
            std::thread::scope(|sc| {
                sc.spawn(|| {
                    while !stop.load(Ordering::Acquire) {
                        if s.step() == Step::Idle {
                            std::thread::yield_now();
                        }
                    }
                });
                let mut rng = Rng((seed * 7919) | 1);
                let spin = |c: &mut Cl<'_, 6, 3, 8>| {
                    c.service();
                    std::thread::yield_now();
                };
                for op in 0..iters(6000) {
                    match rng.below(100) {
                        0..=49 => {
                            let lba = rng.below(sectors as u64);
                            let mut out = [0u8; SECTOR];
                            let mut n = 0u64;
                            loop {
                                match c.read_sector(lba, &mut out) {
                                    ReadResult::Ready => break,
                                    ReadResult::Pending => spin(&mut c),
                                    x => panic!("{x:?}"),
                                }
                                n += 1;
                                assert!(n < 50_000_000, "read stuck");
                            }
                            assert_eq!(&out[..], &model[lba as usize * SECTOR..(lba as usize + 1) * SECTOR], "seed {seed} op {op} lba {lba}");
                        }
                        50..=89 => {
                            let lba = rng.below(sectors as u64);
                            let d = sec(rng.next());
                            let mut n = 0u64;
                            while c.write_sector(lba, &d) == WriteResult::Full {
                                spin(&mut c);
                                n += 1;
                                assert!(n < 50_000_000, "write stuck");
                            }
                            model[lba as usize * SECTOR..(lba as usize + 1) * SECTOR].copy_from_slice(&d);
                        }
                        90..=94 => {
                            let mut n = 0u64;
                            while c.flush_state() != FlushState::Clean {
                                spin(&mut c);
                                n += 1;
                                assert!(n < 50_000_000, "flush stuck");
                            }
                            assert!(dev.snapshot() == model, "seed {seed} op {op}: device != model after flush");
                        }
                        _ => c.service(),
                    }
                }
                let mut n = 0u64;
                while c.flush_state() != FlushState::Clean {
                    spin(&mut c);
                    n += 1;
                    assert!(n < 50_000_000, "final flush stuck");
                }
                stop.store(true, Ordering::Release);
            });
            assert!(dev.snapshot() == model, "seed {seed}: final device != model");
            assert_eq!(c.sticky_error(), None);
        }
    }
}
