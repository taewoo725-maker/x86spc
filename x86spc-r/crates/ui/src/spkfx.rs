// made in Kim.T.W. 수정일 : 2026-12-13
//! 노트북 스피커 보정 (믹서 창 "스피커 보정", 마스터님 2026-12-13): 작은 내장 스피커로 나가는 마지막 단계에서만 건다.
//! 윈도우의 제조사 음향 프로그램이 하던 일을 대신 — 못 내는 낮은 음은 잘라 내고 그 배음을 더해 저음이 있는 것처럼(가상 저음),
//! 저음·또렷한 대역·높은 음을 조금 올리고, 좌우를 넓히고, 작은 소리는 키우고 큰 소리는 그대로(압축). 정수 셈, 끔이면 아무것도 안 함.
//! 필터 계수는 48 kHz, Q28 (RBJ 식)

#[derive(Clone, Copy)]
struct Coef {
    b0: i64,
    b1: i64,
    b2: i64,
    a1: i64,
    a2: i64,
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    x1: i64,
    x2: i64,
    y1: i64,
    y2: i64,
    /// 지난 나눗셈에서 버린 나머지 (낮은 필터가 무음에서 맴도는 것을 없앰)
    err: i64,
}

impl Biquad {
    #[inline]
    fn step(&mut self, c: &Coef, x: i64) -> i64 {
        let acc = c.b0 * x + c.b1 * self.x1 + c.b2 * self.x2 - c.a1 * self.y1 - c.a2 * self.y2 + self.err;
        let y = acc >> 28;
        self.err = acc - (y << 28);
        (self.x2, self.x1, self.y2, self.y1) = (self.x1, x, self.y1, y);
        y
    }
}

/// 세기 하나의 값
struct Level {
    low: Coef,
    presence: Coef,
    air: Coef,
    /// 가상 저음 배음의 크기 (1/256)
    bass: i64,
    /// 좌우 차(side) 배수 (1/256)
    side: i64,
    /// 압축: 이 크기 위는 1/`ratio` 만 늘어남, 그 뒤 `makeup`(1/256) 배
    threshold: i64,
    ratio: i64,
    makeup: i64,
}

/// 스피커가 못 내는 아래를 자름
const CUT: Coef = Coef { b0: 265716192, b1: -531432385, b2: 265716192, a1: -531404838, a2: 263024475 };
/// 배음을 만들 낮은 음만 뽑음
const BASS_LOW: Coef = Coef { b0: 29007, b1: 58013, b2: 29007, a1: -528920558, a2: 260601128 };
/// 만든 배음에서 원래 음·직류를 빼고
const HARM_HP: Coef = Coef { b0: 264734213, b1: -529468426, b2: 264734213, a1: -529417391, a2: 261084005 };
/// 거친 높은 배음을 뺌
const HARM_LP: Coef = Coef { b0: 392000, b1: 784001, b2: 392000, a1: -507083200, a2: 240215746 };

const LEVELS: [Level; 2] = [
    Level {
        low: Coef { b0: 269468349, b1: -525887494, b2: 256727721, a1: -525932555, a2: 257715553 },
        presence: Coef { b0: 279507402, b1: -416991761, b2: 171841227, a1: -416991761, a2: 182913173 },
        air: Coef { b0: 300584299, b1: -199906709, b2: 75408735, a1: -154236460, a2: 61887330 },
        bass: 160,
        side: 310,
        threshold: 8000,
        ratio: 2,
        makeup: 384,
    },
    Level {
        low: Coef { b0: 270162965, b1: -526468359, b2: 256652017, a1: -526544210, a2: 258303674 },
        presence: Coef { b0: 288159607, b1: -422560153, b2: 169216207, a1: -422560153, a2: 188940358 },
        air: Coef { b0: 336572197, b1: -238664971, b2: 88149566, a1: -141792525, a2: 59413861 },
        bass: 288,
        side: 360,
        threshold: 6000,
        ratio: 3,
        makeup: 560,
    },
];

/// 필터 안에서 쓰는 소수 자리 (작은 소리·낮은 필터의 반올림 오차를 줄임)
const FRAC: u32 = 12;

#[derive(Default)]
pub struct SpkFx {
    cut: [Biquad; 2],
    low: [Biquad; 2],
    presence: [Biquad; 2],
    air: [Biquad; 2],
    bass_low: [Biquad; 2],
    harm_hp: Biquad,
    harm_lp: Biquad,
    env: i64,
}

