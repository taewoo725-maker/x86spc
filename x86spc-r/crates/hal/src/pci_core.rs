// made in Kim.T.W. 수정일 : 2026-11-28
//! PCI 설정 공간 순수 해석 — BAR 값·기능 목록 따라가기. 펌웨어를 부르지 않으므로 호스트에서 시험된다(쓰는 쪽은 `uefi::bus::PciDev`).

/// BAR 하나의 해석 결과.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    /// 물리 주소(메모리 BAR) 또는 I/O 포트 번호(I/O BAR)
    pub addr: u64,
    /// I/O 공간 BAR 인가
    pub io: bool,
    /// 64비트 메모리 BAR 인가
    pub is64: bool,
}

/// BAR 레지스터 값(`lo`, 64비트면 다음 BAR 의 `hi`)을 해석한다. 주소가 0 이면(할당 안 됨) `None`.
pub fn decode_bar(lo: u32, hi: u32) -> Option<Bar> {
    if lo & 1 != 0 {
        let a = u64::from(lo & !3);
        return (a != 0).then_some(Bar { addr: a, io: true, is64: false });
    }
    let is64 = (lo >> 1) & 3 == 2;
    let a = u64::from(lo & !0xf) | if is64 { u64::from(hi) << 32 } else { 0 };
    (a != 0).then_some(Bar { addr: a, io: false, is64 })
}

/// 기능 목록을 따라가 `id` 인 항목의 위치를 찾는다. `read(오프셋)` 은 설정 공간의 32비트를 읽는 함수.
/// 목록 시작 = 0x34 의 아래 바이트(상태 레지스터의 "기능 목록 있음" 비트 4 가 있어야 함). 고리·잘못된 값은 48 걸음에서 멈춘다.
pub fn walk_caps(mut read: impl FnMut(u32) -> Option<u32>, id: u8) -> Option<u32> {
    let status = read(0x04)? >> 16;
    if status & 0x10 == 0 {
        return None;
    }
    let mut p = read(0x34)? & 0xFC;
    for _ in 0..48 {
        if p < 0x40 {
            return None;
        }
        let v = read(p)?;
        if (v & 0xFF) as u8 == id {
            return Some(p);
        }
        p = (v >> 8) & 0xFC;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_decode() {
        // 64비트 메모리 BAR(Realtek BAR2 같은 모양): 하위 = 주소 | 0x4, 상위 = 위 32비트
        assert_eq!(decode_bar(0xF7C0_0004, 0), Some(Bar { addr: 0xF7C0_0000, io: false, is64: true }));
        assert_eq!(decode_bar(0x0000_0004, 0x1), Some(Bar { addr: 0x1_0000_0000, io: false, is64: true }));
        // 32비트 메모리·I/O
        assert_eq!(decode_bar(0xF7D0_0000, 0xDEAD), Some(Bar { addr: 0xF7D0_0000, io: false, is64: false }));
        assert_eq!(decode_bar(0xE001, 0), Some(Bar { addr: 0xE000, io: true, is64: false }));
        // 할당 안 됨
        assert_eq!(decode_bar(0, 0), None);
        assert_eq!(decode_bar(4, 0), None);
        assert_eq!(decode_bar(1, 0), None);
    }

    /// 설정 공간 모형: 0x34 → 0x40(PM, 0x01) → 0x50(MSI, 0x05) → 0x70(PCIe, 0x10) → 끝
    fn space(o: u32) -> Option<u32> {
        Some(match o {
            0x04 => 0x0010_0000, // 상태: 기능 목록 있음
            0x34 => 0x40,
            0x40 => 0x0000_5001,
            0x50 => 0x0080_7005,
            0x70 => 0x0002_0010,
            _ => 0,
        })
    }

    #[test]
    fn cap_walk() {
        assert_eq!(walk_caps(space, 0x05), Some(0x50));
        assert_eq!(walk_caps(space, 0x10), Some(0x70));
        assert_eq!(walk_caps(space, 0x11), None);
    }

    #[test]
    fn cap_walk_guards() {
        // 기능 목록 비트가 없으면 없음
        assert_eq!(walk_caps(|o| Some(if o == 0x04 { 0 } else { 0x40 }), 0x05), None);
        // 고리: 0x40 → 0x40 … 48 걸음에서 멈춘다
        assert_eq!(walk_caps(|o| Some(match o { 0x04 => 0x0010_0000, 0x34 => 0x40, _ => 0x0000_4001 }), 0x05), None);
        // 읽기 실패
        assert_eq!(walk_caps(|_| None, 0x05), None);
        // 0x40 미만 포인터(예약)는 거부
        assert_eq!(walk_caps(|o| Some(if o == 0x04 { 0x0010_0000 } else { 0x10 }), 0x05), None);
    }
}
