// made in Kim.T.W. 수정일 : 2026-12-19
//! 등시성(isochronous) 전송 계산 — 하드웨어를 만지지 않는다(xHCI 1.2 §4.10.3·§4.11.2.3~5·§4.14.2.1.4·§6.4.1.3).
//!
//! - [`tbc_tlbpc`]·[`frame_window`]·[`ist_frames`]·[`esit_us`]: TD 칸 값 계산
//! - [`Pacer`]: ESIT 마다 보낼 프레임 수(분수 누적 — 44.1 kHz 는 44·44·…·45, 피드백 끝점 값으로 고침)
//! - [`Pcm`]·[`Resampler`]: 셸 링(48 kHz·16비트·스테레오 i16) → 장치 형식(채널 수·subslot·표본율)
//! - [`OutStream`]: 등시성 OUT 링 — TD 채우기, 완료·놓침(Missed Service)·비움(Ring Underrun) 처리, 재생 위치
//! - [`InStream`]: 등시성 IN 링(피드백 끝점 읽기)
//!
//! 링 메모리는 [`TrbWrite`], 패킷 버퍼는 [`PacketBufs`] 로만 만지므로 PC 에서 가짜 컨트롤러로 시험한다.
//! TD 는 늘 TRB 하나(Isoch TRB, 체인 없음): 패킷 버퍼가 64 KiB 경계를 넘지 않게 놓는 것은 버퍼를 만드는 쪽 몫([`fits_64k`]).

use crate::ring::{ProducerRing, TrbWrite};
use crate::trb::{Trb, code, ctl};

/// 한 링에 올려 두는 TD 수 상한(링 256칸 안)
pub const MAX_TDS: usize = 128;
/// 한 ESIT 패킷(들)의 최대 바이트 — 고속 고대역(3 × 1024)까지
pub const MAX_PAYLOAD: usize = 3072;
/// 셸 링의 표본율(Hz)
pub const SRC_RATE: u32 = 48_000;

/// 끝점 문맥 Interval → ESIT 길이(µs) = 125 µs × 2^Interval (§6.2.3.6).
pub fn esit_us(interval: u8) -> u32 {
    125u32 << interval.min(18)
}

/// TD 패킷 수(TDPC)로 TBC·TLBPC 를 만든다(§4.11.2.3): TBC = ROUNDUP(TDPC / (MaxBurst+1)) − 1,
/// 나머지 = TDPC mod (MaxBurst+1), TLBPC = 나머지가 0 이면 MaxBurst, 아니면 나머지 − 1. 길이 0 인 TD 도 패킷 하나(0바이트 패킷).
pub fn tbc_tlbpc(packets: u32, max_burst: u8) -> (u8, u8) {
    let b = u32::from(max_burst) + 1;
    let p = packets.max(1);
    let tbc = p.div_ceil(b) - 1;
    let res = p % b;
    let tlbpc = if res == 0 { u32::from(max_burst) } else { res - 1 };
    (tbc.min(3) as u8, tlbpc as u8)
}

/// HCSPARAMS2 의 IST(비트 3:0, 표 5-11)를 1 ms 프레임 수로(§4.11.2.5: µ프레임 단위면 프레임 경계로 올림).
pub fn ist_frames(hcsparams2: u32) -> u16 {
    let ist = (hcsparams2 & 0xf) as u16;
    if ist & 8 != 0 { ist & 7 } else { (ist & 7).div_ceil(8) }
}

/// Frame ID 로 일정을 잡을 때 쓸 수 있는 창(§4.11.2.5): (시작, 끝) — 시작 = 지금 프레임 + IST + 1, 끝 = 지금 프레임 + 895, 모두 2048 로 나눈 나머지.
/// `mfindex` = 런타임 레지스터 MFINDEX(비트 13:3 이 프레임 번호).
pub fn frame_window(mfindex: u32, ist_frames: u16) -> (u16, u16) {
    let fi = ((mfindex >> 3) & 0x7ff) as u16;
    ((fi + ist_frames + 1) & 0x7ff, (fi + 895) & 0x7ff)
}

/// 장치 주소 `dev` 에서 `len` 바이트가 64 KiB 경계를 넘지 않는가(TRB 하나의 버퍼 규칙, §6.4.1).
pub fn fits_64k(dev: u64, len: usize) -> bool {
    len == 0 || (dev >> 16) == ((dev + len as u64 - 1) >> 16)
}

/// ESIT 마다 보낼 프레임 수. 값은 16.16 고정소수(프레임/ESIT).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pacer {
    nominal: u64,
    cur: u64,
    acc: u64,
    max_frames: u32,
    esit_us: u32,
    /// 받아들인 피드백 값 수 · 범위를 벗어나 버린 값 수
    pub fb_ok: u32,
    pub fb_bad: u32,
}

impl Pacer {
    /// 표본율 `rate`, ESIT `esit_us`, 한 ESIT 상한 `max_frames`(최대 패킷 ÷ 프레임 바이트).
    pub fn new(rate: u32, esit_us: u32, max_frames: u32) -> Self {
        // 반올림 — 44.1 kHz 1 ms = 44.1 프레임이 44.09999 로 버려져 10 ms 에 440 이 되지 않게
        let nominal = (u64::from(rate) * u64::from(esit_us) * 65536 + 500_000) / 1_000_000;
        Self { nominal, cur: nominal, acc: 0, max_frames, esit_us, fb_ok: 0, fb_bad: 0 }
    }

    /// 지금 값(16.16 프레임/ESIT).
    pub fn per_esit_q16(&self) -> u64 {
        self.cur
    }

    /// 다음 ESIT 에 보낼 프레임 수.
    pub fn next_frames(&mut self) -> u32 {
        self.acc += self.cur;
        let n = (self.acc >> 16) as u32;
        self.acc &= 0xffff;
        n.min(self.max_frames)
    }

    /// 누적 분수를 버린다(스트림을 다시 시작할 때).
    pub fn reset(&mut self) {
        self.acc = 0;
    }

    fn accept(&mut self, v: u64) -> bool {
        let tol = self.nominal / 8;
        if v + tol >= self.nominal && v <= self.nominal + tol && v != 0 {
            self.cur = v;
            self.fb_ok += 1;
            true
        } else {
            false
        }
    }

