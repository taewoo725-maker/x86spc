//! 시스템 보기에 보일 값을 1초마다 잼 (창이 닫혀 있어도 쌓아 두어 열면 지난 1분이 보임)

use hal::BspToken;

pub struct Meter {
    mem_map: &'static mut [u8],
    /// 이번 1초의 시작, 그 사이 쉰 시간, 돌린 프레임
    start: u64,
    idle: u64,
    frames: u64,
    snap: Option<rt_sched::stats::Snapshot>,
    io_prev: Option<io_boot::iostat::Totals>,
    /// 열 막기 클럭 상한 (0 = 없음)
    cap: u32,
    seconds: u32,
}

impl Meter {
    pub fn new(t: &BspToken, tsc_hz: u64, v: &mut ui::Perf) -> Option<Self> {
        let mem_map = hal::uefi::alloc_pages(t, 64 << 10, false)?;
        let mut name = [0u8; 48];
        let n = hal::cpuinfo::brand_string(&mut name);
        v.cpu_name.push(core::str::from_utf8(&name[..n]).unwrap_or("").trim());
        v.tsc_hz = tsc_hz;
        v.logical = crate::app::CPUS.load(core::sync::atomic::Ordering::Relaxed);
        Some(Self { mem_map, start: hal::time::tsc(), idle: 0, frames: 0, snap: None, io_prev: None, cap: 0, seconds: 0 })
    }

    pub fn frame(&mut self) {
        self.frames += 1;
    }

    pub fn idle(&mut self, dt: u64) {
        self.idle += dt;
    }

    /// 1초가 지났으면 `v` 에 한 칸 보태고 참. `period` = 한 프레임의 TSC 틱
    pub fn tick(&mut self, t: &BspToken, period: u64, v: &mut ui::Perf) -> bool {
        let now = hal::time::tsc();
        let dt = now.wrapping_sub(self.start);
        if dt < v.tsc_hz {
            return false;
        }
        v.main.push(dt.saturating_sub(self.idle) * 100 / dt);
        v.speed = (self.frames * period * 100 / dt) as u32;
        (self.start, self.idle, self.frames) = (now, 0, 0);
        // 열 막기 (X86MSX 와 같음): 뜨거우면 클럭 상한을 내림. 온도를 읽을 수 있는 Intel 실기에서만 함
        let cap = hal::uefi::heat_guard();
        if cap != self.cap || self.seconds.is_multiple_of(60) {
            crate::bootlog::serial(format_args!("heat: temp {:?} C cap {cap}", hal::uefi::read_core_temp_c()));
            self.cap = cap;
        }
        self.seconds = self.seconds.wrapping_add(1);
        v.temp_c = hal::uefi::read_amd_tctl_mc().map(|a| (a.tctl_mc + 500) / 1000).or_else(hal::uefi::read_core_temp_c);
        v.mem = hal::uefi::memory_totals(t, self.mem_map);
        if let Some((tot, free)) = v.mem {
            v.mem_hist.push((tot.saturating_sub(free) * 100).checked_div(tot).unwrap_or(0));
        }
        let snap = crate::app::POOL.snapshot();
        if let Some(prev) = self.snap.as_ref() {
            let u = snap.usage_since(prev);
            v.workers_n = u.workers.min(ui::SYS_WORKERS);
            for (i, s) in v.workers.iter_mut().enumerate().take(v.workers_n) {
                s.push(u64::from(u.worker_permille[i] / 10));
            }
        }
        self.snap = Some(snap);
        let io = io_boot::iostat::totals();
        if let Some(p) = self.io_prev {
            v.io.push(io.busy_tsc.saturating_sub(p.busy_tsc).saturating_mul(100) / dt);
            v.io_r = io.reads.wrapping_sub(p.reads);
            v.io_w = io.writes.wrapping_sub(p.writes);
        }
        self.io_prev = Some(io);
        let mut ents = [io_boot::iostat::Entry { at: 0, dur: 0, write: false, path: [0; 40], plen: 0 }; io_boot::iostat::RING_N];
        let n = io_boot::iostat::recent(&mut ents).min(ui::SYS_ROWS);
        for (o, e) in v.rows.iter_mut().zip(&ents[..n]) {
            *o = ui::IoRow {
                at_s: (e.at / v.tsc_hz) as u32,
                write: e.write,
                ms: (e.dur / (v.tsc_hz / 1000).max(1)) as u32,
                path: e.path,
                plen: e.plen as u8,
            };
        }
        v.rows_n = n;
        true
    }
}
