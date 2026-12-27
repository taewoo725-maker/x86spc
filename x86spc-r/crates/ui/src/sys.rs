//! 시스템 보기(성능) — X86MSX(NEWmsx `shell/src/sysview.rs`)의 "성능" 탭을 옮긴 것:
//! 왼쪽 CPU·메모리·디스크 작은 그래프, 오른쪽 고른 항목의 최근 60초. 값은 앱이 [`Perf`] 에 1초마다 쌓는다.
//! "배치"(책상 그림) 탭은 옮기지 않음.

use core::fmt::Write;

use crate::canvas::{Canvas, Rgb};
use crate::font::{Face, Fonts};
use crate::mswin::*;

/// 기록 칸 수 (1초에 하나)
pub const HIST: usize = 60;
/// 화면에 보이는 일꾼 코어 수
pub const WORKERS: usize = 8;
/// 디스크 접근 기록 줄 수
pub const ROWS: usize = 12;
/// 이 시간(ms) 이상 걸린 접근은 빨강 — 소리 버퍼보다 길다
const IO_SLOW_MS: u32 = 47;

const BLUE: Rgb = [0x6f, 0xa3, 0xff];
const DARK: Rgb = [0x0b, 0x0f, 0x19];
const FAINT: Rgb = [0x5c, 0x64, 0x80];
const ZEBRA: Rgb = [0x1c, 0x22, 0x40];
const CHIP: Rgb = [0x2f, 0x3a, 0x78];
const BAD: Rgb = [0xff, 0x7a, 0x7a];
const CORE_MAIN: Rgb = [0x4b, 0x8b, 0xff];
const ITEM_SEL: Rgb = [0x2f, 0x5e, 0xc4];

/// 최근 값 (% , 오래된 것부터)
#[derive(Clone, Copy)]
pub struct Series {
    v: [u8; HIST],
    n: usize,
}

impl Series {
    pub const EMPTY: Self = Self { v: [0; HIST], n: 0 };

    pub fn push(&mut self, pct: u64) {
        self.v.copy_within(1.., 0);
        self.v[HIST - 1] = pct.min(100) as u8;
        self.n = (self.n + 1).min(HIST);
    }

    fn get(&self) -> &[u8] {
        &self.v[HIST - self.n..]
    }

    fn last(&self) -> u32 {
        u32::from(self.get().last().copied().unwrap_or(0))
    }
}

/// 최근 파일 접근 한 줄
#[derive(Clone, Copy)]
pub struct IoRow {
    pub at_s: u32,
    pub write: bool,
    pub ms: u32,
    pub path: [u8; 40],
    pub plen: u8,
}

impl IoRow {
    pub const EMPTY: Self = Self { at_s: 0, write: false, ms: 0, path: [0; 40], plen: 0 };
}

/// 잰 값
pub struct Perf {
    pub cpu_name: Txt<48>,
    pub tsc_hz: u64,
    /// 본체(에뮬레이터를 돌리는) 코어
    pub main: Series,
    /// 일꾼 코어, 앞의 `workers_n` 개만 씀
    pub workers: [Series; WORKERS],
    pub workers_n: usize,
    /// PC 전체 코어 수 (모르면 0)
    pub logical: u32,
    /// 에뮬레이터 속도 %
    pub speed: u32,
    /// 메모리 (전체, 남음) 바이트
    pub mem: Option<(u64, u64)>,
    pub mem_hist: Series,
    /// 디스크(USB 파일 접근) 활성 시간 %, 지난 1초의 읽기·쓰기, 최근 기록
    pub io: Series,
    pub io_r: u32,
    pub io_w: u32,
    pub rows: [IoRow; ROWS],
    pub rows_n: usize,
    pub temp_c: Option<i32>,
}

impl Perf {
    pub const fn new() -> Self {
        Self {
            cpu_name: Txt::new(),
            tsc_hz: 0,
            main: Series::EMPTY,
            workers: [Series::EMPTY; WORKERS],
            workers_n: 0,
            logical: 0,
            speed: 100,
            mem: None,
            mem_hist: Series::EMPTY,
            io: Series::EMPTY,
            io_r: 0,
            io_w: 0,
            rows: [IoRow::EMPTY; ROWS],
            rows_n: 0,
            temp_c: None,
        }
    }
}