    /// 피드백 끝점이 보낸 값(Ff)으로 프레임 수를 고친다. 전속은 10.14 형식 3바이트(프레임당 표본 수, UAC1 §3.7.2.2 p.32),
    /// 고속은 16.16 형식 4바이트(µ프레임당 — UAC2 §3.16.2.2 이 가리키는 USB 2.0 §5.12.4.2). 형식을 잘못 보내는 장치가 있어
    /// 반대 형식도 시험해 보고, 명목값 ±1/8 안에 드는 것만 받는다(둘 다 아니면 버리고 `fb_bad`). 받았으면 `true`.
    pub fn feedback(&mut self, raw: &[u8], high_speed: bool) -> bool {
        let le = |n: usize| raw.iter().take(n).enumerate().fold(0u64, |a, (i, &b)| a | (u64::from(b) << (8 * i)));
        let e = u64::from(self.esit_us);
        // 10.14 (프레임 = 1000 µs 당) → 16.16/ESIT
        let fs = |v: u64| (v << 2) * e / 1000;
        // 16.16 (µ프레임 = 125 µs 당) → 16.16/ESIT. USB 2.0 §5.12.4.2 p102: 고속은 unsigned 12.13 을 4바이트 16.16 자리에 맞추고
        // "가장 위 네 비트는 0" — 그 네 비트는 가리고 읽음(소수 첫 13비트만 필수, 아래 3비트는 장치에 따라 있음)
        let hs = |v: u64| (v & 0x0FFF_FFFF) * e / 125;
        // 16.16 (프레임당)
        let fs32 = |v: u64| v * e / 1000;
        let tries: [Option<u64>; 2] = if high_speed {
            [(raw.len() >= 4).then(|| hs(le(4))), (raw.len() >= 3).then(|| fs(le(3) & 0xff_ffff))]
        } else {
            [(raw.len() >= 3).then(|| fs(le(3) & 0xff_ffff)), (raw.len() >= 4).then(|| fs32(le(4)))]
        };
        for v in tries.into_iter().flatten() {
            if self.accept(v) {
                return true;
            }
        }
        self.fb_bad += 1;
        false
    }
}

/// 장치 쪽 PCM 형식(Type I).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pcm {
    /// 표본율(Hz)
    pub rate: u32,
    /// 채널 수(1 = 모노, 2 = 스테레오, 그 이상은 앞 두 채널에 왼쪽·오른쪽, 나머지 0)
    pub channels: u8,
    /// 표본 하나가 차지하는 바이트(UAC1 bSubFrameSize / UAC2 bSubslotSize: 1..=4)
    pub subslot: u8,
    /// 실제 비트 수(bBitResolution)
    pub bits: u8,
}

impl Pcm {
    pub const STEREO_48K_16: Self = Self { rate: 48_000, channels: 2, subslot: 2, bits: 16 };

    /// 한 프레임(모든 채널 한 번)의 바이트.
    pub fn frame_bytes(&self) -> usize {
        usize::from(self.channels.max(1)) * usize::from(self.subslot.clamp(1, 4))
    }
}

/// 셸 링(48 kHz 스테레오 i16, `[L, R, L, R, …]`)을 장치 표본율로 읽어 장치 형식 바이트로 만든다(선형 보간).
/// 위치는 32.32 고정소수 원본 프레임 수(처음부터 센 값 — 링 칸은 링 길이로 나눈 나머지). 비율이 1 이면 원본 그대로(비트까지 같음).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resampler {
    pos: u64,
    step: u64,
    /// 지난번 [`Self::take_peak`] 뒤 TD 버퍼에 넣은 소리의 가장 큰 크기 (시험판 로그 — 0 이면 0 만 보냄)
    peak: u16,
}

impl Resampler {
    pub fn new(dev_rate: u32) -> Self {
        Self { pos: 0, step: (u64::from(SRC_RATE) << 32) / u64::from(dev_rate.max(1)), peak: 0 }
    }

    /// TD 버퍼에 넣은 소리의 가장 큰 크기를 돌려주고 0 으로
    pub fn take_peak(&mut self) -> u16 {
        core::mem::take(&mut self.peak)
    }

    /// 지금 읽을 자리(32.32).
    pub fn pos(&self) -> u64 {
        self.pos
    }

    /// 읽을 자리를 옮긴다(스트림을 다시 시작할 때 — 끝난 자리로 되감기).
    pub fn seek(&mut self, pos: u64) {
        self.pos = pos;
    }

    /// `frames` 프레임을 `out` 에 쓰고 쓴 바이트 수를 돌려준다(`out` 이 모자라면 들어가는 만큼). `mute` 면 0 을 쓰되 위치는 그대로 나아간다.
    pub fn render(&mut self, src: &[i16], frames: u32, pcm: Pcm, mute: bool, out: &mut [u8]) -> usize {
        let fb = pcm.frame_bytes();
        let n = (frames as usize).min(out.len() / fb);
        let rf = src.len() / 2;
        let sub = usize::from(pcm.subslot.clamp(1, 4));
        let ch = usize::from(pcm.channels.max(1));
        let mut o = 0;
        for _ in 0..n {
            let (l, r) = if mute || rf == 0 {
                (0, 0)
            } else {
                let i = ((self.pos >> 32) % rf as u64) as usize;
                let f = (self.pos & 0xffff_ffff) as i64;
                let (l0, r0) = (i32::from(src[2 * i]), i32::from(src[2 * i + 1]));
                if f == 0 {
                    (l0, r0)
                } else {
                    let j = (i + 1) % rf;
                    let (l1, r1) = (i32::from(src[2 * j]), i32::from(src[2 * j + 1]));
                    (l0 + ((i64::from(l1 - l0) * f) >> 32) as i32, r0 + ((i64::from(r1 - r0) * f) >> 32) as i32)
                }
            };
            self.peak = self.peak.max(l.unsigned_abs().max(r.unsigned_abs()).min(0xFFFF) as u16);
            for c in 0..ch {
                let s = match (ch, c) {
                    (1, _) => (l + r) >> 1,
                    (_, 0) => l,
                    (_, 1) => r,
                    _ => 0,
                };
                // 표본은 subslot 안에서 위쪽(MSB) 정렬, 리틀 엔디언 — 16비트 값을 (subslot×8 − 16) 비트 왼쪽으로
                let v = if sub >= 2 { s << (8 * (sub - 2)) } else { s >> 8 };
                let b = v.to_le_bytes();
                out[o..o + sub].copy_from_slice(&b[..sub]);
                o += sub;
            }
            self.pos = self.pos.wrapping_add(self.step);
        }
        o
    }
}

/// 패킷 버퍼 칸들(DMA). 칸 수는 링에 올려 두는 TD 수보다 많아야 한다(쓰는 칸이 아직 전송 중인 칸과 겹치지 않게).
pub trait PacketBufs {
    /// 칸 수
    fn count(&self) -> usize;
    /// 칸 `i` 의 장치 주소
    fn dev(&self, i: usize) -> u64;
    /// 칸 `i` 에 데이터를 쓴다(OUT)
    fn write(&mut self, i: usize, data: &[u8]);
    /// 칸 `i` 에서 읽는다(IN)
    fn read(&self, i: usize, out: &mut [u8]);
}

