//! 카세트 녹음(WAV) → `.tap` 꼴 비트열 (바이트 하나 = 비트 하나 '0'/'1'). C 판 `src/spcwav.c` 와 같음.
//! PCM 8·16비트, 모노·스테레오(왼쪽만). 높음 구간 폭으로 0/1 을 가름 (0 약 226 µs, 1 약 436 µs, 경계 330 µs).

/// 돌려줌: 쓴 비트 수 (`None` = 못 읽음)
pub fn wav_to_tap(d: &[u8], out: &mut [u8]) -> Option<usize> {
    let le16 = |p: usize| u32::from(d[p]) | u32::from(d[p + 1]) << 8;
    let le32 = |p: usize| le16(p) | le16(p + 2) << 16;
    let n = d.len();
    if n < 44 || &d[..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return None;
    }
    let (mut p, mut fmt, mut data) = (12usize, None, (0usize, 0usize));
    while p + 8 <= n {
        let sz = le32(p + 4) as usize;
        if &d[p..p + 4] == b"fmt " && sz >= 16 && p + 24 <= n {
            if le16(p + 8) != 1 {
                return None;
            }
            fmt = Some((le16(p + 10) as usize, le32(p + 12), le16(p + 22)));
        } else if &d[p..p + 4] == b"data" {
            data = (p + 8, sz.min(n - p - 8));
            break;
        }
        p = p.saturating_add(8 + sz + (sz & 1));
    }
    let (ch, rate, bits) = fmt?;
    if !(1..=2).contains(&ch) || (bits != 8 && bits != 16) || !(8000..=192_000).contains(&rate) {
        return None;
    }
    let step = ch * (bits as usize / 8);
    let frames = data.1 / step;
    if frames < 16 {
        return None;
    }
    // 첫 채널, 부호 있는 값 (16비트 눈금)
    let at = |i: usize| {
        let p = data.0 + i * step;
        if bits == 8 { (i32::from(d[p]) - 128) * 256 } else { i32::from(le16(p) as u16 as i16) }
    };
    let (mut sum, mut mn, mut mx) = (0i64, 32767, -32768);
    for i in 0..frames {
        let v = at(i);
        sum += i64::from(v);
        (mn, mx) = (mn.min(v), mx.max(v));
    }
    let mean = (sum / frames as i64) as i32;
    let amp = (mx - mn) / 2;
    if amp < 400 {
        return None;
    }
    let (hi, lo) = (mean + amp * 20 / 100, mean - amp * 20 / 100); // 슈미트 트리거
    let (mut cnt, mut state, mut rise) = (0usize, at(0) > mean, None);
    for i in 1..frames {
        if cnt >= out.len() {
            break;
        }
        let v = at(i);
        if !state && v > hi {
            (state, rise) = (true, Some(i));
        } else if state && v < lo {
            state = false;
            if let Some(r) = rise.take() {
                let us = (i - r) as u64 * 1_000_000 / u64::from(rate);
                if (120..800).contains(&us) {
                    out[cnt] = if us > 330 { b'1' } else { b'0' };
                    cnt += 1;
                }
            }
        }
    }
    (cnt > 0).then_some(cnt)
}

#[cfg(test)]
mod tests {
    #[test]
    fn 높음_폭으로_비트를_가림() {
        // 44100 Hz 8비트 모노: 0 = 높음 10 표본(227 µs), 1 = 19 표본(431 µs)
        let mut w = [0u8; 44 + 1000];
        w[..4].copy_from_slice(b"RIFF");
        w[8..16].copy_from_slice(b"WAVEfmt ");
        w[16] = 16;
        (w[20], w[22], w[34]) = (1, 1, 8);
        w[24..28].copy_from_slice(&44100u32.to_le_bytes());
        w[36..40].copy_from_slice(b"data");
        w[40..44].copy_from_slice(&1000u32.to_le_bytes());
        w[44..].fill(128);
        let mut p = 44 + 10;
        for b in [1, 0, 1, 1, 0] {
            let n = if b == 1 { 19 } else { 10 };
            w[p..p + n].fill(216);
            w[p + n..p + 2 * n].fill(40);
            p += 2 * n;
        }
        let mut out = [0u8; 16];
        let n = super::wav_to_tap(&w, &mut out).unwrap();
        assert_eq!(&out[..n], b"10110");
    }
}
