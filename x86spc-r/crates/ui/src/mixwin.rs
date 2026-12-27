//! X86MSX(NEWmsx `shell/src/mixwin.rs`)의 믹서 창을 옮긴 것 — 색만 X86SPC 것. 채널은 이 에뮬레이터에 있는 음원(PSG, X1 turbo 의 FM, SPC 의 테이프 소리, 디스크 접근 소리)과 마스터.
//!
//! 키: ←→ 채널 고르기(돌아감) · ↑ 음량 +5(끔 풀림) · ↓ −5 · Space·Enter 끄기/켜기 · `[` `]` `\` 좌우(스피커 보정 단추에서는 세기) · Esc 닫기.
//! 창이 떠 있어도 기계는 계속 돌고, 바꾼 값은 바로 소리에 쓰인다. 마우스로 다루는 것은 옮기지 않음(이 앱에는 마우스 포인터가 없음).

use crate::Key;
use crate::canvas::{ACC, BLUE, CHIP, Canvas, FAINT, LINE, MUTED, ON_ACC, RED, SHADOW, HEADBG, Scale, TEXT};
use crate::font::{Face, Fonts};
use crate::mswin::{Txt, boxed, window};
use crate::uimix as um;

/// 채널
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ch {
    Psg,
    Fm,
    Tape,
    Disk,
    Hard,
}

impl Ch {
    pub const N: usize = 5;
    pub const ALL: [Ch; Ch::N] = [Ch::Psg, Ch::Fm, Ch::Tape, Ch::Disk, Ch::Hard];

    pub fn name(self) -> &'static str {
        match self {
            Ch::Psg => "PSG",
            Ch::Fm => "FM (YM2151)",
            Ch::Tape => "테이프 소리",
            Ch::Disk => "디스크 소리",
            Ch::Hard => "하드 소리",
        }
    }

    fn short(self) -> &'static str {
        match self {
            Ch::Psg => "PSG",
            Ch::Fm => "FM",
            Ch::Tape => "TAPE",
            Ch::Disk => "DISK",
            Ch::Hard => "HDD",
        }
    }
}

/// 믹서 값
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mixer {
    pub vol: [u8; Ch::N],
    pub mute: [bool; Ch::N],
    /// 좌우 −100~100
    pub pan: [i8; Ch::N],
    pub master: u8,
    pub master_mute: bool,
    /// 노트북 스피커 보정 0 끔 · 1 약 · 2 강 — 내장 스피커(HDA)로 나갈 때만
    pub spk: u8,
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new()
    }
}

impl Mixer {
    pub const fn new() -> Self {
        Self { vol: [100; Ch::N], mute: [false; Ch::N], pan: [0; Ch::N], master: 100, master_mute: false, spk: 0 }
    }

    /// 채널이 실제로 낼 음량 (끔이면 0)
    pub fn ch_vol(&self, c: Ch) -> u8 {
        if self.mute[c as usize] { 0 } else { self.vol[c as usize] }
    }

    /// 설정 파일 줄 (마스터 음량은 `Volume=` 로 따로). 이 모음의 키였으면 참
    pub fn parse(&mut self, k: &str, v: &str) -> bool {
        let n: i32 = v.parse().unwrap_or(-1000);
        for c in Ch::ALL {
            let i = c as usize;
            if k.strip_prefix("Vol") == Some(c.short()) {
                if (0..=100).contains(&n) {
                    self.vol[i] = n as u8;
                }
                return true;
            }
            if k.strip_prefix("Mute") == Some(c.short()) {
                self.mute[i] = n == 1;
                return true;
            }
            if k.strip_prefix("Pan") == Some(c.short()) {
                if (-100..=100).contains(&n) {
                    self.pan[i] = n as i8;
                }
                return true;
            }
        }
        match k {
            "MuteMaster" => self.master_mute = n == 1,
            "SpeakerFix" => self.spk = if (0..=2).contains(&n) { n as u8 } else { 0 },
            _ => return false,
        }
        true
    }

    pub fn write(&self, w: &mut dyn core::fmt::Write) -> core::fmt::Result {
        for c in Ch::ALL {
            let i = c as usize;
            write!(w, "Vol{0}={1}\r\nMute{0}={2}\r\nPan{0}={3}\r\n", c.short(), self.vol[i], u8::from(self.mute[i]), self.pan[i])?;
        }
        write!(w, "MuteMaster={}\r\nSpeakerFix={}\r\n", u8::from(self.master_mute), self.spk)
    }
}

