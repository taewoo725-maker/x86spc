// made in Kim.T.W. 수정일 : 2026-11-29
//! 호스트(PC) 구현: `std` 스레드를 일꾼으로 쓴다. 시험·개발용 — UEFI 구현과 같은 [`Pool`] API.

use crate::{MAX_WORKERS, Pool, TIERS, Waiter};
use core::sync::atomic::{AtomicU64, Ordering};
use hal::BspToken;
use std::thread::JoinHandle;

/// 잠깐 돌다가 양보한다 (호스트에는 MWAIT 가 없다).
pub struct HostWaiter;

impl Waiter for HostWaiter {
    fn wait(&self, word: &AtomicU64, old: u64) {
        for _ in 0..200 {
            if word.load(Ordering::Acquire) != old {
                return;
            }
            core::hint::spin_loop();
        }
        std::thread::yield_now();
    }
}

static HOST_WAITER: HostWaiter = HostWaiter;

/// 일꾼 스레드 묶음.
pub struct HostPool {
    pool: &'static Pool,
    threads: Vec<JoinHandle<()>>,
}

impl HostPool {
    /// 일꾼 `workers`개를 띄운다(0이면 메인 혼자). 풀은 한 번 잡아 끝까지 둔다(부팅 때 할당 허용).
    pub fn start(workers: usize) -> Self {
        Self::start_with(workers, 0)
    }

    /// 보통 일꾼 `workers`개 + "메인의 짝 스레드" 등급 일꾼 `siblings`개 (시험용).
    pub fn start_with(workers: usize, siblings: usize) -> Self {
        Self::start_tiered([workers, 0, 0, siblings])
    }

    /// 등급별 일꾼 수(`counts[k]` = 등급 k, [`crate::tier`])대로 띄운다 — UEFI 의 코어 고르기를 흉내 내는 시험용.
    /// UEFI 구현과 같은 순서: 앞 등급이 모두 들어온 뒤 다음 등급의 첫 번호를 정하고 띄운다.
    pub fn start_tiered(counts: [usize; TIERS]) -> Self {
        let pool: &'static Pool = Box::leak(Box::new(Pool::new()));
        let total: usize = counts.iter().sum();
        pool.set_launched(total);
        let spawn = |i: usize| {
            std::thread::Builder::new()
                .name(format!("rt-worker{i}"))
                .spawn(move || pool.worker_main(&HOST_WAITER))
                .expect("spawn worker")
        };
        let mut threads: Vec<JoinHandle<()>> = Vec::with_capacity(total);
        let mut next = 0usize;
        for (k, &c) in counts.iter().enumerate() {
            if c == 0 {
                continue;
            }
            pool.set_tier_start(k, next);
            threads.extend((next..next + c).map(spawn));
            next += c;
            while pool.workers_started() < next.min(MAX_WORKERS) {
                std::thread::yield_now();
            }
        }
        Self { pool, threads }
    }

    pub fn pool(&self) -> &'static Pool {
        self.pool
    }

    /// [`Pool::par_each_mut`] 를 메인 스레드 열쇠 없이 (호스트 시험·측정용 — 안전한 겉모습).
    pub fn par_each_mut<T: Send>(&self, items: &mut [T], f: &(dyn Fn(usize, &mut T) + Sync)) {
        // SAFETY: 호스트 시험에서 메인 스레드가 부른다.
        let t = unsafe { BspToken::new() };
        self.pool.par_each_mut(&t, items, f);
    }

    /// [`Pool::join`] 을 메인 스레드 열쇠 없이 (호스트 시험·측정용).
    pub fn join<R>(&self, slot: usize, job: &mut (dyn FnMut() + Send), main: impl FnOnce() -> R) -> R {
        // SAFETY: 호스트 시험에서 메인 스레드가 부른다.
        let t = unsafe { BspToken::new() };
        self.pool.join(&t, slot, job, main)
    }

    /// 모든 일꾼을 끝내고 기다린다. 모두 끝났으면 true.
    pub fn shutdown(self) -> bool {
        // SAFETY: 호스트 시험에서 메인 스레드가 부른다.
        let t = unsafe { BspToken::new() };
        self.pool.stop(&t, 0);
        let mut ok = true;
        for h in self.threads {
            ok &= h.join().is_ok();
        }
        ok && self.pool.stop(&t, 1)
    }
}
