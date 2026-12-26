// made in Kim.T.W. 수정일 : 2026-12-12
//! HID 보고 서술자 해석(게임패드·조이스틱·그 밖의 HID 입력) + Xbox 360 유선 패드 보고. 계산만 한다.
//!
//! 보고 서술자는 "이 보고의 몇 번째 비트가 무슨 값인가"를 적은 작은 언어다. 여기서는 **입력(Input) 필드**만 뽑아
//! 단추(페이지 9)·축(페이지 1: X Y Z Rx Ry Rz 슬라이더 다이얼)·모자(Hat) 위치를 기억해 두고,
//! 들어오는 보고마다 [`PadState`] 로 바꿔 준다. 짧은 항목만 지원한다(긴 항목은 실제 장치에서 거의 안 씀).

/// 한 입력 필드.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Field {
    /// 보고 번호(0 = 번호 없음)
    pub id: u8,
    pub page: u16,
    pub usage: u16,
    /// 보고 안 비트 위치(번호 바이트 제외, 0부터)
    pub bit_off: u32,
    pub bits: u8,
    pub lmin: i32,
    pub lmax: i32,
}

pub const MAX_FIELDS: usize = 48;

/// 장치 종류(맨 바깥 컬렉션의 용도).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Other,
    Pointer,
    Mouse,
    Joystick,
    Gamepad,
    Keyboard,
}

/// 해석한 보고 구조.
#[derive(Debug, Clone, Copy)]
pub struct ReportMap {
    pub fields: [Field; MAX_FIELDS],
    pub n: usize,
    pub kind: Kind,
    /// 보고 번호를 쓰는 장치인가(첫 바이트가 번호)
    pub uses_ids: bool,
    /// 입력 보고 한 개의 최대 바이트 수(번호 바이트 포함)
    pub max_report_bytes: usize,
}

impl Default for ReportMap {
    fn default() -> Self {
        Self { fields: [Field::default(); MAX_FIELDS], n: 0, kind: Kind::Other, uses_ids: false, max_report_bytes: 0 }
    }
}

/// 한 번 해석한 패드 상태.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PadState {
    /// 단추 비트(1번 단추 = 비트 0, 32개까지)
    pub buttons: u32,
    /// 축: [X, Y, Z, Rx, Ry, Rz, 슬라이더, 다이얼] — 각각 -32768..=32767 로 맞춤
    pub axes: [i16; 8],
    /// 모자: 0 = 중립, 1 = 위, 2 = 오른쪽 위, 3 = 오른쪽 … 8 = 왼쪽 위(시계 방향)
    pub hat: u8,
    /// 9.0.23 방식으로 푼 조이스틱 비트(`hidpad::PAD_*`: 0~5 포트 값 · 6 Start · 7 Select, 8~11 앞 단추 넷 `hidpad::FACE_*`). -1 = 풀지 못함. 읽는 쪽(IO 코어)이 채운다 — [`ReportMap::decode`] 는 0.
    pub joy: i16,
    /// 몇 번째 패드인가 (같은 컨트롤러의 패드는 최대 둘: 0 첫째 · 1 둘째 — 읽는 쪽이 채움)
    pub idx: u8,
}

fn signed(v: u32, bits: u8) -> i32 {
    if bits >= 32 {
        return v as i32;
    }
    let sh = 32 - u32::from(bits);
    ((v << sh) as i32) >> sh
}

fn item_value(data: &[u8], signed_val: bool) -> i32 {
    let mut v = 0u32;
    for (i, &b) in data.iter().enumerate() {
        v |= u32::from(b) << (8 * i);
    }
    if signed_val && !data.is_empty() {
        signed(v, (data.len() * 8) as u8)
    } else {
        v as i32
    }
}