/// 창의 한 줄
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Spk,
    Master,
    Ch(Ch),
    Save,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixEvent {
    None,
    Changed,
    /// "설정 저장"
    Save,
    Close,
}

const STEP: u8 = 5;
const PAN_STEP: i8 = 10;

/// 최대 진폭(0~65535) → dB 눈금 0~1000 (64 이하 = 0, 16384 이상 = 1000, 사이는 log2 근사)
pub fn meter_db(v: u32) -> i32 {
    if v <= 64 {
        return 0;
    }
    if v >= 16384 {
        return 1000;
    }
    let e = v.ilog2() as i32;
    let f = ((v << (16 - e)) & 0xFFFF) as i64;
    let fr = ((f * (65536 + (65536 - f) * 22282 / 65536) / 65536) >> 8) as i32;
    let l = e * 256 + fr - 6 * 256;
    l * 1000 / (8 * 256)
}

#[derive(Clone, Copy, Debug)]
pub struct MixerWin {
    rows: [Row; Ch::N + 4],
    n: usize,
    pub sel: usize,
    /// 계기 0~1000 (채널 차례, 마지막 = 마스터) — 오르면 즉시, 내릴 때 ×7/8
    meter: [i32; Ch::N + 1],
}

impl MixerWin {
    /// `present(c)` = 이 기계에 그 음원이 있는가. 처음 고른 줄 = 마스터
    pub fn new(present: impl Fn(Ch) -> bool) -> Self {
        let mut rows = [Row::Close; Ch::N + 4];
        let mut n = 0;
        for c in Ch::ALL {
            if present(c) {
                rows[n] = Row::Ch(c);
                n += 1;
            }
        }
        let master = n;
        rows[n] = Row::Master;
        rows[n + 1] = Row::Spk;
        rows[n + 2] = Row::Save;
        rows[n + 3] = Row::Close;
        Self { rows, n: n + 4, sel: master, meter: [0; Ch::N + 1] }
    }

    /// 프레임마다: 채널별 최대 진폭과 합 소리의 최대 진폭
    pub fn feed(&mut self, lvl: &[u16; Ch::N], master_peak: u32) {
        for c in 0..=Ch::N {
            let v = if c == Ch::N { master_peak.min(65535) } else { u32::from(lvl[c]) };
            let t = meter_db(v);
            self.meter[c] = if t > self.meter[c] { t } else { self.meter[c] * 7 / 8 };
        }
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows[..self.n]
    }

    pub fn key(&mut self, k: Key, mx: &mut Mixer) -> MixEvent {
        let row = self.rows[self.sel];
        let (vol, mute) = match row {
            Row::Master => (Some(&mut mx.master), Some(&mut mx.master_mute)),
            Row::Ch(c) => (Some(&mut mx.vol[c as usize]), Some(&mut mx.mute[c as usize])),
            _ => (None, None),
        };
        match k {
            Key::Left => {
                self.sel = (self.sel + self.n - 1) % self.n;
                MixEvent::None
            }
            Key::Right => {
                self.sel = (self.sel + 1) % self.n;
                MixEvent::None
            }
            Key::Esc => MixEvent::Close,
            Key::Up | Key::Down => {
                let Some(v) = vol else { return MixEvent::None };
                let nv = if k == Key::Down { v.saturating_sub(STEP) } else { (*v + STEP).min(100) };
                if k == Key::Up
                    && let Some(m) = mute
                {
                    *m = false;
                }
                *v = nv;
                MixEvent::Changed
            }
            Key::Char(b' ') => {
                let Some(m) = mute else { return MixEvent::None };
                *m = !*m;
                MixEvent::Changed
            }
            Key::Char(x @ (b'[' | b']' | b'\\')) => {
                if row == Row::Spk {
                    mx.spk = match x {
                        b'[' => mx.spk.saturating_sub(1),
                        b']' => (mx.spk + 1).min(2),
                        _ => 0,
                    };
                    return MixEvent::Changed;
                }
                let Row::Ch(c) = row else { return MixEvent::None };
                if matches!(c, Ch::Tape | Ch::Disk | Ch::Hard) {
                    return MixEvent::None;
                }
                let p = &mut mx.pan[c as usize];
                *p = match x {
                    b'[' => (*p - PAN_STEP).max(-100),
                    b']' => (*p + PAN_STEP).min(100),
                    _ => 0,
                };
                MixEvent::Changed
            }
            Key::Enter => match row {
                Row::Spk => {
                    mx.spk = (mx.spk + 1) % 3;
                    MixEvent::Changed
                }
                Row::Save => MixEvent::Save,
                Row::Close => MixEvent::Close,
                _ => {
                    if let Some(m) = mute {
                        *m = !*m;
                    }
                    MixEvent::Changed
                }
            },
            _ => MixEvent::None,
        }
    }