impl SpkFx {
    /// 좌우 표본 한 쌍에 세기 `level`(1 약 · 2 강, 0 이면 그대로)을 건다
    pub fn step(&mut self, level: u8, l: i32, r: i32) -> (i32, i32) {
        let Some(k) = usize::from(level).checked_sub(1).and_then(|i| LEVELS.get(i)) else {
            return (l, r);
        };
        let x = [i64::from(l) << FRAC, i64::from(r) << FRAC];
        // 가상 저음: 낮은 음을 한쪽으로 접어(정류) 배음을 만들고 그 배음만 남김
        let mono = (x[0] + x[1]) / 2;
        let lo = self.bass_low[0].step(&BASS_LOW, mono);
        let lo = self.bass_low[1].step(&BASS_LOW, lo);
        let h = self.harm_hp.step(&HARM_HP, lo.abs());
        let h = (self.harm_lp.step(&HARM_LP, h) * k.bass) >> 8;
        let mut y = [0i64; 2];
        for i in 0..2 {
            let v = self.cut[i].step(&CUT, x[i]) + h;
            let v = self.low[i].step(&k.low, v);
            let v = self.presence[i].step(&k.presence, v);
            y[i] = self.air[i].step(&k.air, v);
        }
        let (mid, side) = ((y[0] + y[1]) / 2, ((y[0] - y[1]) / 2 * k.side) >> 8);
        let y = [(mid + side) >> FRAC, (mid - side) >> FRAC];
        // 압축: 올라갈 때 빨리(약 5 ms), 내려갈 때 천천히(약 170 ms)
        let peak = y[0].abs().max(y[1].abs());
        if peak > self.env {
            self.env += (peak - self.env + 255) >> 8;
        } else {
            self.env -= (self.env - peak) >> 13;
        }
        let gain = if self.env > k.threshold {
            (k.threshold + (self.env - k.threshold) / k.ratio) * k.makeup / self.env
        } else {
            k.makeup
        };
        let out = |v: i64| ((v * gain) >> 8).clamp(-200_000, 200_000) as i32;
        (out(y[0]), out(y[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, amp: f64, level: u8) -> Vec<f64> {
        let mut fx = SpkFx::default();
        (0..48_000)
            .map(|i| {
                let v = (amp * (core::f64::consts::TAU * hz * f64::from(i) / 48_000.0).sin()) as i32;
                f64::from(fx.step(level, v, v).0)
            })
            .skip(24_000)
            .collect()
    }
    /// `hz` 성분의 크기
    fn at(x: &[f64], hz: f64) -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let w = core::f64::consts::TAU * hz * i as f64 / 48_000.0;
            s += v * w.sin();
            c += v * w.cos();
        }
        2.0 * (s * s + c * c).sqrt() / x.len() as f64
    }

    #[test]
    fn off_changes_nothing() {
        let mut fx = SpkFx::default();
        for (l, r) in [(0, 0), (32_767, -32_768), (123, -4567)] {
            assert_eq!(fx.step(0, l, r), (l, r));
        }
    }

    #[test]
    fn quiet_sound_gets_louder_and_strong_more_than_weak() {
        let off = at(&tone(1000.0, 2000.0, 0), 1000.0);
        let weak = at(&tone(1000.0, 2000.0, 1), 1000.0);
        let strong = at(&tone(1000.0, 2000.0, 2), 1000.0);
        assert!(weak > off * 1.3 && strong > weak * 1.2, "{off} {weak} {strong}");
    }

    #[test]
    fn low_bass_becomes_harmonics() {
        let x = tone(80.0, 8000.0, 2);
        let harm = at(&x, 160.0) + at(&x, 320.0);
        assert!(harm > 1500.0, "배음 {harm}");
        assert!(harm > at(&x, 80.0) * 0.4, "배음 {harm} 원음 {}", at(&x, 80.0));
    }

    #[test]
    fn loud_sound_stays_in_range_and_silence_returns() {
        let mut fx = SpkFx::default();
        let mut top = 0;
        for i in 0..48_000 {
            let v = if (i / 40) % 2 == 0 { 32_767 } else { -32_767 };
            let (a, b) = fx.step(2, v, -v);
            // 압축이 자리 잡은 뒤(0.1 초)의 크기 — 처음 몇 ms 는 뒤의 부드러운 한계가 받음
            if i > 4800 {
                top = top.max(a.abs()).max(b.abs());
            }
        }
        assert!(top < 100_000, "{top}");
        let mut last = (1, 1);
        for _ in 0..48_000 {
            last = fx.step(2, 0, 0);
        }
        assert!(last.0.abs() <= 1 && last.1.abs() <= 1, "{last:?}");
    }
}
