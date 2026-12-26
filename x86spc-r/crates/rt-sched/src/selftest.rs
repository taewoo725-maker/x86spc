// made in Kim.T.W. 수정일 : 2026-11-24
//! RT1 시험 묶음 — 호스트(스레드)와 UEFI(코어)에서 **같은 코드**로 돌린다(§8-4 RT1 합격 기준 ①).
//!
//! 1. par_for: 모든 항목이 정확히 한 번, 합계 정확 (50회 반복)
//! 2. Task: 마감 프레임 계약 — 결과가 늘 맞고, 각 Task 가 맡긴 횟수만큼 정확히 실행됨
//! 3. 속도 조절(백프레셔): 느린 읽는 쪽 → 쓰는 쪽이 "가득 참"을 보고 기다림, 순서·누락 없음 (일꾼 1개 이상)
//! 4. 취소: 맡긴 직후 거두면 실행은 0번 또는 1번, 남는 것 없음
//! 5. 일꾼 수 줄이기: 한도 밖 일꾼은 일을 받지 않음 (일꾼 2개 이상)
//! 6. 버퍼 넘김(버퍼 풀 + 반환 링): 메인이 채운 프레임을 일꾼이 순서대로 받고, 버퍼가 섞이지 않음 (일꾼 1개 이상)
//! 7. 등급 양보: 좋은 등급(다른 물리 코어)의 일꾼이 한가하면 낮은 등급(E·SMT·메인의 짝)은 Task 를 안 잡고,
//!    좋은 등급이 모두 바쁠 때만 잡음 (등급이 둘 이상일 때)
//!
//! `checksum`은 1·2의 결과로 만든다 — 일꾼 수와 관계없이 같아야 한다(결정성).
//! 정적 자리를 쓰므로 한 번에 하나만 돌린다.

use crate::bufpool::{BufPool, Reader};
use crate::ring::{Consumer, SpscRing};
use crate::{Class, Collect, DueFrame, MAX_WORKERS, Pool, T_IDLE, T_RUNNING, Task};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use hal::BspToken;

/// 결과 보고.
#[derive(Debug, Clone, Copy, Default)]
pub struct Report {
    pub workers: usize,
    pub par_once: bool,
    pub par_sum: bool,
    pub tasks_correct: bool,
    pub tasks_run_once: bool,
    pub tasks_posted: u64,
    pub task_fallback: u64,
    pub task_late_waits: u64,
    pub worker_tasks: u64,
    /// None = 일꾼이 없어 건너뜀
    pub backpressure: Option<bool>,
    pub full_events: u64,
    pub cancel_ok: bool,
    pub cancelled_before_run: u64,
    /// None = 일꾼이 2개 미만이라 건너뜀
    pub reduce_ok: Option<bool>,
    /// None = 일꾼이 없어 건너뜀
    pub framebuf: Option<bool>,
    /// 쓰는 쪽(메인)이 빈 버퍼가 없어 기다린 횟수
    pub framebuf_waits: u64,
    /// None = 등급이 하나뿐이라 건너뜀
    pub tier_yield: Option<bool>,
    /// 진단: (A 에서 낮은 등급이 잡은 수 — 0이어야 함, B 에서 낮은 등급이 잡은 수 — 1이어야 함)
    pub tier_yield_detail: (u64, u64),
    pub checksum: u64,
}

impl Report {
    pub fn all_pass(&self) -> bool {
        self.par_once
            && self.par_sum
            && self.tasks_correct
            && self.tasks_run_once
            && self.backpressure != Some(false)
            && self.cancel_ok
            && self.reduce_ok != Some(false)
            && self.framebuf != Some(false)
            && self.tier_yield != Some(false)
    }
}

fn mix(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^ (x >> 33)
}