    /// 가운데 카드에 채널마다 띠(아이콘·이름·값·페이더+계기·좌우·켜기), 아래에 이름 줄과 스피커 보정·저장·닫기 단추
    pub fn draw(&mut self, c: &mut Canvas<'_>, f: &Fonts, mx: &Mixer, status: &str) {
        let k = Scale::of(c.width(), c.height());
        let p = |v: u32| k.p(v);
        let strips = self.rows().iter().take_while(|r| matches!(r, Row::Ch(_) | Row::Master)).count();
        let n = strips.max(1) as u32;
        let wu = (40 + n * 118 + (n - 1) * 12 + 2).clamp(680, 1040);
        let hints = [("←/→", "고르기"), ("↑/↓", "음량"), ("Enter", "켜기/끄기"), ("[ ]", "좌우"), ("Esc", "닫기")];
        let w = window(c, f, k, (wu, 2 + 65 + 18 + 328 + 12 + 38 + 16 + 42), (0, 0), "믹서", &hints);
        let (bx, bw) = (w.x + p(21), w.w.saturating_sub(p(42)));
        let gap = 12;
        let sw = um::strip_w(k, bw, n, gap).min(p(150));
        let x0 = bx + bw.saturating_sub(sw * n + p(gap) * (n - 1)) / 2;
        let (y0, sh) = (w.y + p(52 + 18), p(328));
        let ty = y0 + p(14 + 24 + 6 + 16 + 8 + 26 + 12);
        let bh = p(150);
        for i in 0..strips {
            let (name, short, vol, mute, pan, level, ch) = match self.rows[i] {
                Row::Ch(ch) => (ch.name(), ch.short(), mx.vol[ch as usize], mx.mute[ch as usize], (!matches!(ch, Ch::Tape | Ch::Disk)).then_some(mx.pan[ch as usize]), self.meter[ch as usize], Some(ch)),
                _ => ("마스터 (전체 음량)", "MASTER", mx.master, mx.master_mute, None, self.meter[Ch::N], None),
            };
            let sel = i == self.sel;
            let x = x0 + i as u32 * (sw + p(gap));
            um::strip(c, k, x, y0, sw, sh, sel);
            let bg = if sel { HEADBG } else { SHADOW };
            let ic = if sel { ACC } else { TEXT };
            let (ix, iy, isz) = (x + sw.saturating_sub(p(24)) / 2, y0 + p(14), p(24));
            match ch {
                None => c.icon(ix, iy, isz, &ICON_MASTER, ic),
                Some(Ch::Psg) => c.icon(ix, iy, isz, &ICON_PSG, ic),
                Some(Ch::Fm) => c.icon(ix, iy, isz, &ICON_FM, ic),
                Some(Ch::Tape) => c.icon(ix, iy, isz, &ICON_TAPE, ic),
                Some(Ch::Disk) | Some(Ch::Hard) => c.icon(ix, iy, isz, &ICON_DISK, ic),
            }
            let lim = sw.saturating_sub(p(8));
            let nm = if f.width(Face::Semi, name, p(12)) > lim { short } else { name };
            um::center(c, f, Face::Semi, x + p(4), y0 + p(44), lim, p(16), nm, p(12), if sel { TEXT } else { MUTED });
            let pw = p(66).min(sw.saturating_sub(p(6)));
            let (px, py) = (x + (sw - pw) / 2, y0 + p(68));
            boxed(c, px, py, pw, p(26), p(13), k.line(), if mute { RED } else if sel { ACC } else { LINE }, SHADOW);
            let mut tx = Txt::<8>::new();
            tx.num(u64::from(vol));
            um::center(c, f, Face::Mono, px, py, pw, p(26), if mute { "MUTE" } else { tx.as_str() }, p(12), if mute { RED } else { TEXT });
            let mid = x + sw / 2;
            um::fader(c, k, mid, ty, bh, vol, mute, if sel { ACC } else { BLUE });
            um::meter(c, k, mid + p(21), ty, bh, if mute { 0 } else { level.max(0) as u32 });
            if let Some(v) = pan {
                let mut t = Txt::<8>::new();
                if v == 0 {
                    t.push("C");
                } else {
                    t.push(if v < 0 { "L" } else { "R" }).num(u64::from(v.unsigned_abs()));
                }
                um::center(c, f, Face::Regular, x, ty + bh + p(6), sw, p(14), t.as_str(), p(11), if v != 0 { ACC } else { FAINT });
            }
            let ow = p(80).min(sw.saturating_sub(p(10)));
            um::onoff(c, f, k, x + (sw - ow) / 2, ty + bh + p(30), ow, mute, bg);
        }
        // 아래 줄: 고른 띠의 전체 이름(단추 줄에서는 상태 글) + 스피커 보정·설정 저장·닫기
        let ry = y0 + sh + p(12);
        let full = match self.rows().get(self.sel) {
            Some(Row::Master) => "마스터 (전체 음량)",
            Some(Row::Ch(ch)) => ch.name(),
            _ => status,
        };
        let spk = match mx.spk {
            1 => "스피커 보정: 약",
            2 => "스피커 보정: 강",
            _ => "스피커 보정: 끔",
        };
        let mut right = w.x + w.w - p(21);
        for (r, label) in [(Row::Close, "닫기"), (Row::Save, "설정 저장"), (Row::Spk, spk)] {
            let on = self.rows().get(self.sel) == Some(&r);
            let bw_ = f.width(Face::Bold, label, p(14)) + p(34);
            right = right.saturating_sub(bw_);
            boxed(c, right, ry, bw_, p(38), p(10), k.line(), if on { ACC } else { LINE }, if on { ACC } else { CHIP });
            um::center(c, f, if on { Face::Bold } else { Face::Regular }, right, ry, bw_, p(38), label, p(14), if on { ON_ACC } else { TEXT });
            right = right.saturating_sub(p(10));
        }
        let lx = w.x + p(21);
        f.draw(c, Face::Regular, lx, ry, p(38), full, p(12), MUTED, right.saturating_sub(lx));
    }
}