impl ReportMap {
    /// 보고 서술자를 해석한다. 모양이 이상하면 `None`.
    pub fn parse(desc: &[u8]) -> Option<ReportMap> {
        let mut m = ReportMap::default();
        let (mut page, mut lmin, mut lmax, mut size, mut count, mut id) = (0u16, 0i32, 0i32, 0u32, 0u32, 0u8);
        let mut usages = [0u16; 64];
        let mut nu = 0usize;
        let (mut umin, mut umax) = (0u32, 0u32);
        let mut depth = 0u32;
        let mut top_seen = false;
        // 보고 번호별 현재 비트 위치(번호 8개까지)
        let mut ids = [0u8; 8];
        let mut offs = [0u32; 8];
        let mut nids = 0usize;
        let mut i = 0usize;
        while i < desc.len() {
            let b = desc[i];
            if b == 0xFE {
                // 긴 항목: 건너뜀
                let len = usize::from(*desc.get(i + 1)?);
                i += 3 + len;
                continue;
            }
            let len = match b & 3 {
                3 => 4,
                n => usize::from(n),
            };
            let data = desc.get(i + 1..i + 1 + len)?;
            let (ty, tag) = ((b >> 2) & 3, b >> 4);
            match (ty, tag) {
                (1, 0) => page = item_value(data, false) as u16,
                (1, 1) => lmin = item_value(data, true),
                (1, 2) => lmax = item_value(data, data.len() < 4 && lmin < 0),
                (1, 7) => size = item_value(data, false) as u32,
                (1, 8) => {
                    id = item_value(data, false) as u8;
                    m.uses_ids = true;
                }
                (1, 9) => count = item_value(data, false) as u32,
                (2, 0) => {
                    // Usage
                    if nu < usages.len() {
                        usages[nu] = item_value(data, false) as u16;
                        nu += 1;
                    }
                }
                (2, 1) => umin = item_value(data, false) as u32,
                (2, 2) => umax = item_value(data, false) as u32,
                (0, 10) => {
                    // Collection
                    if depth == 0 && !top_seen && nu > 0 {
                        top_seen = true;
                        m.kind = match (page, usages[0]) {
                            (1, 1) => Kind::Pointer,
                            (1, 2) => Kind::Mouse,
                            (1, 4) => Kind::Joystick,
                            (1, 5) => Kind::Gamepad,
                            (1, 6) | (1, 7) => Kind::Keyboard,
                            _ => Kind::Other,
                        };
                    }
                    depth += 1;
                    nu = 0;
                    umin = 0;
                    umax = 0;
                }
                (0, 12) => {
                    depth = depth.saturating_sub(1);
                    nu = 0;
                }
                (0, 8) => {
                    // Input
                    let flags = item_value(data, false) as u32;
                    let idx = match ids[..nids].iter().position(|&x| x == id) {
                        Some(k) => k,
                        None if nids < ids.len() => {
                            ids[nids] = id;
                            nids += 1;
                            nids - 1
                        }
                        None => return None,
                    };
                    let constant = flags & 1 != 0;
                    let variable = flags & 2 != 0;
                    let mut off = offs[idx];
                    if !constant && variable {
                        for k in 0..count {
                            let usage = if nu > 0 {
                                usages[(k as usize).min(nu - 1)]
                            } else if umax >= umin {
                                (umin + k.min(umax - umin)) as u16
                            } else {
                                0
                            };
                            if m.n < MAX_FIELDS && (1..=32).contains(&size) {
                                m.fields[m.n] = Field { id, page, usage, bit_off: off + k * size, bits: size as u8, lmin, lmax };
                                m.n += 1;
                            }
                        }
                    }
                    off += count * size;
                    offs[idx] = off;
                    let bytes = (off as usize).div_ceil(8) + usize::from(m.uses_ids);
                    m.max_report_bytes = m.max_report_bytes.max(bytes);
                    nu = 0;
                    umin = 0;
                    umax = 0;
                }
                (0, 9) | (0, 11) => {
                    // Output / Feature: 사용 번호 목록만 비운다
                    nu = 0;
                    umin = 0;
                    umax = 0;
                }
                _ => {}
            }
            i += 1 + len;
        }
        (m.n > 0).then_some(m)
    }