/// 스트림 설정.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoCfg {
    /// 패킷 하나 최대 바이트
    pub max_packet: u16,
    /// 버스트 수 − 1
    pub max_burst: u8,
    /// 초고속 Mult (그 밖은 0)
    pub mult: u8,
    /// ESIT(µs)
    pub esit_us: u32,
    /// 링에 올려 둘 TD 수
    pub depth: usize,
    /// TD 몇 개마다 IOC(완료 알림)
    pub ioc_every: usize,
}

impl IsoCfg {
    /// `depth_us` 만큼 앞서 채우고 `ioc_us` 마다 알림을 받는 설정(둘 다 ESIT 단위로 올림, TD 4..=[`MAX_TDS`]).
    pub fn new(max_packet: u16, max_burst: u8, mult: u8, interval: u8, depth_us: u32, ioc_us: u32) -> Self {
        let esit = esit_us(interval);
        let depth = (depth_us.div_ceil(esit) as usize).clamp(4, MAX_TDS);
        let ioc_every = (ioc_us.div_ceil(esit) as usize).clamp(1, depth / 2);
        Self { max_packet: max_packet.max(1), max_burst, mult, esit_us: esit, depth, ioc_every }
    }

    /// 한 ESIT 에 보낼 수 있는 최대 바이트(Max ESIT Payload), [`MAX_PAYLOAD`] 를 넘지 않게.
    pub fn max_payload(&self) -> usize {
        (usize::from(self.max_packet) * (usize::from(self.max_burst) + 1) * (usize::from(self.mult) + 1)).min(MAX_PAYLOAD)
    }

    /// `len` 바이트 TD 의 Isoch TRB.
    fn trb(&self, dev: u64, len: usize, ioc: bool) -> Trb {
        let packets = len.div_ceil(usize::from(self.max_packet)) as u32;
        let (tbc, tlbpc) = tbc_tlbpc(packets, self.max_burst);
        Trb::isoch(dev, len as u32, tbc, tlbpc, None, if ioc { ctl::IOC } else { 0 })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Td {
    addr: u64,
    /// OUT: 이 TD 를 다 보내면 원본 위치(32.32) · IN: 패킷 칸 번호
    tag: u64,
}

/// 걸어 둔 TD 들(오래된 것부터).
#[derive(Debug, Clone, Copy)]
struct TdQueue {
    q: [Td; MAX_TDS],
    head: usize,
    n: usize,
}

impl TdQueue {
    const fn new() -> Self {
        Self { q: [Td { addr: 0, tag: 0 }; MAX_TDS], head: 0, n: 0 }
    }
    fn push(&mut self, t: Td) {
        self.q[(self.head + self.n) % MAX_TDS] = t;
        self.n += 1;
    }
    /// TRB 주소 `addr` 인 TD 의 순번(0 = 가장 오래된).
    fn find(&self, addr: u64) -> Option<usize> {
        (0..self.n).find(|&k| self.q[(self.head + k) % MAX_TDS].addr == addr)
    }
    /// 앞에서 `k + 1` 개를 빼고 마지막으로 뺀 것을 돌려준다.
    fn pop_through(&mut self, k: usize) -> Td {
        let t = self.q[(self.head + k) % MAX_TDS];
        self.head = (self.head + k + 1) % MAX_TDS;
        self.n -= k + 1;
        t
    }
    fn clear(&mut self) {
        self.head = 0;
        self.n = 0;
    }
}

/// 등시성 OUT 이벤트 처리 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutEvent {
    /// TD 들이 끝남(개수)
    Done(usize),
    /// 놓친 TD 까지 끝난 것으로 함(개수) — 그 소리는 빠졌다
    Missed(usize),
    /// 링이 비었다 — 걸려 있던 TD 는 모두 끝난 것. 다음 채우기에서 도어벨을 울리면 다시 돈다
    Underrun,
    /// Stop Endpoint 로 멈춤 — 부른 쪽이 읽을 자리를 옮긴 뒤 [`OutStream::discard_all`]
    Stopped,
    /// 오류로 끝난 TD(완료 코드). `recover` 면 끝점이 Error 상태라 복구(Stop/Reset + Set TR Dequeue)와 `discard_all` 이 필요하다
    Error { code: u8, recover: bool },
    /// 이 링의 TD 가 아님
    Foreign,
}

/// 등시성 OUT 계수(시험판 진단·셸 연결 뒤 상태 보기용).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutStats {
    /// 끝난 TD 수
    pub tds: u64,
    /// 링에 넣은 TD 수 (끝난 수와 견주어 "컨트롤러가 TD 를 처리하나"를 본다)
    pub sent: u64,
    pub missed: u32,
    pub underruns: u32,
    pub errors: u32,
    pub last_error: u8,
}

/// 등시성 OUT 링 하나(소리 내보내기).
pub struct OutStream<M: TrbWrite> {
    ring: ProducerRing<M>,
    q: TdQueue,
    next_buf: usize,
    pub cfg: IsoCfg,
    pub pcm: Pcm,
    pub pacer: Pacer,
    rs: Resampler,
    /// 마지막으로 끝난 TD 의 끝 위치(32.32 원본 프레임)
    done: u64,
    since_ioc: usize,
    mute: bool,
    pub stats: OutStats,
}

impl<M: TrbWrite> OutStream<M> {
    pub fn new(ring: ProducerRing<M>, cfg: IsoCfg, pcm: Pcm) -> Self {
        let max_frames = (cfg.max_payload() / pcm.frame_bytes()) as u32;
        Self {
            ring,
            q: TdQueue::new(),
            next_buf: 0,
            cfg,
            pcm,
            pacer: Pacer::new(pcm.rate, cfg.esit_us, max_frames),
            rs: Resampler::new(pcm.rate),
            done: 0,
            since_ioc: 0,
            mute: false,
            stats: OutStats::default(),
        }
    }

    /// 소프트웨어 음 끄기(장치에 음 끄기 컨트롤이 없을 때 — 0 을 보낸다).
    pub fn set_mute(&mut self, on: bool) {
        self.mute = on;
    }

    /// 링에 걸린 TD 수.
    pub fn queued(&self) -> usize {
        self.q.n
    }

    /// 끝난 원본 프레임 수(처음부터).
    pub fn played_frames(&self) -> u64 {
        self.done >> 32
    }

    /// 셸 링(`ring_frames` 프레임, 스테레오 16비트) 안의 재생 위치(바이트) — HDA 의 LPIB 와 같은 뜻.
    pub fn raw_pos(&self, ring_frames: usize) -> u32 {
        if ring_frames == 0 {
            return 0;
        }
        ((self.played_frames() % ring_frames as u64) * 4) as u32
    }

    /// TD 버퍼에 넣은 소리의 가장 큰 크기 (지난번 부른 뒤, 음 끄기 중이면 0)
    pub fn take_peak(&mut self) -> u16 {
        self.rs.take_peak()
    }