const ICON_PSG: [[i32; 4]; 6] = [[3, 12, 5, 12], [5, 12, 7, 6], [7, 6, 10, 18], [10, 18, 13, 9], [13, 9, 15, 12], [15, 12, 21, 12]];
const ICON_FM: [[i32; 4]; 6] = [[4, 18, 4, 8], [8, 18, 8, 6], [12, 18, 12, 8], [16, 18, 16, 6], [20, 18, 20, 8], [3, 18, 21, 18]];
const ICON_TAPE: [[i32; 4]; 8] = [[3, 6, 21, 6], [3, 18, 21, 18], [3, 6, 3, 18], [21, 6, 21, 18], [7, 11, 10, 11], [14, 11, 17, 11], [8, 15, 16, 15], [10, 11, 14, 11]];
const ICON_DISK: [[i32; 4]; 8] = [[4, 4, 20, 4], [4, 20, 20, 20], [4, 4, 4, 20], [20, 4, 20, 20], [8, 4, 8, 9], [16, 4, 16, 9], [8, 9, 16, 9], [10, 15, 14, 15]];
const ICON_MASTER: [[i32; 4]; 6] = [[6, 4, 6, 20], [12, 4, 12, 20], [18, 4, 18, 20], [4, 9, 8, 9], [10, 14, 14, 14], [16, 8, 20, 8]];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_change_volume_mute_pan() {
        let mut w = MixerWin::new(|c| c == Ch::Psg);
        let mut m = Mixer::new();
        assert_eq!(w.rows(), &[Row::Ch(Ch::Psg), Row::Master, Row::Spk, Row::Save, Row::Close]);
        w.key(Key::Down, &mut m);
        assert_eq!(m.master, 95);
        w.key(Key::Left, &mut m);
        assert_eq!(w.key(Key::Enter, &mut m), MixEvent::Changed);
        assert_eq!(m.ch_vol(Ch::Psg), 0);
        w.key(Key::Up, &mut m);
        assert_eq!(m.ch_vol(Ch::Psg), 100);
        w.key(Key::Char(b'['), &mut m);
        assert_eq!(m.pan[0], -10);
        w.key(Key::Left, &mut m);
        assert_eq!(w.key(Key::Enter, &mut m), MixEvent::Close);
        w.key(Key::Left, &mut m);
        assert_eq!(w.key(Key::Enter, &mut m), MixEvent::Save);
    }

    #[test]
    fn ini_round_trip() {
        let mut a = Mixer::new();
        a.vol = [40, 60, 0, 80, 0];
        a.mute[1] = true;
        a.pan[0] = -30;
        a.spk = 2;
        let mut s = std::string::String::new();
        a.write(&mut s).unwrap();
        let mut b = Mixer::new();
        for line in s.lines() {
            let (k, v) = line.split_once('=').unwrap();
            assert!(b.parse(k, v), "{k}");
        }
        assert_eq!(a, b);
    }
}
