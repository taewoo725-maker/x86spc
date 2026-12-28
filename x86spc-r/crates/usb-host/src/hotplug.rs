// made in Kim.T.W. 수정일 : 2026-12-19
//! 켠 뒤에 새로 꽂힌 USB 장치 고르기 (계산만). IO 코어가 주소를 준 장치의 설정 서술자를 보고 무엇으로 쓸지 정한다.
//!
//! 순서는 처음 열거(`Xhci::enumerate`)와 같다: USB 메모리 → 키보드(무선 수신기의 키보드 쪽 포함) → USB 오디오 → 패드 후보 → 그 밖.

use crate::desc::{self, HidKbd};

/// 새로 꽂힌 장치의 종류 (설정 서술자만 보고 정함)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewDev {
    /// USB 메모리 (BOT)
    Stick,
    /// HID 부트 키보드
    Kbd(HidKbd),
    /// USB 오디오(UAC1·UAC2) 재생 장치 (재생 PCM 스트림이 있는 것 — 마이크뿐인 장치는 `Other`). 헤드셋·사운드카드는 볼륨 단추용 HID 를 함께 가져도 패드가 아니라 이것
    Audio,
    /// 그 밖의 HID 나 Xbox 360 — 게임패드일 수 있다(보고 서술자를 받아 봐야 앎)
    MaybePad,
    /// 쓰지 않는 장치
    Other,
}

/// 설정 서술자 `cfg` 로 종류를 정한다.
pub fn classify(cfg: &[u8]) -> NewDev {
    if desc::find_msc_bot(cfg).is_some() {
        return NewDev::Stick;
    }
    if let Some(k) = desc::find_hid_keyboard(cfg) {
        return NewDev::Kbd(k);
    }
    if crate::uac::find_audio(cfg).is_some() {
        return NewDev::Audio;
    }
    if desc::find_xbox360(cfg).is_some() || desc::find_hid_generic(cfg).is_some() {
        return NewDev::MaybePad;
    }
    NewDev::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 설정 서술자 머리(9) + 인터페이스들. `ifs` = (번호, 클래스, 하위, 방식, 끝점 주소, 끝점 종류)
    fn cfg(ifs: &[(u8, u8, u8, u8, u8, u8)]) -> std::vec::Vec<u8> {
        let mut c = std::vec![9, 2, 0, 0, ifs.len() as u8, 1, 0, 0xA0, 50];
        for &(n, cl, sc, pr, ep, ty) in ifs {
            c.extend_from_slice(&[9, 4, n, 0, 1, cl, sc, pr, 0]);
            if cl == 3 {
                c.extend_from_slice(&[9, 0x21, 0x11, 1, 0, 1, 0x22, 64, 0]);
            }
            c.extend_from_slice(&[7, 5, ep, ty, 8, 0, 2]);
        }
        let n = c.len() as u16;
        c[2..4].copy_from_slice(&n.to_le_bytes());
        c
    }

    #[test]
    fn unifying_receiver_is_a_keyboard() {
        // 046D:C52B: 0 = 부트 키보드, 1 = 부트 마우스, 2 = HID++ (03/00/00) — 키보드 쪽만 쓴다
        let c = cfg(&[(0, 3, 1, 1, 0x81, 3), (1, 3, 1, 2, 0x82, 3), (2, 3, 0, 0, 0x83, 3)]);
        assert!(matches!(classify(&c), NewDev::Kbd(k) if (k.iface, k.ep_addr) == (0, 0x81)));
    }

    #[test]
    fn plain_devices() {
        assert_eq!(classify(&cfg(&[(0, 3, 1, 2, 0x81, 3)])), NewDev::Other); // 부트 마우스는 쓰지 않음
        assert!(matches!(classify(&cfg(&[(0, 3, 1, 1, 0x81, 3)])), NewDev::Kbd(_)));
        // 게임패드(보고 방식 HID)
        assert_eq!(classify(&cfg(&[(0, 3, 0, 0, 0x81, 3)])), NewDev::MaybePad);
        // Xbox 360 유선
        assert_eq!(classify(&cfg(&[(0, 0xFF, 0x5D, 1, 0x81, 3)])), NewDev::MaybePad);
        // USB 메모리 (BOT: 08/06/50, 벌크 IN·OUT)
        let mut s = cfg(&[(0, 8, 6, 0x50, 0x81, 2)]);
        s.extend_from_slice(&[7, 5, 0x02, 2, 0, 2, 0]);
        s[9 + 4] = 2; // 끝점 2 개
        let n = s.len() as u16;
        s[2..4].copy_from_slice(&n.to_le_bytes());
        assert_eq!(classify(&s), NewDev::Stick);
        // 모르는 장치 (제조사 고유 FF/00/00 벌크)
        assert_eq!(classify(&cfg(&[(0, 0xFF, 0, 0, 0x81, 2)])), NewDev::Other);
        // 인터페이스가 더 있는 키보드(멀티미디어 키 03/00/00 은 패드 후보가 아니라 키보드로)
        assert!(matches!(classify(&cfg(&[(0, 3, 1, 1, 0x81, 3), (1, 3, 0, 0, 0x82, 3)])), NewDev::Kbd(_)));
    }
}