    /// 링을 `depth` 까지 채운다. 넣은 TD 수를 돌려준다(0 이 아니면 부른 쪽이 도어벨을 울린다).
    pub fn fill<B: PacketBufs>(&mut self, src: &[i16], bufs: &mut B) -> usize {
        let mut scratch = [0u8; MAX_PAYLOAD];
        let depth = self.cfg.depth.min(bufs.count().saturating_sub(1));
        let mut pushed = 0;
        while self.q.n < depth && self.ring.free() > 0 {
            let frames = self.pacer.next_frames();
            let len = self.rs.render(src, frames, self.pcm, self.mute, &mut scratch[..self.cfg.max_payload()]);
            let slot = self.next_buf;
            self.next_buf = (slot + 1) % bufs.count();
            bufs.write(slot, &scratch[..len]);
            self.since_ioc += 1;
            let ioc = self.since_ioc >= self.cfg.ioc_every;
            if ioc {
                self.since_ioc = 0;
            }
            let Ok(addr) = self.ring.push(self.cfg.trb(bufs.dev(slot), len, ioc)) else { break };
            self.q.push(Td { addr, tag: self.rs.pos() });
            pushed += 1;
        }
        self.stats.sent += pushed as u64;
        pushed
    }

    /// 앞에서 `k + 1` 개 TD 를 끝난 것으로.
    fn retire_through(&mut self, k: usize) -> usize {
        let t = self.q.pop_through(k);
        let _ = self.ring.retire_to(t.addr);
        self.done = t.tag;
        self.stats.tds += (k + 1) as u64;
        k + 1
    }

    /// 이 끝점의 전송 이벤트 하나를 처리한다.
    pub fn on_event(&mut self, e: &Trb) -> OutEvent {
        let c = e.completion_code();
        if c == code::RING_UNDERRUN {
            // 링이 비었다 = 걸린 TD 는 모두 끝남(IOC 없는 꼬리 TD 들도). TRB 주소는 다음 쓸 칸이라 쓰지 않는다(§4.10.3.1).
            if self.q.n > 0 {
                self.retire_through(self.q.n - 1);
            }
            self.stats.underruns += 1;
            self.since_ioc = 0;
            return OutEvent::Underrun;
        }
        if code::is_stopped(c) {
            return OutEvent::Stopped;
        }
        let Some(k) = self.q.find(e.param) else { return OutEvent::Foreign };
        let n = self.retire_through(k);
        match c {
            code::SUCCESS | code::SHORT_PACKET => OutEvent::Done(n),
            code::MISSED_SERVICE => {
                self.stats.missed += 1;
                OutEvent::Missed(n)
            }
            _ => {
                self.stats.errors += 1;
                self.stats.last_error = c;
                OutEvent::Error { code: c, recover: c == code::TRB_ERROR }
            }
        }
    }

    /// 끝점을 멈추고 읽을 자리를 [`Self::enqueue_state`] 로 옮긴 뒤 부른다: 걸린 TD 를 버리고, 끝나지 않은 소리를 다시 보내도록 읽을 자리를 끝난 곳으로 되감는다.
    pub fn discard_all(&mut self) {
        self.ring.discard_in_flight();
        self.q.clear();
        self.rs.seek(self.done);
        self.pacer.reset();
        self.since_ioc = 0;
    }

    /// 링의 다음 쓸 칸(장치 주소, 사이클) — Set TR Dequeue 에 줄 값.
    pub fn enqueue_state(&self) -> (u64, bool) {
        self.ring.enqueue_state()
    }

    /// 링 시작(장치 주소, 사이클) — 끝점 문맥의 TR Dequeue Pointer.
    pub fn start(&self) -> (u64, bool) {
        self.ring.start()
    }

    /// 링 메모리(시험).
    pub fn ring_mem(&self) -> &M {
        self.ring.mem()
    }

    /// 링을 끝내고 메모리를 돌려받는다.
    pub fn into_mem(self) -> M {
        self.ring.into_mem()
    }
}

/// 등시성 IN 이벤트 처리 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InEvent {
    /// 패킷 칸 `slot` 에 `len` 바이트가 왔다(그 TD 까지 끝남)
    Data { slot: usize, len: usize },
    /// 끝났는데 데이터 없음(놓침·오류)
    Empty,
    /// 링이 비었다(Ring Overrun) — 다음 채우기에서 다시
    Overrun,
    Stopped,
    Foreign,
}

/// 등시성 IN 링 하나(피드백 끝점 — 작은 패킷을 계속 받는다).
pub struct InStream<M: TrbWrite> {
    ring: ProducerRing<M>,
    q: TdQueue,
    next_buf: usize,
    pub cfg: IsoCfg,
    /// 요청 길이(바이트)
    len: usize,
    since_ioc: usize,
    pub overruns: u32,
    /// 짧게 끝난 TD 도 알림을 받는다(ISP) — [`Self::on_event_each`] 로 모든 패킷의 길이를 알 때
    short_events: bool,
}

impl<M: TrbWrite> InStream<M> {
    pub fn new(ring: ProducerRing<M>, cfg: IsoCfg, len: usize) -> Self {
        Self { ring, q: TdQueue::new(), next_buf: 0, cfg, len: len.min(cfg.max_payload()), since_ioc: 0, overruns: 0, short_events: false }
    }

    /// 모든 패킷을 쓰는 스트림(영상): 짧은 패킷마다 알림을 받아, 알림 없이 지나간 TD 는 가득 찬 것으로 안다.
    pub fn with_short_events(mut self) -> Self {
        self.short_events = true;
        self
    }

    /// 이벤트 하나로 끝난 TD 를 오래된 것부터 `done(칸, 길이)` 에 넘긴다. 길이 `None` = 데이터를 못 받음(놓침·오류).
    /// [`Self::with_short_events`] 로 만든 스트림에만 맞다.
    pub fn on_event_each(&mut self, e: &Trb, done: &mut dyn FnMut(usize, Option<usize>)) -> InEvent {
        let c = e.completion_code();
        if c == code::RING_OVERRUN {
            // 링이 비었다: 걸려 있던 것은 알림 없이 가득 찼던 것
            while self.q.n > 0 {
                let t = self.q.pop_through(0);
                let _ = self.ring.retire_to(t.addr);
                done(t.tag as usize, Some(self.len));
            }
            self.overruns += 1;
            self.since_ioc = 0;
            return InEvent::Overrun;
        }
        if code::is_stopped(c) {
            return InEvent::Stopped;
        }
        let Some(k) = self.q.find(e.param) else { return InEvent::Foreign };
        for _ in 0..k {
            let t = self.q.pop_through(0);
            let _ = self.ring.retire_to(t.addr);
            done(t.tag as usize, Some(self.len));
        }
        let t = self.q.pop_through(0);
        let _ = self.ring.retire_to(t.addr);
        if code::is_ok(c) {
            let len = self.len.saturating_sub(e.residual() as usize);
            done(t.tag as usize, Some(len));
            InEvent::Data { slot: t.tag as usize, len }
        } else {
            done(t.tag as usize, None);
            InEvent::Empty
        }
    }

