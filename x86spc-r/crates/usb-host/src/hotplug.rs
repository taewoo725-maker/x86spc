// made in Kim.T.W. 수정일 : 2026-12-19
//! 켠 뒤에 새로 꽂힌 USB 장치 고르기 (계산만). IO 코어가 주소를 준 장치의 설정 서술자를 보고 무엇으로 쓸지 정하고,
//! 미리 잡아 둔 빈 키보드·마우스 손잡이 중 어느 것에 붙일지 고른다.
//!
//! 순서는 처음 열거(`Xhci::enumerate`)와 같다: USB 메모리 → 키보드(+마우스, 무선 수신기) → 마우스 → USB 오디오 → 패드 후보 → 그 밖.

use crate::desc::{self, HidKbd};

/// 새로 꽂힌 장치의 종류 (설정 서술자만 보고 정함)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewDev {
    /// USB 메모리 (BOT)
    Stick,
    /// 키보드와 마우스가 한 장치의 서로 다른 인터페이스 (로지텍 Unifying 같은 무선 수신기)
    KbdMouse { kbd: HidKbd, mouse: HidKbd },
    /// HID 부트 키보드
    Kbd(HidKbd),
    /// HID 부트 마우스
    Mouse(HidKbd),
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
    match (desc::find_hid_keyboard(cfg), desc::find_hid_mouse(cfg)) {
        (Some(k), Some(m)) if k.iface != m.iface && k.config_value == m.config_value => return NewDev::KbdMouse { kbd: k, mouse: m },
        (Some(k), _) => return NewDev::Kbd(k),
        (None, Some(m)) => return NewDev::Mouse(m),
        (None, None) => {}
    }
    if crate::uac::find_audio(cfg).is_some() {
        return NewDev::Audio;
    }
    if desc::find_xbox360(cfg).is_some() || desc::find_hid_generic(cfg).is_some() {
        return NewDev::MaybePad;
    }
    NewDev::Other
}

/// 빈 손잡이 한 칸의 모습
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Spare {
    /// 장치가 안 붙어 있다
    pub free: bool,
    /// 자기 장치 버퍼(슬롯 문맥·EP0 링)가 있다. 무선 수신기의 마우스 쪽은 키보드 쪽 장치를 같이 쓰므로 없어도 된다
    pub own_dev: bool,
}

/// `kind` 를 붙일 (키보드 칸, 마우스 칸). 둘 다 `None` 이면 빈 손잡이가 없다.
/// - 키보드+마우스: 키보드 칸은 장치 버퍼가 있어야 하고, 마우스 칸은 버퍼 없는 것을 먼저 쓴다(버퍼 있는 칸은 따로 꽂을 마우스 몫으로 남김).
///   키보드 칸이 없으면 마우스만(버퍼 있는 칸), 마우스 칸이 없으면 키보드만 붙인다.
/// - 키보드 / 마우스: 장치 버퍼가 있는 빈 칸.
pub fn pick(kind: &NewDev, kbds: &[Spare], mice: &[Spare]) -> (Option<usize>, Option<usize>) {
    let with_dev = |s: &[Spare]| s.iter().position(|s| s.free && s.own_dev);
    match kind {
        NewDev::KbdMouse { .. } => match with_dev(kbds) {
            Some(k) => (Some(k), mice.iter().position(|s| s.free && !s.own_dev).or_else(|| with_dev(mice))),
            None => (None, with_dev(mice)),
        },
        NewDev::Kbd(_) => (with_dev(kbds), None),
        NewDev::Mouse(_) => (None, with_dev(mice)),
        _ => (None, None),
    }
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
    fn unifying_receiver_is_kbd_and_mouse() {
        // 046D:C52B: 0 = 부트 키보드, 1 = 부트 마우스, 2 = HID++ (03/00/00)
        let c = cfg(&[(0, 3, 1, 1, 0x81, 3), (1, 3, 1, 2, 0x82, 3), (2, 3, 0, 0, 0x83, 3)]);
        match classify(&c) {
            NewDev::KbdMouse { kbd, mouse } => {
                assert_eq!((kbd.iface, kbd.ep_addr), (0, 0x81));
                assert_eq!((mouse.iface, mouse.ep_addr), (1, 0x82));
            }
            k => panic!("{k:?}"),
        }
    }

    #[test]
    fn plain_devices() {
        assert!(matches!(classify(&cfg(&[(0, 3, 1, 2, 0x81, 3)])), NewDev::Mouse(m) if m.ep_addr == 0x81));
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
        // 키보드 하나에 마우스 같은 인터페이스는 없는 키보드(멀티미디어 키 03/00/00 은 패드 후보가 아니라 키보드로)
        assert!(matches!(classify(&cfg(&[(0, 3, 1, 1, 0x81, 3), (1, 3, 0, 0, 0x82, 3)])), NewDev::Kbd(_)));
    }

    const F: Spare = Spare { free: true, own_dev: true };
    const FS: Spare = Spare { free: true, own_dev: false };
    const B: Spare = Spare { free: false, own_dev: true };

    #[test]
    fn picks_spares() {
        let combo = classify(&cfg(&[(0, 3, 1, 1, 0x81, 3), (1, 3, 1, 2, 0x82, 3)]));
        let mouse = classify(&cfg(&[(0, 3, 1, 2, 0x81, 3)]));
        let kbd = classify(&cfg(&[(0, 3, 1, 1, 0x81, 3)]));
        // 켤 때 수신기(키보드 0 + 버퍼 없는 마우스 0)를 뺐다 다시 꽂음: 같은 칸으로
        assert_eq!(pick(&combo, &[F, F], &[FS, F]), (Some(0), Some(0)));
        // 그 뒤 다른 마우스: 버퍼 있는 마우스 1
        assert_eq!(pick(&mouse, &[B, F], &[B, F]), (None, Some(1)));
        // 버퍼 없는 마우스 칸만 남으면 따로 꽂는 마우스는 못 붙인다
        assert_eq!(pick(&mouse, &[B, F], &[FS, B]), (None, None));
        // 키보드 칸이 없으면 수신기는 마우스만, 마우스 칸이 없으면 키보드만
        assert_eq!(pick(&combo, &[B, B], &[FS, F]), (None, Some(1)));
        assert_eq!(pick(&combo, &[B, F], &[B, B]), (Some(1), None));
        assert_eq!(pick(&kbd, &[B, F], &[F, F]), (Some(1), None));
        assert_eq!(pick(&kbd, &[B, B], &[F, F]), (None, None));
        assert_eq!(pick(&NewDev::Stick, &[F], &[F]), (None, None));
    }
}