    /// 보고 하나를 해석한다. 번호를 쓰는 장치인데 첫 바이트가 맞는 번호가 아니면 `None`.
    pub fn decode(&self, report: &[u8]) -> Option<PadState> {
        let (body, rid) = if self.uses_ids { (report.get(1..)?, report[0]) } else { (report, 0) };
        let mut st = PadState::default();
        let mut any = false;
        for f in &self.fields[..self.n] {
            if f.id != rid {
                continue;
            }
            let raw = bits(body, f.bit_off, f.bits)?;
            any = true;
            let v = if f.lmin < 0 { signed(raw, f.bits) } else { raw as i32 };
            match (f.page, f.usage) {
                (9, u @ 1..=32) => {
                    if v != 0 {
                        st.buttons |= 1 << (u - 1);
                    }
                }
                (1, 0x39) => {
                    // 모자: 값 lmin.. → 1..8, 범위 밖 = 중립
                    let k = v - f.lmin;
                    let span = f.lmax - f.lmin;
                    st.hat = if (0..=span).contains(&k) && span <= 8 { (k + 1).min(8) as u8 } else { 0 };
                }
                (1, u @ 0x30..=0x37) => {
                    let span = i64::from(f.lmax) - i64::from(f.lmin);
                    if span > 0 {
                        let scaled = (i64::from(v) - i64::from(f.lmin)) * 65535 / span - 32768;
                        st.axes[usize::from(u - 0x30)] = scaled.clamp(-32768, 32767) as i16;
                    }
                }
                _ => {}
            }
        }
        any.then_some(st)
    }
}

/// `data` 의 `off` 번째 비트부터 `n` 비트(LSB 먼저).
fn bits(data: &[u8], off: u32, n: u8) -> Option<u32> {
    let mut v = 0u32;
    for k in 0..u32::from(n) {
        let bit = off + k;
        let byte = *data.get((bit / 8) as usize)?;
        v |= u32::from((byte >> (bit % 8)) & 1) << k;
    }
    Some(v)
}

/// Xbox 360 유선 패드(클래스 FF / 하위 5D / 방식 01) 입력 보고(20바이트)를 [`PadState`] 로.
/// 단추 비트: 0 A, 1 B, 2 X, 3 Y, 4 LB, 5 RB, 6 Back, 7 Start, 8 L3, 9 R3, 10 Guide. 축: [LX, LY(위가 -), RX, RY, LT, RT].
pub fn xbox360(r: &[u8]) -> Option<PadState> {
    if r.len() < 14 || r[0] != 0x00 || r[1] != 0x14 {
        return None;
    }
    let (lo, hi) = (r[2], r[3]);
    let mut b = 0u32;
    let map_hi = [(4u8, 0u32), (5, 1), (6, 2), (7, 3), (0, 4), (1, 5)]; // (hi 비트, 결과 비트)
    for (src, dst) in map_hi {
        if hi & (1 << src) != 0 {
            b |= 1 << dst;
        }
    }
    for (src, dst) in [(5u8, 6u32), (4, 7), (6, 8), (7, 9)] {
        if lo & (1 << src) != 0 {
            b |= 1 << dst;
        }
    }
    if hi & 4 != 0 {
        b |= 1 << 10;
    }
    let (up, down, left, right) = (lo & 1 != 0, lo & 2 != 0, lo & 4 != 0, lo & 8 != 0);
    let hat = match (up, right, down, left) {
        (true, false, false, false) => 1,
        (true, true, false, false) => 2,
        (false, true, false, false) => 3,
        (false, true, true, false) => 4,
        (false, false, true, false) => 5,
        (false, false, true, true) => 6,
        (false, false, false, true) => 7,
        (true, false, false, true) => 8,
        _ => 0,
    };
    let s16 = |o: usize| i16::from_le_bytes([r[o], r[o + 1]]);
    let trig = |v: u8| (i32::from(v) * 257 - 32768).clamp(-32768, 32767) as i16;
    let mut axes = [0i16; 8];
    axes[0] = s16(6);
    axes[1] = s16(8).saturating_neg();
    axes[2] = s16(10);
    axes[3] = s16(12).saturating_neg();
    axes[4] = trig(r[4]);
    axes[5] = trig(r[5]);
    Some(PadState { buttons: b, axes, hat, joy: 0, idx: 0 })
}