    pub fn queued(&self) -> usize {
        self.q.n
    }

    /// 링을 채운다. 넣은 TD 수.
    pub fn fill<B: PacketBufs>(&mut self, bufs: &mut B) -> usize {
        let depth = self.cfg.depth.min(bufs.count().saturating_sub(1));
        let mut pushed = 0;
        while self.q.n < depth && self.ring.free() > 0 {
            let slot = self.next_buf;
            self.next_buf = (slot + 1) % bufs.count();
            self.since_ioc += 1;
            let ioc = self.since_ioc >= self.cfg.ioc_every;
            if ioc {
                self.since_ioc = 0;
            }
            let mut trb = self.cfg.trb(bufs.dev(slot), self.len, ioc);
            if self.short_events {
                trb.control |= ctl::ISP;
            }
            let Ok(addr) = self.ring.push(trb) else { break };
            self.q.push(Td { addr, tag: slot as u64 });
            pushed += 1;
        }
        pushed
    }

    pub fn on_event(&mut self, e: &Trb) -> InEvent {
        let c = e.completion_code();
        if c == code::RING_OVERRUN {
            if self.q.n > 0 {
                let t = self.q.pop_through(self.q.n - 1);
                let _ = self.ring.retire_to(t.addr);
            }
            self.overruns += 1;
            self.since_ioc = 0;
            return InEvent::Overrun;
        }
        if code::is_stopped(c) {
            return InEvent::Stopped;
        }
        let Some(k) = self.q.find(e.param) else { return InEvent::Foreign };
        let t = self.q.pop_through(k);
        let _ = self.ring.retire_to(t.addr);
        if code::is_ok(c) {
            InEvent::Data { slot: t.tag as usize, len: self.len.saturating_sub(e.residual() as usize) }
        } else {
            InEvent::Empty
        }
    }

    /// [`OutStream::discard_all`] 과 같음.
    pub fn discard_all(&mut self) {
        self.ring.discard_in_flight();
        self.q.clear();
        self.since_ioc = 0;
    }

    pub fn enqueue_state(&self) -> (u64, bool) {
        self.ring.enqueue_state()
    }

    pub fn start(&self) -> (u64, bool) {
        self.ring.start()
    }

    pub fn into_mem(self) -> M {
        self.ring.into_mem()
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    //! 가짜 컨트롤러: 링을 사이클 비트대로 따라가며 ESIT 마다 TD 하나를 "보내고" 이벤트를 만든다.
    use super::PacketBufs;
    use crate::trb::{Trb, TrbType, code, ctl};

    /// 가짜 패킷 버퍼(칸마다 `slot` 바이트, 장치 주소 0x10_0000 부터).
    pub struct Bufs {
        pub mem: Vec<u8>,
        pub slot: usize,
    }
    impl Bufs {
        pub fn new(count: usize, slot: usize) -> Self {
            Self { mem: vec![0; count * slot], slot }
        }
        pub fn at(&self, dev: u64) -> usize {
            (dev - 0x10_0000) as usize
        }
    }
    impl PacketBufs for Bufs {
        fn count(&self) -> usize {
            self.mem.len() / self.slot
        }
        fn dev(&self, i: usize) -> u64 {
            0x10_0000 + (i * self.slot) as u64
        }
        fn write(&mut self, i: usize, data: &[u8]) {
            let o = i * self.slot;
            self.mem[o..o + data.len()].copy_from_slice(data);
        }
        fn read(&self, i: usize, out: &mut [u8]) {
            let o = i * self.slot;
            out.copy_from_slice(&self.mem[o..o + out.len()]);
        }
    }

    /// 링 읽는 쪽(컨트롤러). `base` = 링 장치 주소.
    pub struct Hc {
        pub deq: usize,
        pub cycle: bool,
        pub base: u64,
        pub slot: u8,
        pub dci: u8,
        /// 1.0 이전 컨트롤러처럼 Ring Underrun 의 TRB 주소를 0 으로
        pub old_underrun: bool,
        /// 링이 비었을 때의 완료 코드(OUT = Ring Underrun, IN = Ring Overrun)
        pub empty_code: u8,
        underrun_sent: bool,
    }

    /// 한 ESIT 의 결과: 보낸 TD(주소, 버퍼, 길이)와 그때 생긴 이벤트.
    pub struct Tick {
        pub td: Option<(u64, u64, u32)>,
        pub event: Option<Trb>,
    }

    impl Hc {
        pub fn new(base: u64, slot: u8, dci: u8) -> Self {
            Self { deq: 0, cycle: true, base, slot, dci, old_underrun: false, empty_code: code::RING_UNDERRUN, underrun_sent: false }
        }

        pub fn event(&self, addr: u64, cc: u8, residual: u32) -> Trb {
            Trb {
                param: addr,
                status: (u32::from(cc) << 24) | residual,
                control: ((TrbType::TransferEvent as u32) << 10) | (u32::from(self.dci) << 16) | (u32::from(self.slot) << 24) | 1,
            }
        }

        /// 한 ESIT: 다음 TD 를 꺼내 처리한다. `fate` = 완료 코드(SUCCESS 면 보통, MISSED_SERVICE 면 놓침).
        pub fn tick(&mut self, ring: &[Trb], fate: u8) -> Tick {
            loop {
                let t = ring[self.deq];
                if t.cycle() != self.cycle {
                    // 비었다: 한 번만 Ring Underrun(도어벨이 다시 울릴 때까지 일정에서 빠짐)
                    if self.underrun_sent {
                        return Tick { td: None, event: None };
                    }
                    self.underrun_sent = true;
                    let addr = if self.old_underrun { 0 } else { self.base + self.deq as u64 * 16 };
                    return Tick { td: None, event: Some(self.event(addr, self.empty_code, 0)) };
                }
                if t.trb_type() == TrbType::Link as u8 {
                    if t.control & ctl::TOGGLE_CYCLE != 0 {
                        self.cycle = !self.cycle;
                    }
                    self.deq = 0;
                    continue;
                }
                assert_eq!(t.trb_type(), TrbType::Isoch as u8);
                self.underrun_sent = false;
                let addr = self.base + self.deq as u64 * 16;
                self.deq += 1;
                let ioc = t.control & ctl::IOC != 0;
                let ev = if fate != code::SUCCESS || ioc { Some(self.event(addr, fate, 0)) } else { None };
                return Tick { td: Some((addr, t.param, t.status & 0x1_ffff)), event: ev };
            }
        }
    }
}

/// "다른 코어가 살아 있나" 판정 — 상대 코어는 **센 값**만 올리고, 시각은 이 코어의 시계로만 잰다.
/// 두 코어의 TSC 를 서로 빼면 안 된다: 코어마다 TSC 가 다를 수 있는 PC(2026-12-19 시험 PC 1, AMD)에서 IO 코어 시각 − 메인 코어 시각이
/// 늘 "아주 오래 전"이 되어 USB 소리를 계속 0 으로 바꿨다 (셸 링에는 소리, 공유 링·TD 는 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Liveness {
    seen: u64,
    at: u64,
}