// ------------------------------------------------------------ 1. par_for
// Miri(동시성·UB 검사기)는 수천 배 느리므로 검사 중에는 양만 줄인다(시험 내용은 같음).
const PAR_N: usize = if cfg!(miri) { 64 } else { 4096 };
const PAR_ROUNDS: u32 = if cfg!(miri) { 3 } else { 50 };
static PAR_HITS: [AtomicU32; PAR_N] = [const { AtomicU32::new(0) }; PAR_N];
static PAR_OUT: [AtomicU64; PAR_N] = [const { AtomicU64::new(0) }; PAR_N];

fn item_value(i: usize, round: u32) -> u64 {
    let mut h = i as u64 ^ (u64::from(round) << 32);
    for _ in 0..32 {
        h = mix(h);
    }
    h
}

fn test_par(pool: &Pool, t: &BspToken, r: &mut Report) -> u64 {
    for h in &PAR_HITS {
        h.store(0, Ordering::Relaxed);
    }
    let (mut ok_sum, mut checksum) = (true, 0u64);
    for round in 0..PAR_ROUNDS {
        pool.par_for(t, PAR_N, 16, &|i| {
            PAR_HITS[i].fetch_add(1, Ordering::Relaxed);
            PAR_OUT[i].store(item_value(i, round), Ordering::Relaxed);
        });
        let got = PAR_OUT.iter().fold(0u64, |a, v| a.wrapping_add(v.load(Ordering::Relaxed)));
        let want = (0..PAR_N).fold(0u64, |a, i| a.wrapping_add(item_value(i, round)));
        ok_sum &= got == want;
        checksum = mix(checksum ^ got);
    }
    r.par_once = PAR_HITS.iter().all(|h| h.load(Ordering::Relaxed) == PAR_ROUNDS);
    r.par_sum = ok_sum;
    checksum
}