impl Default for Perf {
    fn default() -> Self {
        Self::new()
    }
}

/// 고정 글 칸
struct Tb(Txt<64>);

impl Write for Tb {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.0.push(s);
        Ok(())
    }
}

macro_rules! text {
    ($($a:tt)*) => {{
        let mut t = Tb(Txt::new());
        let _ = write!(t, $($a)*);
        t.0
    }};
}

fn size_text(by: u64) -> Txt<64> {
    if by >= 1 << 30 {
        let x10 = (by * 10) >> 30;
        text!("{}.{} GB", x10 / 10, x10 % 10)
    } else {
        text!("{} MB", by >> 20)
    }
}

/// 막대 그래프: 오른쪽 끝이 지금, 늘 [`HIST`] 칸 너비
fn bars(c: &mut Canvas<'_>, x: u32, y: u32, w: u32, h: u32, a: &[u8], color: Rgb) {
    let bw = (w / HIST as u32).max(1);
    let gap = u32::from(bw > 2);
    for (i, &v) in a.iter().rev().take((w / bw) as usize).enumerate() {
        let bh = h * u32::from(v.min(100)) / 100;
        if bh > 0 {
            rect(c, x + w - bw * (i as u32 + 1), y + h - bh, bw - gap, bh, color);
        }
    }
}

/// 이름(작게) + 값(크게) 몇 개
fn stats(c: &mut Canvas<'_>, f: &Fonts, k: Scale, x: u32, y: u32, w: u32, items: &[(&str, &str, Rgb)]) {
    let p = |v: u32| k.p(v);
    let cw = w / items.len().max(1) as u32;
    for (i, (lab, val, col)) in items.iter().enumerate() {
        let xx = x + i as u32 * cw;
        let max = cw.saturating_sub(p(12));
        f.draw(c, Face::Regular, xx, y, p(16), lab, p(12), MUTED, max);
        f.draw(c, Face::Regular, xx, y + p(18), p(28), val, p(20), *col, max);
    }
}