impl Liveness {
    /// 지금(`now`, 이 코어 시계)부터 센다
    pub fn reset(&mut self, beat: u64, now: u64) {
        (self.seen, self.at) = (beat, now);
    }

    /// `beat` = 상대가 올린 센 값. 마지막으로 바뀐 뒤 `stale` 눈금 넘게 그대로면 `false`.
    pub fn alive(&mut self, beat: u64, now: u64, stale: u64) -> bool {
        if beat != self.seen {
            (self.seen, self.at) = (beat, now);
        }
        now.wrapping_sub(self.at) <= stale
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn liveness_uses_only_own_clock() {
        // 상대 코어의 TSC 가 이 코어보다 크게 앞서도(코어마다 TSC 가 다른 PC) 셈만 오르면 살아 있다
        let mut l = super::Liveness::default();
        l.reset(0, 1_000);
        for k in 1..100u64 {
            assert!(l.alive(k, 1_000 + k * 16, 167));
        }
        // 셈이 멈추면 stale 뒤에 멈춤으로
        assert!(l.alive(99, 1_000 + 99 * 16 + 100, 167));
        assert!(!l.alive(99, 1_000 + 99 * 16 + 200, 167));
        // 다시 오르면 곧바로 살아남
        assert!(l.alive(100, 1_000 + 99 * 16 + 210, 167));
    }

    use super::testutil::{Bufs, Hc};
    use super::*;
    use crate::trb::TrbType;

    #[test]
    fn tbc_tlbpc_follow_4_11_2_3() {
        assert_eq!(tbc_tlbpc(1, 0), (0, 0));
        assert_eq!(tbc_tlbpc(0, 0), (0, 0), "길이 0 TD 도 패킷 하나");
        assert_eq!(tbc_tlbpc(3, 0), (2, 0), "버스트 1 개씩 3 번");
        assert_eq!(tbc_tlbpc(4, 1), (1, 1), "버스트 2 개씩 두 번, 마지막도 2 개");
        assert_eq!(tbc_tlbpc(5, 1), (2, 0), "마지막 버스트 1 개");
        assert_eq!(tbc_tlbpc(16, 15), (0, 15));
    }

    #[test]
    fn ist_esit_and_frame_window() {
        assert_eq!((esit_us(0), esit_us(3), esit_us(6)), (125, 1000, 8000));
        assert_eq!(ist_frames(0x1), 1, "µ프레임 1 은 프레임 하나로 올림");
        assert_eq!(ist_frames(0x0), 0);
        assert_eq!(ist_frames(0x8 | 2), 2, "비트 3 = 프레임 단위");
        // MFINDEX 프레임 2040 (µ프레임 2040×8), IST 2 → 시작 2043, 끝 (2040+895) mod 2048 = 887
        assert_eq!(frame_window(2040 << 3, 2), (2043, 887));
        assert_eq!(frame_window((2047 << 3) | 7, 0), (0, 894));
        assert!(fits_64k(0x1_0000, 0x1_0000) && !fits_64k(0xFFC0, 0x80) && fits_64k(0xFFC0, 0x40));
    }

    #[test]
    fn pacer_spreads_fractional_rates() {
        let mut p = Pacer::new(48_000, 1000, 100);
        assert!((0..10).all(|_| p.next_frames() == 48));
        // 44.1 kHz: 10 ms 에 441 프레임 (44 × 9 + 45)
        let mut p = Pacer::new(44_100, 1000, 100);
        let v: Vec<u32> = (0..10).map(|_| p.next_frames()).collect();
        assert_eq!(v.iter().sum::<u32>(), 441);
        assert!(v.iter().all(|&n| n == 44 || n == 45));
        // 고속 125 µs: 48 kHz 면 6 프레임씩
        let mut p = Pacer::new(48_000, 125, 100);
        assert_eq!(p.next_frames(), 6);
        // 상한
        let mut p = Pacer::new(48_000, 1000, 40);
        assert_eq!(p.next_frames(), 40);
    }

    #[test]
    fn pacer_accepts_plausible_feedback_only() {
        // 전속 10.14: 48.5 표본/프레임 = 48.5 × 16384 = 0x0C2000
        let mut p = Pacer::new(48_000, 1000, 100);
        assert!(p.feedback(&[0x00, 0x20, 0x0C], false));
        assert_eq!(p.per_esit_q16(), 48 * 65536 + 32768);
        let v: u32 = (0..2).map(|_| p.next_frames()).sum();
        assert_eq!(v, 97);
        // 고속 16.16 µ프레임당 6.0625 표본, ESIT 125 µs
        let mut h = Pacer::new(48_000, 125, 100);
        assert!(h.feedback(&(6 * 65536 + 4096u32).to_le_bytes(), true));
        assert_eq!(h.per_esit_q16(), 6 * 65536 + 4096);
        // 고속 장치가 10.14(프레임당 48.0)로 보내도 받아들임 → µ프레임당 6
        let mut h = Pacer::new(48_000, 125, 100);
        assert!(h.feedback(&[0x00, 0x00, 0x0C], true));
        assert_eq!(h.per_esit_q16(), 6 * 65536);
        // 엉뚱한 값은 버림
        let mut p = Pacer::new(48_000, 1000, 100);
        assert!(!p.feedback(&[0, 0, 0x20], false));
        assert!(!p.feedback(&[], false));
        assert_eq!((p.fb_ok, p.fb_bad, p.per_esit_q16()), (0, 2, 48 * 65536));
    }

    #[test]
    fn resampler_copies_48k_bit_exact_and_converts_formats() {
        let src: Vec<i16> = (0..32).map(|i| (i * 1000 - 16000) as i16).collect(); // 16 프레임
        let mut r = Resampler::new(48_000);
        let mut out = [0u8; 64];
        let n = r.render(&src, 16, Pcm::STEREO_48K_16, false, &mut out);
        assert_eq!(n, 64);
        let back: Vec<i16> = out.chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        assert_eq!(back, src, "48 kHz 스테레오 16비트는 그대로");
        assert_eq!(r.pos() >> 32, 16);
        // 링을 돌아 처음으로
        let n = r.render(&src, 1, Pcm::STEREO_48K_16, false, &mut out);
        assert_eq!((n, i16::from_le_bytes([out[0], out[1]])), (4, src[0]));
        // 24비트 3바이트 스테레오: MSB 정렬
        let mut r = Resampler::new(48_000);
        let pcm24 = Pcm { rate: 48_000, channels: 2, subslot: 3, bits: 24 };
        let n = r.render(&[0x1234, -2], 1, pcm24, false, &mut out);
        assert_eq!((n, &out[..6]), (6, &[0x00, 0x34, 0x12, 0x00, 0xFE, 0xFF][..]));
        // 모노: (L+R)/2, 4채널: 뒤 둘은 0, 32비트 칸
        let mut r = Resampler::new(48_000);
        let n = r.render(&[100, 300], 1, Pcm { rate: 48_000, channels: 1, subslot: 2, bits: 16 }, false, &mut out);
        assert_eq!((n, i16::from_le_bytes([out[0], out[1]])), (2, 200));
        let mut r = Resampler::new(48_000);
        let n = r.render(&[1, -1], 1, Pcm { rate: 48_000, channels: 4, subslot: 4, bits: 24 }, false, &mut out);
        assert_eq!(n, 16);
        assert_eq!(&out[..16], &[0, 0, 1, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]);
        // 음 끄기: 0 을 쓰되 위치는 나아감
        let mut r = Resampler::new(48_000);
        out.fill(0xAA);
        assert_eq!(r.render(&src, 2, Pcm::STEREO_48K_16, true, &mut out), 8);
        assert!(out[..8].iter().all(|&b| b == 0) && r.pos() >> 32 == 2);
    }

    #[test]
    fn resampler_interpolates_to_44k1() {
        // 직선(프레임 i 의 값 = 100·i)은 보간해도 직선: 44.1 kHz 로 읽으면 걸음 48000/44100
        let src: Vec<i16> = (0..2000).flat_map(|i| [(i * 10) as i16, (i * -10) as i16]).collect();
        let mut r = Resampler::new(44_100);
        let mut out = vec![0u8; 441 * 4];
        assert_eq!(r.render(&src, 441, Pcm { rate: 44_100, ..Pcm::STEREO_48K_16 }, false, &mut out), 441 * 4);
        for k in [0usize, 1, 100, 440] {
            let l = i32::from(i16::from_le_bytes([out[4 * k], out[4 * k + 1]]));
            let want = (k as f64 * 48_000.0 / 44_100.0 * 10.0) as i32;
            assert!((l - want).abs() <= 1, "k={k} l={l} want={want}");
        }
        assert_eq!((r.pos() + (1 << 31)) >> 32, 480, "10 ms 면 원본 480 프레임(걸음의 버림 오차는 2^-32 단위)");
    }

    fn stream(ring: &mut [Trb], depth_us: u32, ioc_us: u32) -> OutStream<&mut [Trb]> {
        let cfg = IsoCfg::new(196, 0, 0, 3, depth_us, ioc_us);
        OutStream::new(ProducerRing::new(ring, 0x4000).unwrap(), cfg, Pcm::STEREO_48K_16)
    }

    #[test]
    fn out_stream_fills_plays_and_reports_position() {
        let src: Vec<i16> = (0..8192 * 2).map(|i| (i % 3000) as i16).collect();
        let mut mem = [Trb::default(); 256];
        let mut s = stream(&mut mem, 8000, 2000);
        assert_eq!((s.cfg.depth, s.cfg.ioc_every, s.cfg.max_payload()), (8, 2, 196));
        let mut bufs = Bufs::new(16, 196);
        assert_eq!(s.fill(&src, &mut bufs), 8);
        assert_eq!(s.fill(&src, &mut bufs), 0, "이미 가득");
        let mut hc = Hc::new(0x4000, 3, 2);
        let mut sent = Vec::new();
        for ms in 0..200 {
            let t = hc.tick(s.ring_mem(), code::SUCCESS);
            let (_, buf, len) = t.td.expect("링이 비지 않아야 한다");
            assert_eq!(len, 192);
            let o = bufs.at(buf);
            sent.extend_from_slice(&bufs.mem[o..o + len as usize]);
            if let Some(e) = t.event {
                assert_eq!(s.on_event(&e), OutEvent::Done(2));
                assert_eq!(s.played_frames(), (ms + 1) * 48);
            }
            s.fill(&src, &mut bufs);
            assert!(s.queued() >= 6);
        }
        assert_eq!(s.played_frames(), 200 * 48);
        assert_eq!(s.raw_pos(8192), (9600 % 8192) * 4);
        // 보낸 바이트 = 원본 링을 그대로 이어 붙인 것
        let want: Vec<u8> = (0..9600usize).flat_map(|f| {
            let i = f % 8192;
            let (l, r) = (src[2 * i], src[2 * i + 1]);
            [l.to_le_bytes(), r.to_le_bytes()].concat()
        }).collect();
        assert_eq!(sent, want);
        // Isoch TRB 는 SIA, IOC 는 둘에 하나
        let isoch: Vec<&Trb> = s.ring_mem().iter().filter(|t| t.trb_type() == TrbType::Isoch as u8).collect();
        assert!(isoch.iter().all(|t| t.control & ctl::SIA != 0));
        assert_eq!(s.stats.tds, 200);
    }

    #[test]
    fn out_stream_handles_missed_service_and_underrun() {
        let src = vec![7i16; 8192 * 2];
        let mut mem = [Trb::default(); 64];
        let mut s = stream(&mut mem, 4000, 2000);
        let mut bufs = Bufs::new(8, 196);
        assert_eq!(s.fill(&src, &mut bufs), 4);
        let mut hc = Hc::new(0x4000, 1, 2);
        // 첫 TD 를 놓침 → 그 TD 까지 끝난 것으로(위치는 나아감)
        let t = hc.tick(s.ring_mem(), code::MISSED_SERVICE);
        assert_eq!(s.on_event(&t.event.unwrap()), OutEvent::Missed(1));
        assert_eq!((s.played_frames(), s.stats.missed), (48, 1));
        // IOC 는 둘에 하나(TD 1·3). 하나 더 채우면 TD 4 는 알림 없이 끝 → 비움 이벤트가 그것까지 정리한다
        assert_eq!(s.fill(&src, &mut bufs), 1);
        let mut evs = Vec::new();
        for _ in 0..6 {
            if let Some(e) = hc.tick(s.ring_mem(), code::SUCCESS).event {
                evs.push(s.on_event(&e));
            }
        }
        assert_eq!(evs, vec![OutEvent::Done(1), OutEvent::Done(2), OutEvent::Underrun]);
        assert_eq!((s.played_frames(), s.queued(), s.stats.underruns), (5 * 48, 0, 1));
        // 다시 채우면 이어서 돈다(이벤트 없음 = 일정에서 빠진 상태에서도 링을 그대로 이어 씀)
        assert_eq!(s.fill(&src, &mut bufs), 4);
        let t = hc.tick(s.ring_mem(), code::SUCCESS);
        assert!(t.td.is_some());
        // 1.0 이전 컨트롤러(주소 0)도 같다
        let mut hc0 = Hc::new(0x4000, 1, 2);
        hc0.old_underrun = true;
        let e = hc0.event(0, code::RING_UNDERRUN, 0);
        assert_eq!(s.on_event(&e), OutEvent::Underrun);
        assert_eq!(s.queued(), 0);
        // 남의 이벤트
        assert_eq!(s.on_event(&hc.event(0x9999_0000, code::SUCCESS, 0)), OutEvent::Foreign);
    }

    #[test]
    fn out_stream_wraps_ring_many_times() {
        let src = vec![1i16; 1024];
        let mut mem = [Trb::default(); 16]; // 15 칸 + 링크: 여러 바퀴
        let mut s = stream(&mut mem, 8000, 2000);
        let mut bufs = Bufs::new(10, 196);
        s.fill(&src, &mut bufs);
        let mut hc = Hc::new(0x4000, 1, 2);
        for _ in 0..1000 {
            let t = hc.tick(s.ring_mem(), code::SUCCESS);
            assert!(t.td.is_some());
            if let Some(e) = t.event {
                assert!(matches!(s.on_event(&e), OutEvent::Done(_)));
            }
            s.fill(&src, &mut bufs);
        }
        assert!(s.played_frames() >= 999 * 48 - 48);
    }

    #[test]
    fn out_stream_stop_and_errors() {
        let src: Vec<i16> = (0..2000).map(|i| i as i16).collect();
        let mut mem = [Trb::default(); 64];
        let mut s = stream(&mut mem, 4000, 1000);
        let mut bufs = Bufs::new(8, 196);
        s.fill(&src, &mut bufs);
        let mut hc = Hc::new(0x4000, 1, 2);
        let t = hc.tick(s.ring_mem(), code::SUCCESS);
        assert_eq!(s.on_event(&t.event.unwrap()), OutEvent::Done(1));
        // 전송 오류(Transaction Error)는 그 TD 만 끝 — 복구 필요 없음
        let t = hc.tick(s.ring_mem(), code::USB_TRANSACTION);
        assert_eq!(s.on_event(&t.event.unwrap()), OutEvent::Error { code: code::USB_TRANSACTION, recover: false });
        // TRB 오류 → 끝점 Error 상태: 복구 필요
        let t = hc.tick(s.ring_mem(), code::TRB_ERROR);
        assert_eq!(s.on_event(&t.event.unwrap()), OutEvent::Error { code: code::TRB_ERROR, recover: true });
        assert_eq!(s.played_frames(), 3 * 48);
        // Stop: 남은 TD 를 버리고 끝난 자리로 되감음 → 다시 채우면 프레임 144 부터
        assert_eq!(s.on_event(&hc.event(0x4030, code::STOPPED, 0)), OutEvent::Stopped);
        s.discard_all();
        assert_eq!(s.queued(), 0);
        let (ptr, _) = s.enqueue_state();
        s.fill(&src, &mut bufs);
        let first = s.ring_mem()[((ptr - 0x4000) / 16) as usize];
        let o = bufs.at(first.param);
        assert_eq!(i16::from_le_bytes([bufs.mem[o], bufs.mem[o + 1]]), src[2 * 144]);
        assert_eq!(s.stats.errors, 2);
    }

    #[test]
    fn in_stream_reports_every_packet_with_short_events() {
        let mut mem = [Trb::default(); 32];
        let cfg = IsoCfg::new(800, 0, 0, 0, 1000, 1000);
        let mut s = InStream::new(ProducerRing::new(&mut mem[..], 0x6000).unwrap(), cfg, 800).with_short_events();
        let mut bufs = Bufs::new(9, 800);
        assert_eq!(s.fill(&mut bufs), 8);
        let mut hc = Hc::new(0x6000, 1, 3);
        let mut got = Vec::new();
        // 앞의 두 TD 는 가득(알림 없음), 셋째가 짧게 끝남, 넷째는 놓침
        let mut tds = Vec::new();
        for _ in 0..4 {
            tds.push(hc.tick(s.ring.mem(), code::SUCCESS).td.unwrap().0);
        }
        s.on_event_each(&hc.event(tds[2], code::SHORT_PACKET, 788), &mut |slot, len| got.push((slot, len)));
        s.on_event_each(&hc.event(tds[3], code::MISSED_SERVICE, 0), &mut |slot, len| got.push((slot, len)));
        assert_eq!(got, [(0, Some(800)), (1, Some(800)), (2, Some(12)), (3, None)]);
        assert_eq!(s.queued(), 4);
        assert!(s.ring.mem().iter().filter(|t| t.trb_type() == TrbType::Isoch as u8).all(|t| t.control & ctl::ISP != 0));
    }

    #[test]
    fn in_stream_reads_feedback_packets() {
        let mut mem = [Trb::default(); 32];
        let cfg = IsoCfg::new(4, 0, 0, 3, 8000, 8000);
        assert_eq!((cfg.depth, cfg.ioc_every), (8, 4));
        let mut s = InStream::new(ProducerRing::new(&mut mem[..], 0x6000).unwrap(), cfg, 3);
        let mut bufs = Bufs::new(9, 4);
        assert_eq!(s.fill(&mut bufs), 8);
        let mut hc = Hc::new(0x6000, 1, 3);
        hc.empty_code = code::RING_OVERRUN;
        let mut got = Vec::new();
        for _ in 0..8 {
            let t = hc.tick(s.ring.mem(), code::SUCCESS);
            let (_, buf, len) = t.td.unwrap();
            assert_eq!(len, 3);
            // 장치가 48.0 (10.14) 를 써 넣음
            let o = bufs.at(buf);
            bufs.mem[o..o + 3].copy_from_slice(&[0, 0, 0x0C]);
            if let Some(e) = t.event
                && let InEvent::Data { slot, len } = s.on_event(&e)
            {
                let mut v = [0u8; 3];
                bufs.read(slot, &mut v[..len]);
                got.push(v);
            }
        }
        assert_eq!(got, vec![[0, 0, 0x0C]; 2]);
        assert_eq!(s.queued(), 0);
        let t = hc.tick(s.ring.mem(), code::SUCCESS);
        assert_eq!(s.on_event(&t.event.unwrap()), InEvent::Overrun);
        assert_eq!(s.overruns, 1);
        assert_eq!(s.fill(&mut bufs), 8);
    }
}