// ------------------------------------------------------------ 2. Task 마감 계약
type In = [u32; 16];
fn heavy(i: &In, o: &mut u64) {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    const HEAVY_ROUNDS: u64 = if cfg!(miri) { 2 } else { 1500 };
    for round in 0..HEAVY_ROUNDS {
        for &x in i {
            h = (h ^ (u64::from(x) + round)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    *o = h;
}
const NT: usize = 8;
static TASKS: [Task<In, u64>; NT] = [const { Task::new(heavy, [0; 16], 0) }; NT];

fn input_for(frame: u64, k: usize) -> In {
    let mut a = [0u32; 16];
    for (j, v) in a.iter_mut().enumerate() {
        *v = mix(frame * 131 + k as u64 * 17 + j as u64) as u32;
    }
    a
}

fn test_tasks(pool: &'static Pool, t: &BspToken, r: &mut Report) -> u64 {
    let runs0: [u64; NT] = core::array::from_fn(|k| TASKS[k].runs());
    let mut posted = [0u64; NT];
    let mut inputs = [[0u32; 16]; NT];
    let mut in_flight = [false; NT];
    let mut ok = true;
    let mut checksum = 0u64;
    const FRAMES: u64 = if cfg!(miri) { 8 } else { 200 };
    for frame in 0..FRAMES + 4 {
        // 받기 (마감 프레임이면 늘 Ready)
        for k in 0..NT {
            if !in_flight[k] {
                continue;
            }
            match pool.collect(t, &TASKS[k], frame) {
                Collect::Ready(out) => {
                    let mut want = 0u64;
                    heavy(&inputs[k], &mut want);
                    ok &= *out == want;
                    checksum = mix(checksum ^ *out ^ frame);
                    in_flight[k] = false;
                }
                Collect::NotYet => {}
                Collect::NotPosted => ok = false,
            }
        }
        // 맡기기
        if frame < FRAMES {
            for k in 0..NT {
                if in_flight[k] {
                    continue;
                }
                let inp = input_for(frame, k);
                if TASKS[k].with_input(|i| *i = inp).is_err() {
                    ok = false;
                    continue;
                }
                inputs[k] = inp;
                let class = [Class::RealTime, Class::Normal, Class::Background][k % 3];
                let due = DueFrame(frame + 1 + (k as u64 % 3));
                if pool.post(t, &TASKS[k], class, due).is_ok() {
                    posted[k] += 1;
                    in_flight[k] = true;
                } else {
                    ok = false;
                }
            }
        }
    }
    r.tasks_correct = ok && in_flight.iter().all(|f| !f);
    r.tasks_run_once = (0..NT).all(|k| TASKS[k].runs() - runs0[k] == posted[k]);
    r.tasks_posted = posted.iter().sum();
    checksum
}

// ------------------------------------------------------------ 3. 속도 조절 (백프레셔)
const BP_COUNT: u64 = if cfg!(miri) { 300 } else { 20_000 };
const BP_SLOW: u32 = if cfg!(miri) { 2 } else { 200 };
static BP_RING: SpscRing<u64, 64> = SpscRing::new();
/// 쓰는 쪽이 "가득 참"을 한 번이라도 봤는지. 읽는 쪽은 이것을 본 뒤에야 읽기 시작한다 →
/// 실행 순서(코어 속도·스케줄)와 상관없이 가득 참이 반드시 한 번은 일어난다(2026-11-24, Miri 시드 7에서 드러남).
static BP_FULL_SEEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Default)]
struct BpOut {
    received: u64,
    errors: u64,
}
fn bp_consume(c: &Option<Consumer<'static, u64, 64>>, o: &mut BpOut) {
    let Some(c) = c else {
        o.errors += 1;
        return;
    };
    *o = BpOut::default();
    while !BP_FULL_SEEN.load(Ordering::Acquire) {
        core::hint::spin_loop();
    }
    while o.received < BP_COUNT {
        if let Some(v) = c.pop() {
            if v != o.received {
                o.errors += 1;
            }
            o.received += 1;
            // 읽는 쪽을 일부러 느리게
            let mut x = v;
            for _ in 0..BP_SLOW {
                x = mix(x);
            }
            core::hint::black_box(x);
        } else {
            core::hint::spin_loop();
        }
    }
}
static BP_TASK: Task<Option<Consumer<'static, u64, 64>>, BpOut> = Task::new(bp_consume, None, BpOut { received: 0, errors: 0 });

fn test_backpressure(pool: &'static Pool, t: &BspToken, r: &mut Report) {
    if pool.workers_active() == 0 {
        r.backpressure = None;
        return;
    }
    let Some((p, c)) = BP_RING.split() else {
        r.backpressure = Some(false);
        return;
    };
    // 읽는 쪽이 일을 시작하기 전에 내려 둔다(지난 실행의 true 가 남아 있으면 문이 그냥 열림).
    BP_FULL_SEEN.store(false, Ordering::Release);
    if BP_TASK.with_input(|i| *i = Some(c)).is_err() || pool.post(t, &BP_TASK, Class::Background, DueFrame(1)).is_err() {
        r.backpressure = Some(false);
        return;
    }
    // 일꾼이 잡을 때까지 기다림 (못 잡으면 메인이 읽는 쪽을 돌리게 되어 교착 → 거둠)
    let mut picked = false;
    for _ in 0..200_000_000u64 {
        if BP_TASK.hdr.state.load(Ordering::Acquire) == T_RUNNING {
            picked = true;
            break;
        }
        core::hint::spin_loop();
    }
    if !picked {
        pool.cancel(t, &BP_TASK);
        let _ = BP_TASK.with_input(|i| *i = None);
        r.backpressure = Some(false);
        return;
    }
    let mut full = 0u64;
    for v in 0..BP_COUNT {
        while p.push(v).is_err() {
            full += 1;
            BP_FULL_SEEN.store(true, Ordering::Release);
            core::hint::spin_loop();
        }
    }
    let ok = match pool.collect(t, &BP_TASK, 1) {
        Collect::Ready(out) => out.received == BP_COUNT && out.errors == 0,
        _ => false,
    };
    drop(p);
    let _ = BP_TASK.with_input(|i| *i = None); // 읽는 쪽 손잡이 놓기 → 링 다시 나눌 수 있음
    r.full_events = full;
    r.backpressure = Some(ok && full > 0);
}

// ------------------------------------------------------------ 4. 취소
fn test_cancel(pool: &'static Pool, t: &BspToken, r: &mut Report) {
    let runs0: [u64; NT] = core::array::from_fn(|k| TASKS[k].runs());
    let mut ok = true;
    for (k, task) in TASKS.iter().enumerate() {
        let inp = input_for(9999, k);
        ok &= task.with_input(|i| *i = inp).is_ok();
        ok &= pool.post(t, task, Class::Normal, DueFrame(u64::MAX)).is_ok();
    }
    for task in &TASKS {
        pool.cancel(t, task);
    }
    let mut before = 0u64;
    for (k, task) in TASKS.iter().enumerate() {
        let d = task.runs() - runs0[k];
        ok &= d <= 1;
        if d == 0 {
            before += 1;
        }
        ok &= task.hdr.state.load(Ordering::Acquire) == T_IDLE;
        ok &= matches!(pool.collect(t, task, u64::MAX), Collect::NotPosted);
    }
    ok &= pool.tasks.iter().all(|s| s.load(Ordering::Acquire).is_null());
    r.cancel_ok = ok;
    r.cancelled_before_run = before;
}

// ------------------------------------------------------------ 5. 일꾼 수 줄이기
fn test_reduce(pool: &'static Pool, t: &BspToken, r: &mut Report) {
    let n = pool.workers_started().min(MAX_WORKERS);
    if n < 2 {
        r.reduce_ok = None;
        return;
    }
    let applied = pool.set_active_workers(t, 1, 2_000_000_000);
    let snap = |id: usize| {
        let s = pool.worker_stats(id).unwrap();
        (s.items.load(Ordering::Acquire), s.tasks.load(Ordering::Acquire))
    };
    let before: [(u64, u64); MAX_WORKERS] = core::array::from_fn(|id| if id < n { snap(id) } else { (0, 0) });
    let mut dummy = Report::default();
    let _ = test_par(pool, t, &mut dummy);
    let _ = test_tasks(pool, t, &mut dummy);
    let others_idle = (1..n).all(|id| snap(id) == before[id]);
    let restored = pool.set_active_workers(t, MAX_WORKERS, 2_000_000_000);
    r.reduce_ok = Some(applied && others_idle && restored && dummy.par_once && dummy.tasks_correct);
}

// ------------------------------------------------------------ 6. 버퍼 넘김 (버퍼 풀 + 반환 링)
const FB_LEN: usize = if cfg!(miri) { 8 } else { 512 };
const FB_FRAMES: u64 = if cfg!(miri) { 60 } else { 5_000 };
type Frame = [u64; FB_LEN];
static FB_POOL: BufPool<Frame, 3> = BufPool::new([0; FB_LEN]);

#[derive(Clone, Copy, Default)]
struct FbOut {
    frames: u64,
    errors: u64,
}

fn frame_word(g: u64, i: usize) -> u64 {
    mix(g ^ ((i as u64) << 40))
}

/// 일꾼 쪽: 프레임을 **내보낸 순서대로 빠짐없이** 받아(take) 내용이 그 세대 것인지 확인한다.
fn fb_consume(r: &Option<Reader<'static, Frame, 3>>, o: &mut FbOut) {
    let Some(r) = r else {
        o.errors += 1;
        return;
    };
    *o = FbOut::default();
    let mut want = 1u64;
    while want <= FB_FRAMES {
        if let Some(b) = r.take() {
            let g = b.generation();
            if g != want || !b.iter().enumerate().all(|(i, &x)| x == frame_word(g, i)) {
                o.errors += 1;
            }
            want = g + 1;
            o.frames += 1;
        } else {
            core::hint::spin_loop();
        }
    }
}
static FB_TASK: Task<Option<Reader<'static, Frame, 3>>, FbOut> = Task::new(fb_consume, None, FbOut { frames: 0, errors: 0 });

/// Task 가 일꾼에게 잡힐 때까지 기다린다(못 잡히면 false — 메인이 읽는 쪽을 돌리면 교착이므로 거둬야 함).
fn wait_picked<I: Send, O: Send>(task: &Task<I, O>) -> bool {
    for _ in 0..200_000_000u64 {
        if task.hdr.state.load(Ordering::Acquire) == T_RUNNING {
            return true;
        }
        core::hint::spin_loop();
    }
    false
}

fn test_framebuf(pool: &'static Pool, t: &BspToken, r: &mut Report) {
    if pool.workers_active() == 0 {
        r.framebuf = None;
        return;
    }
    let Some((w, rd)) = FB_POOL.split() else {
        r.framebuf = Some(false);
        return;
    };
    if FB_TASK.with_input(|i| *i = Some(rd)).is_err() || pool.post(t, &FB_TASK, Class::RealTime, DueFrame(1)).is_err() {
        r.framebuf = Some(false);
        return;
    }
    if !wait_picked(&FB_TASK) {
        pool.cancel(t, &FB_TASK);
        let _ = FB_TASK.with_input(|i| *i = None);
        r.framebuf = Some(false);
        return;
    }
    let mut waits = 0u64;
    for g in 1..=FB_FRAMES {
        loop {
            if let Some(mut b) = w.acquire() {
                b.iter_mut().enumerate().for_each(|(i, x)| *x = frame_word(g, i));
                w.publish(b, g);
                break;
            }
            waits += 1;
            core::hint::spin_loop();
        }
    }
    let ok = match pool.collect(t, &FB_TASK, 1) {
        Collect::Ready(out) => out.frames == FB_FRAMES && out.errors == 0,
        _ => false,
    };
    drop(w);
    let _ = FB_TASK.with_input(|i| *i = None); // 읽는 쪽 손잡이 놓기 → 다음 실행에서 다시 나눌 수 있음
    r.framebuf = Some(ok);
    r.framebuf_waits = waits;
}

// ------------------------------------------------------------ 7. 등급 양보
fn light(i: &u64, o: &mut u64) {
    *o = mix(*i);
}
static SIB_TASK: Task<u64, u64> = Task::new(light, 0, 0);

const MAX_HOLD: usize = 8;
static HOLD_RELEASE: AtomicBool = AtomicBool::new(false);
/// 메인이 놓아줄 때까지 일꾼 하나를 붙잡아 두는 일. 못 풀려나면(시간 초과) 출력 0.
fn hold(_: &u64, o: &mut u64) {
    for _ in 0..4_000_000_000u64 {
        if HOLD_RELEASE.load(Ordering::Acquire) {
            *o = 1;
            return;
        }
        core::hint::spin_loop();
    }
    *o = 0;
}
static HOLDS: [Task<u64, u64>; MAX_HOLD] = [const { Task::new(hold, 0, 0) }; MAX_HOLD];

/// Task 가 누군가에게 잡힐 때까지(맡김 상태를 벗어날 때까지) 기다린다.
fn wait_not_posted<I: Send, O: Send>(task: &Task<I, O>) -> bool {
    for _ in 0..2_000_000_000u64 {
        if task.hdr.state.load(Ordering::Acquire) != crate::T_POSTED {
            return true;
        }
        core::hint::spin_loop();
    }
    false
}

fn task_counts(pool: &Pool, from: usize, to: usize) -> u64 {
    (from..to).map(|id| pool.worker_stats(id).map_or(0, |s| s.tasks.load(Ordering::Acquire))).sum()
}

// 집계: 일꾼은 Task 집계를 DONE 보다 먼저 올리므로, collect 가 Ready 를 준 뒤에는 집계가 이미 맞다(기다릴 필요 없음).
// 낮은 등급이 잡았다가 되돌린 Task 는 메인이 마감에 직접 할 수 있다 — 그래서 "일꾼 전체 집계"가 아니라
// "낮은 등급이 한 수"만 본다.
fn test_tier_yield(pool: &'static Pool, t: &BspToken, r: &mut Report) {
    let n = pool.workers_started().min(MAX_WORKERS);
    // from = 좋은 등급(0)이 아닌 첫 일꾼 번호. 그 앞은 좋은 등급, 그 뒤는 양보해야 하는 등급.
    let Some(from) = pool.yield_boundary() else {
        r.tier_yield = None;
        return;
    };
    if from == 0 || from >= n {
        r.tier_yield = None;
        return;
    }
    let mut ok = true;
    let base_sib = task_counts(pool, from, n);

    // A. 좋은 등급 일꾼이 한가할 때 하나씩 맡기면 낮은 등급은 하나도 안 잡는다.
    const ROUNDS: u64 = if cfg!(miri) { 10 } else { 300 };
    for k in 0..ROUNDS {
        ok &= SIB_TASK.with_input(|i| *i = k).is_ok();
        ok &= pool.post(t, &SIB_TASK, Class::Normal, DueFrame(1)).is_ok();
        ok &= wait_not_posted(&SIB_TASK);
        match pool.collect(t, &SIB_TASK, 1) {
            Collect::Ready(out) => ok &= *out == mix(k),
            _ => ok = false,
        }
    }
    let sib_a = task_counts(pool, from, n) - base_sib;
    ok &= sib_a == 0;
    r.tier_yield_detail.0 = sib_a;

    // B. 좋은 등급 일꾼을 모두 붙잡아 두면(바쁨) 낮은 등급이 잡는다. 좋은 등급이 8개를 넘으면 건너뜀.
    if from <= MAX_HOLD {
        HOLD_RELEASE.store(false, Ordering::Release);
        for h in &HOLDS[..from] {
            ok &= pool.post(t, h, Class::Background, DueFrame(1)).is_ok();
            ok &= wait_not_posted(h);
        }
        let before = task_counts(pool, from, n);
        ok &= SIB_TASK.with_input(|i| *i = 77).is_ok();
        ok &= pool.post(t, &SIB_TASK, Class::Normal, DueFrame(1)).is_ok();
        ok &= wait_not_posted(&SIB_TASK);
        match pool.collect(t, &SIB_TASK, 1) {
            Collect::Ready(out) => ok &= *out == mix(77),
            _ => ok = false,
        }
        HOLD_RELEASE.store(true, Ordering::Release);
        for h in &HOLDS[..from] {
            match pool.collect(t, h, 1) {
                Collect::Ready(out) => ok &= *out == 1,
                _ => ok = false,
            }
        }
        let sib_b = task_counts(pool, from, n) - before;
        r.tier_yield_detail.1 = sib_b;
        ok &= sib_b == 1;
    }
    r.tier_yield = Some(ok);
}

/// 전부 돌린다.
pub fn run_all(pool: &'static Pool, t: &BspToken) -> Report {
    let mut r = Report { workers: pool.workers_active(), ..Report::default() };
    let before = pool.totals();
    let c1 = test_par(pool, t, &mut r);
    let c2 = test_tasks(pool, t, &mut r);
    let mid = pool.totals();
    r.task_fallback = mid.task_fallback - before.task_fallback;
    r.task_late_waits = mid.task_late_waits - before.task_late_waits;
    r.worker_tasks = mid.worker_tasks - before.worker_tasks;
    r.checksum = mix(c1 ^ mix(c2));
    test_backpressure(pool, t, &mut r);
    test_cancel(pool, t, &mut r);
    test_reduce(pool, t, &mut r);
    test_framebuf(pool, t, &mut r);
    test_tier_yield(pool, t, &mut r);
    r
}