/// 시스템 보기 창. `sel` 0 CPU · 1 메모리 · 2 디스크
pub fn draw_sys(c: &mut Canvas<'_>, f: &Fonts, sel: usize, v: &Perf) {
    let k = Scale::of(c.width(), c.height());
    let p = |n: u32| k.p(n);
    let t = k.line();
    let w = window(c, f, k, (1100, 690), (0, 0), "시스템 보기", &[("↑/↓", "항목"), ("Esc", "닫기")]);
    let top = w.y + p(52) + p(16);
    let bottom = (w.y + w.h).saturating_sub(p(60));
    let ghz = v.tsc_hz / 10_000_000;
    let clock = text!("{}.{}{} GHz", ghz / 100, ghz / 10 % 10, ghz % 10);

    // 왼쪽 항목 셋
    let (lx, lw) = (w.x + p(19), p(250));
    let names = ["CPU", "메모리", "디스크"];
    for (i, name) in names.iter().enumerate() {
        let ih = p(60);
        let y = top + i as u32 * (ih + p(8));
        let on = i == sel;
        if on {
            rrect(c, lx, y, lw, ih, p(8), ITEM_SEL);
        }
        let (gx, gy, gw, gh) = (lx + p(10), y + p(8), p(76), p(44));
        boxed(c, gx, gy, gw, gh, p(6), t, LINE, DARK);
        let (series, sub) = match i {
            0 => (v.main.get(), text!("{}%  {}", v.main.last(), clock.as_str())),
            1 => (
                v.mem_hist.get(),
                v.mem.map_or_else(|| text!("-"), |(tot, free)| text!("{} / {}", size_text(tot.saturating_sub(free)).as_str(), size_text(tot).as_str())),
            ),
            _ => (v.io.get(), text!("USB {}%", v.io.last())),
        };
        bars(c, gx + t, gy + t, gw - 2 * t, gh - 2 * t, series, if on { CORE_MAIN } else { CHIP });
        let nx = gx + gw + p(12);
        let max = (lx + lw).saturating_sub(nx + p(6));
        f.draw(c, Face::Semi, nx, y + p(11), p(19), name, p(14), TEXT, max);
        f.draw(c, Face::Regular, nx, y + p(31), p(17), sub.as_str(), p(12), if on { TEXT } else { MUTED }, max);
    }

    // 오른쪽
    let rx = lx + lw + p(20);
    let rw = (w.x + w.w).saturating_sub(rx + p(19));
    let tw = f.draw(c, Face::Bold, rx, top, p(26), names[sel.min(2)], p(20), BLUE, rw);
    let side = match sel {
        0 => v.cpu_name.as_str(),
        2 => "USB 메모리 (파일 접근)",
        _ => "",
    };
    let max = rw.saturating_sub(tw + p(16));
    let sw = f.width(Face::Regular, side, p(14)).min(max);
    f.draw(c, Face::Regular, rx + rw - sw, top, p(26), side, p(14), MUTED, max);
    let mut y = top + p(30);
    let label = |c: &mut Canvas<'_>, y: u32, s: &str| {
        f.draw(c, Face::Regular, rx, y, p(16), s, p(12), MUTED, rw);
    };
    match sel {
        1 => {
            let Some((tot, free)) = v.mem else {
                label(c, y, "이 환경에서는 메모리를 읽을 수 없습니다");
                return;
            };
            label(c, y, "메모리 사용률 · 최근 60초");
            y += p(24);
            let gb = bottom.saturating_sub(p(62)).max(y + p(8));
            boxed(c, rx, y, rw, gb - y, p(6), t, LINE, DARK);
            bars(c, rx + t, y + t, rw - 2 * t, (gb - y).saturating_sub(2 * t), v.mem_hist.get(), CORE_MAIN);
            let used = tot.saturating_sub(free);
            let pct = text!("{}%", (used * 100).checked_div(tot).unwrap_or(0));
            stats(c, f, k, rx, gb + p(14), rw, &[
                ("전체", size_text(tot).as_str(), TEXT),
                ("사용 중", size_text(used).as_str(), TEXT),
                ("여유", size_text(free).as_str(), OK),
                ("사용률", pct.as_str(), TEXT),
            ]);
        }
        2 => {
            label(c, y, "USB 활성 시간 · 최근 60초 (파일을 읽고 쓰느라 쓴 시간의 비율)");
            y += p(24);
            let gh = p(150);
            boxed(c, rx, y, rw, gh, p(6), t, LINE, DARK);
            bars(c, rx + t, y + t, rw - 2 * t, gh - 2 * t, v.io.get(), OK);
            y += gh + p(12);
            let rows = &v.rows[..v.rows_n.min(ROWS)];
            let longest = rows.iter().map(|e| e.ms).max().unwrap_or(0);
            stats(c, f, k, rx, y, rw, &[
                ("활성 시간", text!("{}%", v.io.last()).as_str(), TEXT),
                ("읽기/초", text!("{}", v.io_r).as_str(), TEXT),
                ("쓰기/초", text!("{}", v.io_w).as_str(), TEXT),
                ("최근 가장 긴 접근", text!("{longest} ms").as_str(), if longest >= IO_SLOW_MS { BAD } else { TEXT }),
            ]);
            y += p(58);
            label(c, y, "최근 쓰기와 20 ms 넘은 읽기 (47 ms 넘으면 빨강)");
            y += p(22);
            let rh = p(22).max(1);
            let cols = [rx, rx + p(80), rx + p(140), rx + p(240)];
            let widths = [p(72), p(52), p(92), (rx + rw).saturating_sub(cols[3])];
            for (i, head) in ["시각", "구분", "걸린 시간", "파일"].iter().enumerate() {
                f.draw(c, Face::Semi, cols[i], y, rh, head, p(11), MUTED, widths[i]);
            }
            y += rh;
            rect(c, rx, y, rw, t, LINE);
            y += p(2);
            if rows.is_empty() {
                f.draw(c, Face::Regular, rx, y, rh, "아직 기록이 없습니다", p(12), MUTED, rw);
            }
            for e in rows.iter().rev() {
                if y + rh > bottom {
                    break;
                }
                let path = core::str::from_utf8(&e.path[..usize::from(e.plen).min(40)]).unwrap_or("");
                let (at, ms) = (text!("{} s", e.at_s), text!("{} ms", e.ms));
                let slow = if e.ms >= IO_SLOW_MS { BAD } else { TEXT };
                for (i, (s, col)) in [(at.as_str(), TEXT), (if e.write { "쓰기" } else { "읽기" }, TEXT), (ms.as_str(), slow), (path, TEXT)].iter().enumerate() {
                    f.draw(c, Face::Regular, cols[i], y, rh, s, p(12), *col, widths[i]);
                }
                y += rh;
            }
        }
        _ => {
            label(c, y, "코어별 사용률 · 최근 60초");
            y += p(26);
            let gb = bottom.saturating_sub(p(48 + 40)).max(y + p(8));
            let used = 1 + v.workers_n.min(WORKERS);
            let total = (v.logical as usize).max(used).clamp(1, 24);
            let cols = match total {
                0..=2 => total,
                3..=6 => 3,
                7..=12 => 4,
                _ => 5,
            };
            let rows = total.div_ceil(cols);
            let cg = p(6);
            let cw = rw.saturating_sub((cols as u32 - 1) * cg) / cols as u32;
            let ch = ((gb - y).saturating_sub((rows as u32 - 1) * cg) / rows as u32).min(p(96));
            let mut sum = 0;
            for i in 0..total {
                let cx = rx + (i % cols) as u32 * (cw + cg);
                let cy = y + (i / cols) as u32 * (ch + cg);
                if i >= used {
                    boxed(c, cx, cy, cw, ch, p(6), t, LINE, ZEBRA);
                    f.draw(c, Face::Regular, cx + p(8), cy + p(6), p(16), "안 씀", p(12), FAINT, cw.saturating_sub(p(16)));
                    continue;
                }
                let s = if i == 0 { &v.main } else { &v.workers[i - 1] };
                sum += s.last();
                boxed(c, cx, cy, cw, ch, p(6), t, LINE, DARK);
                let gh = ch.saturating_sub(p(30)).min(p(38));
                bars(c, cx + p(6), cy + ch.saturating_sub(p(6) + gh), cw.saturating_sub(p(12)), gh, s.get(), if i == 0 { CORE_MAIN } else { OK });
                let lab = if i == 0 { text!("코어 1 (본체)") } else { text!("코어 {}", i + 1) };
                let pt = text!("{}%", s.last());
                let pw = f.width(Face::Semi, pt.as_str(), p(12));
                f.draw(c, Face::Regular, cx + p(8), cy + p(6), p(16), lab.as_str(), p(12), TEXT, cw.saturating_sub(pw + p(20)));
                f.draw(c, Face::Semi, cx + cw.saturating_sub(pw + p(8)), cy + p(6), p(16), pt.as_str(), p(12), TEXT, pw);
            }
            let ly = y + rows as u32 * (ch + cg) + p(6);
            rect(c, rx, ly + p(3), p(10), p(10), CORE_MAIN);
            let mut x2 = rx + p(16);
            x2 += f.draw(c, Face::Regular, x2, ly, p(16), "SPC 본체", p(12), MUTED, rw) + p(18);
            if used > 1 {
                rect(c, x2, ly + p(3), p(10), p(10), OK);
                f.draw(c, Face::Regular, x2 + p(16), ly, p(16), "일꾼 코어", p(12), MUTED, (rx + rw).saturating_sub(x2 + p(16)));
            }
            let temp = v.temp_c.map_or_else(|| text!("-"), |t| text!("{t} °C"));
            stats(c, f, k, rx, ly + p(28), rw, &[
                ("쓰는 코어 평균", text!("{}%", sum / used as u32).as_str(), TEXT),
                ("기준 속도", clock.as_str(), TEXT),
                ("SPC 속도", text!("{}%", v.speed).as_str(), OK),
                ("코어 / 쓰는 코어", text!("{total} / {used}").as_str(), TEXT),
                ("CPU 온도", temp.as_str(), TEXT),
            ]);
        }
    }
}