/// 패드 상태 → MSX 조이스틱 한 개의 비트(1 = 눌림): 0 위 · 1 아래 · 2 왼쪽 · 3 오른쪽 · 4 단추 A · 5 단추 B.
/// 방향은 모자(십자 단추)와 왼쪽 스틱(축 0·1, 위가 −)을 합친다(스틱은 ±12000 밖). 반대 방향이 같이 눌리면 서로 지운다.
/// 단추: 1번(비트 0)·3번(비트 2) → A, 2번(비트 1)·4번(비트 3) → B (Xbox 360 에서는 A·X → A, B·Y → B).
pub fn to_msx_joy(s: &PadState) -> u8 {
    const DEAD: i16 = 12000;
    let (mut up, mut down, mut left, mut right) = (false, false, false, false);
    match s.hat {
        1 => up = true,
        2 => (up, right) = (true, true),
        3 => right = true,
        4 => (right, down) = (true, true),
        5 => down = true,
        6 => (down, left) = (true, true),
        7 => left = true,
        8 => (left, up) = (true, true),
        _ => {}
    }
    left |= s.axes[0] < -DEAD;
    right |= s.axes[0] > DEAD;
    up |= s.axes[1] < -DEAD;
    down |= s.axes[1] > DEAD;
    let mut j = 0u8;
    if up && !down {
        j |= 1;
    }
    if down && !up {
        j |= 2;
    }
    if left && !right {
        j |= 4;
    }
    if right && !left {
        j |= 8;
    }
    if s.buttons & 0b0101 != 0 {
        j |= 0x10;
    }
    if s.buttons & 0b1010 != 0 {
        j |= 0x20;
    }
    j
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 흔한 8단추 + 모자 + 2축(X, Y; 0..255) 조이스틱 서술자
    const JOY: &[u8] = &[
        0x05, 0x01, 0x09, 0x04, 0xA1, 0x01, // Generic Desktop, Joystick, Collection(Application)
        0x09, 0x30, 0x09, 0x31, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x02, 0x81, 0x02, // X, Y 8비트
        0x09, 0x39, 0x15, 0x00, 0x25, 0x07, 0x75, 0x04, 0x95, 0x01, 0x81, 0x42, // 모자 4비트
        0x75, 0x04, 0x95, 0x01, 0x81, 0x03, // 채움 4비트
        0x05, 0x09, 0x19, 0x01, 0x29, 0x08, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, // 단추 8개
        0xC0,
    ];

    #[test]
    fn parses_joystick_layout() {
        let m = ReportMap::parse(JOY).unwrap();
        assert_eq!(m.kind, Kind::Joystick);
        assert!(!m.uses_ids);
        assert_eq!(m.max_report_bytes, 4);
        // X(0..8) Y(8..16) 모자(16..20) 단추(24..32)
        assert_eq!((m.fields[0].usage, m.fields[0].bit_off, m.fields[0].bits), (0x30, 0, 8));
        assert_eq!((m.fields[1].usage, m.fields[1].bit_off), (0x31, 8));
        assert_eq!((m.fields[2].usage, m.fields[2].bit_off, m.fields[2].bits), (0x39, 16, 4));
        assert_eq!((m.fields[3].page, m.fields[3].usage, m.fields[3].bit_off), (9, 1, 24));
        assert_eq!(m.n, 3 + 8);
    }

    #[test]
    fn decodes_axes_hat_buttons() {
        let m = ReportMap::parse(JOY).unwrap();
        let s = m.decode(&[0x00, 0xFF, 0x02, 0b0000_0101]).unwrap(); // X 최소, Y 최대, 모자 2(=오른쪽 위... 값2 → 3), 단추 1·3
        assert_eq!(s.axes[0], -32768);
        assert_eq!(s.axes[1], 32767);
        assert_eq!(s.hat, 3);
        assert_eq!(s.buttons, 0b101);
        let s = m.decode(&[0x80, 0x80, 0x0F, 0]).unwrap(); // 모자 15 = 중립
        assert_eq!(s.hat, 0);
        assert!(s.axes[0].abs() < 300 && s.axes[1].abs() < 300, "가운데 근처");
        assert_eq!(m.decode(&[0, 0]), None, "짧은 보고");
    }

    #[test]
    fn report_ids_and_signed_axes() {
        // 보고 번호 3, 부호 있는 16비트 X, 단추 2개
        let d = [0x05, 0x01, 0x09, 0x05, 0xA1, 0x01, 0x85, 0x03, 0x09, 0x30, 0x16, 0x00, 0x80, 0x26, 0xFF, 0x7F, 0x75, 0x10, 0x95, 0x01, 0x81, 0x02, 0x05, 0x09, 0x19, 0x01, 0x29, 0x02, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x02, 0x81, 0x02, 0xC0];
        let m = ReportMap::parse(&d).unwrap();
        assert_eq!(m.kind, Kind::Gamepad);
        assert!(m.uses_ids);
        let s = m.decode(&[3, 0xFF, 0x7F, 0b10]).unwrap();
        assert_eq!(s.axes[0], 32767);
        assert_eq!(s.buttons, 0b10);
        let s = m.decode(&[3, 0x00, 0x80, 0]).unwrap();
        assert_eq!(s.axes[0], -32768);
        assert_eq!(m.decode(&[4, 0, 0, 0]), None, "다른 보고 번호");
    }

    #[test]
    fn mouse_like_descriptor_is_not_pad() {
        // 부트 마우스 서술자: 단추 3 + 채움 5 + X,Y 상대
        let d = [0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x09, 0x01, 0xA1, 0x00, 0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x15, 0x00, 0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02, 0x95, 0x01, 0x75, 0x05, 0x81, 0x03, 0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x02, 0x81, 0x06, 0xC0, 0xC0];
        let m = ReportMap::parse(&d).unwrap();
        assert_eq!(m.kind, Kind::Mouse);
        let s = m.decode(&[0b001, 10, 0xF6]).unwrap();
        assert_eq!(s.buttons, 1);
        assert_eq!(m.max_report_bytes, 3);
    }

    #[test]
    fn rejects_garbage() {
        assert!(ReportMap::parse(&[]).is_none());
        assert!(ReportMap::parse(&[0x05]).is_none(), "항목이 잘림");
        assert!(ReportMap::parse(&[0x05, 0x01, 0xC0]).is_none(), "입력 필드 없음");
    }

    #[test]
    fn xbox360_report() {
        let mut r = [0u8; 20];
        r[1] = 0x14;
        r[2] = 0b0000_1001 | 0x10; // 위 + 오른쪽 + Start
        r[3] = 0x10 | 0x01; // A + LB
        r[4] = 255; // LT 최대
        r[6] = 0xFF;
        r[7] = 0x7F; // LX 최대
        r[9] = 0x80; // LY = 0x8000(최소) → 위가 - 라 반전하면 최대
        let s = xbox360(&r).unwrap();
        assert_eq!(s.buttons, (1 << 0) | (1 << 4) | (1 << 7));
        assert_eq!(s.hat, 2);
        assert_eq!(s.axes[0], 32767);
        assert_eq!(s.axes[1], 32767);
        assert_eq!(s.axes[4], 32767);
        assert_eq!(s.axes[5], -32768);
        r[0] = 1;
        assert_eq!(xbox360(&r), None);
        assert_eq!(xbox360(&[0u8; 5]), None);
    }

    #[test]
    fn msx_joystick_mapping() {
        let st = |buttons: u32, axes: [i16; 8], hat: u8| PadState { buttons, axes, hat, joy: 0, idx: 0 };
        let z = [0i16; 8];
        assert_eq!(to_msx_joy(&st(0, z, 0)), 0);
        // 모자 8방향
        for (hat, want) in [(1u8, 1u8), (2, 9), (3, 8), (4, 10), (5, 2), (6, 6), (7, 4), (8, 5)] {
            assert_eq!(to_msx_joy(&st(0, z, hat)), want, "hat {hat}");
        }
        // 왼쪽 스틱: 안쪽(±12000)은 중립, 밖은 방향(위가 −)
        let mut ax = z;
        ax[0] = 12000;
        ax[1] = -12000;
        assert_eq!(to_msx_joy(&st(0, ax, 0)), 0, "경계는 중립");
        ax[0] = 20000;
        ax[1] = -30000;
        assert_eq!(to_msx_joy(&st(0, ax, 0)), 1 | 8, "위 오른쪽");
        ax[0] = -32768;
        ax[1] = 32767;
        assert_eq!(to_msx_joy(&st(0, ax, 0)), 2 | 4, "아래 왼쪽");
        // 모자와 스틱이 반대면 서로 지운다
        ax = z;
        ax[0] = 30000;
        assert_eq!(to_msx_joy(&st(0, ax, 7)), 0, "왼쪽(모자) + 오른쪽(스틱)");
        // 단추
        assert_eq!(to_msx_joy(&st(0b0001, z, 0)), 0x10);
        assert_eq!(to_msx_joy(&st(0b0010, z, 0)), 0x20);
        assert_eq!(to_msx_joy(&st(0b0100, z, 0)), 0x10, "X → A");
        assert_eq!(to_msx_joy(&st(0b1000, z, 0)), 0x20, "Y → B");
        assert_eq!(to_msx_joy(&st(0b1_0000, z, 0)), 0, "그 밖의 단추는 무시");
        assert_eq!(to_msx_joy(&st(0b0011, z, 1)), 1 | 0x30);
    }
}
