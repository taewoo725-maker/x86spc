// made in Kim.T.W. 수정일 : 2026-12-19
//! UEFI 장치 경로에서 USB 위치 읽기 — "부팅 장치가 이 컨트롤러의 어느 포트(·허브 포트)에 있는가".
//!
//! 장치 경로의 USB 노드(종류 3, 하위 5, 길이 6)는 `부모 포트 번호`(**0부터**, EDK2 `UsbBus` 규칙)와 인터페이스 번호를 가진다.
//! 허브가 있으면 노드가 허브 단계마다 하나씩 이어진다. 우리 열거에서는 루트 포트가 **1부터**(PORTSC 순번), 허브 포트도 1부터이고
//! 경로 문자열(route string)은 첫 허브 포트가 가장 낮은 4비트다. 이 모듈은 그 둘을 이어 준다. 순수 계산이라 호스트에서 시험된다.

/// 장치 경로 바이트에서 USB 노드의 부모 포트 번호들을 앞(루트)에서부터 `out` 에 모은다. 모은 개수.
pub fn usb_ports(path: &[u8], out: &mut [u8; 8]) -> usize {
    let (mut i, mut n) = (0usize, 0usize);
    while i + 4 <= path.len() {
        let (ty, sub, len) = (path[i], path[i + 1], usize::from(u16::from_le_bytes([path[i + 2], path[i + 3]])));
        if ty == 0x7F || len < 4 || i + len > path.len() {
            break;
        }
        if ty == 3 && sub == 5 && len >= 6 {
            if n < out.len() {
                out[n] = path[i + 4];
            }
            n += 1;
        }
        i += len;
    }
    n.min(out.len())
}

/// 장치 경로의 USB 포트 목록(`ports`, 0부터)이 열거된 장치의 위치(`root_port` 1부터, `route` 경로 문자열)와 같은가.
/// 목록이 비었거나 5단을 넘으면 `false`.
pub fn matches(ports: &[u8], root_port: u8, route: u32) -> bool {
    if ports.is_empty() || ports.len() > 6 || ports[0].wrapping_add(1) != root_port {
        return false;
    }
    for (k, &p) in ports[1..].iter().enumerate() {
        if ((route >> (4 * k as u32)) & 0xF) != u32::from(p) + 1 {
            return false;
        }
    }
    // 허브 단계 수가 같아야 한다(남는 단계가 있으면 다른 장치)
    route >> (4 * (ports.len() as u32 - 1)) == 0
}

/// 장치 경로의 USB 포트 목록(`ports`, 0부터)을 열거 위치 `(루트 포트 1부터, 경로 문자열)` 로 바꾼다 — [`matches`] 의 거꾸로.
/// 목록이 비었거나 5단을 넘거나 포트 번호가 15 를 넘으면 `None`.
pub fn root_route(ports: &[u8]) -> Option<(u8, u32)> {
    if ports.is_empty() || ports.len() > 6 {
        return None;
    }
    let mut route = 0u32;
    for (k, &p) in ports[1..].iter().enumerate() {
        if p >= 15 {
            return None;
        }
        route |= (u32::from(p) + 1) << (4 * k as u32);
    }
    Some((ports[0].wrapping_add(1), route))
}

/// 쓰지 않고 둔 USB3 허브 뒤에 부팅 장치가 있어 못 찾은 것인가 — 장치 경로에 USB 위치가 있는데(`n_ports`) 그 위치의 저장장치가 없고(`found`)
/// USB3 허브를 건너뛴 경우. 그러면 컨트롤러를 펌웨어에 돌려줘야 한다(다른 USB 메모리를 부팅 장치로 잘못 쓰지 않게).
pub fn boot_behind_ignored_hub(usb3_hubs: u8, n_ports: usize, found: bool) -> bool {
    usb3_hubs > 0 && n_ports > 0 && !found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PciRoot·Pci 뒤에 USB 노드들: 루트 포트 2(0부터 1), 허브 포트 3(0부터 2), 인터페이스 0 …
    fn path(usb: &[(u8, u8)]) -> Vec<u8> {
        let mut p = vec![2, 1, 12, 0, 0x41, 0xD0, 0x0A, 0x0A, 0, 0, 0, 0]; // ACPI
        p.extend_from_slice(&[1, 1, 6, 0, 0, 20]); // PCI
        for &(port, iface) in usb {
            p.extend_from_slice(&[3, 5, 6, 0, port, iface]);
        }
        p.extend_from_slice(&[4, 1, 42, 0]); // 미디어 노드 따위(USB 아님) — 길이 42 라 잘려도 멈춰야 한다
        p
    }

    #[test]
    fn reads_usb_ports_in_order() {
        let mut o = [0u8; 8];
        assert_eq!(usb_ports(&path(&[(1, 0)]), &mut o), 1);
        assert_eq!(o[0], 1);
        assert_eq!(usb_ports(&path(&[(0, 0), (2, 0)]), &mut o), 2);
        assert_eq!(&o[..2], &[0, 2]);
        assert_eq!(usb_ports(&path(&[]), &mut o), 0);
        assert_eq!(usb_ports(&[], &mut o), 0);
        assert_eq!(usb_ports(&[3, 5, 6], &mut o), 0, "잘린 노드는 무시");
    }

    #[test]
    fn matches_root_and_hub_positions() {
        // 루트 포트(0부터 1) = 열거의 포트 2, 허브 없음(경로 문자열 0)
        assert!(matches(&[1], 2, 0));
        assert!(!matches(&[1], 1, 0));
        assert!(!matches(&[1], 3, 0));
        // 루트 포트 1 → 허브 포트 3(0부터 2): 경로 문자열 = 3
        assert!(matches(&[0, 2], 1, 3));
        assert!(!matches(&[0, 2], 1, 2));
        assert!(!matches(&[0, 2], 1, 0), "허브 밑 장치와 루트 장치는 다르다");
        assert!(!matches(&[1], 2, 3), "경로에 허브가 없는데 허브 밑 장치");
        // 두 단: 루트 포트 1 → 허브 포트 1 → 허브 포트 4 : route = 1 | (4 << 4)
        assert!(matches(&[0, 0, 3], 1, 0x41));
        assert!(!matches(&[0, 0, 3], 1, 0x01));
        assert!(!matches(&[], 1, 0));
    }
}

#[cfg(test)]
mod root_route_tests {
    use super::*;

    #[test]
    fn round_trip() {
        assert_eq!(root_route(&[1]), Some((2, 0)));
        assert_eq!(root_route(&[1, 2]), Some((2, 0x3)));
        assert_eq!(root_route(&[0, 3, 0]), Some((1, 0x14)));
        for ports in [&[1u8][..], &[1, 2], &[0, 3, 0], &[5, 1, 2, 3]] {
            let (r, s) = root_route(ports).unwrap();
            assert!(matches(ports, r, s), "{ports:?}");
        }
        assert_eq!(root_route(&[]), None);
        assert_eq!(root_route(&[1, 15]), None);
    }
}

#[cfg(test)]
mod ignored_hub_tests {
    use super::*;

    #[test]
    fn give_back_only_when_boot_stick_is_not_found_behind_a_skipped_hub() {
        assert!(boot_behind_ignored_hub(1, 2, false));
        assert!(!boot_behind_ignored_hub(1, 1, true), "부팅 장치를 찾았으면 USB3 허브는 상관없음");
        assert!(!boot_behind_ignored_hub(0, 1, false), "건너뛴 허브가 없으면 예전 그대로");
        assert!(!boot_behind_ignored_hub(1, 0, false), "부팅 위치를 모름");
    }
}
