// made in Kim.T.W. 수정일 : 2026-11-26
//! USB CDC-ECM(이더넷 제어 모델, 분류 02·하위 06) — 표준 USB 이더넷 클래스. 하드웨어를 만지지 않는 **계산 부분**: 설정 서술자 해석·요청 만들기·MAC 문자열 읽기.
//!
//! 9.0.23 에는 없는 드라이버다(Realtek 은 제조사 전용 방식). QEMU `usb-net`(CDC-ECM 설정을 가짐)으로 통신을 시험할 수 있고 일부 USB 랜·휴대폰 테더링이 쓴다.
//! 모양: 통신 인터페이스(02/06, 인터럽트 IN 끝점은 쓰지 않음) + 데이터 인터페이스(0A) — 대체 설정 0 에는 끝점이 없고, 대체 설정 1 에 벌크 IN·OUT 이 있다.
//! 벌크로는 **이더넷 프레임 하나가 전송 하나**(마지막이 짧은 패킷, 최대 크기의 배수면 길이 0 패킷)이고 머리글이 없다.
//! 이더넷 네트워킹 기능 서술자(0x24/0x0F)의 `iMACAddress` 가 가리키는 문자열 서술자가 MAC(16진 문자 12개, UTF-16LE).

use crate::desc::Setup;

/// 설정 서술자에서 찾은 ECM 장치.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ecm {
    pub config_value: u8,
    /// 통신 인터페이스 번호 (패킷 필터 요청의 wIndex)
    pub comm_iface: u8,
    /// 데이터 인터페이스 번호와, 벌크 끝점이 있는 대체 설정 번호
    pub data_iface: u8,
    pub data_alt: u8,
    pub in_ep: u8,
    pub in_max_packet: u16,
    pub out_ep: u8,
    pub out_max_packet: u16,
    /// MAC 주소 문자열 서술자 번호 (0 = 없음)
    pub mac_string: u8,
    /// 최대 세그먼트 크기(보통 1514)
    pub max_segment: u16,
}

/// 설정 서술자 하나(`wTotalLength` 만큼)에서 ECM 인터페이스 쌍을 찾는다. 벌크 IN·OUT 이 둘 다 있는 데이터 인터페이스가 없으면 `None`.
pub fn find_ecm(cfg: &[u8]) -> Option<Ecm> {
    if cfg.len() < 9 || cfg[1] != 2 {
        return None;
    }
    let config_value = cfg[5];
    let mut comm: Option<u8> = None;
    let mut union_data: Option<u8> = None;
    let mut mac_string = 0u8;
    let mut max_segment = 1514u16;
    // 지금 보고 있는 인터페이스: (번호, 대체, 분류)
    let mut cur = (0u8, 0u8, 0u8);
    // 데이터 인터페이스 후보: (번호, 대체, in, in_mps, out, out_mps)
    let mut cand: Option<(u8, u8, u8, u16, u8, u16)> = None;
    let mut found: Option<(u8, u8, u8, u16, u8, u16)> = None;
    let mut i = 0usize;
    while i + 2 <= cfg.len() {
        let len = usize::from(cfg[i]);
        if len < 2 || i + len > cfg.len() {
            break;
        }
        let d = &cfg[i..i + len];
        match d[1] {
            4 if len >= 9 => {
                // 앞 후보가 완성됐으면 확정(첫 것만)
                if let Some(c) = cand.take()
                    && c.2 != 0
                    && c.4 != 0
                    && found.is_none()
                {
                    found = Some(c);
                }
                cur = (d[2], d[3], d[5]);
                if d[5] == 0x02 && d[6] == 0x06 && comm.is_none() {
                    comm = Some(d[2]);
                }
                if d[5] == 0x0A {
                    cand = Some((d[2], d[3], 0, 0, 0, 0));
                }
            }
            0x24 if len >= 4 && cur.2 == 0x02 => match d[2] {
                // 연합(union): 주 인터페이스, 종속 인터페이스
                0x06 if len >= 5 && union_data.is_none() => union_data = Some(d[4]),
                // 이더넷 네트워킹
                0x0F if len >= 13 => {
                    mac_string = d[3];
                    max_segment = u16::from_le_bytes([d[8], d[9]]);
                }
                _ => {}
            },
            5 if len >= 7 && d[3] & 3 == 2 => {
                if let Some(c) = cand.as_mut()
                    && cur.2 == 0x0A
                {
                    let mps = u16::from_le_bytes([d[4], d[5]]) & 0x7ff;
                    if d[2] & 0x80 != 0 && c.2 == 0 {
                        c.2 = d[2];
                        c.3 = mps;
                    } else if d[2] & 0x80 == 0 && c.4 == 0 {
                        c.4 = d[2];
                        c.5 = mps;
                    }
                }
            }
            _ => {}
        }
        i += len;
    }
    if let Some(c) = cand.take()
        && c.2 != 0
        && c.4 != 0
        && found.is_none()
    {
        found = Some(c);
    }
    let comm_iface = comm?;
    let (data_iface, data_alt, in_ep, in_max_packet, out_ep, out_max_packet) = found?;
    // 연합 서술자가 있으면 그것과 맞아야 함 (없으면 통신 + 1 로 보지 않고 있는 그대로 받아들임)
    if let Some(u) = union_data
        && u != data_iface
    {
        return None;
    }
    Some(Ecm { config_value, comm_iface, data_iface, data_alt, in_ep, in_max_packet, out_ep, out_max_packet, mac_string, max_segment })
}

/// 문자열 서술자 읽기 요청 (언어 `lang`, 보통 0x0409).
pub fn get_string(index: u8, lang: u16, len: u16) -> Setup {
    let (l, v) = (lang.to_le_bytes(), len.to_le_bytes());
    [0x80, 6, index, 3, l[0], l[1], v[0], v[1]]
}

/// SET_ETHERNET_PACKET_FILTER (클래스 요청 0x43, 통신 인터페이스로).
pub fn set_packet_filter(comm_iface: u8, filter: u16) -> Setup {
    let (f, i) = (filter.to_le_bytes(), u16::from(comm_iface).to_le_bytes());
    [0x21, 0x43, f[0], f[1], i[0], i[1], 0, 0]
}

/// 패킷 필터 비트: 모든 멀티캐스트(비트 1)·내 주소로 온 것(비트 2)·방송(비트 3)
pub const FILTER_DEFAULT: u16 = 0x0002 | 0x0004 | 0x0008;

/// 문자열 서술자(길이·종류 2바이트 + UTF-16LE)에서 MAC 을 읽는다: 16진 문자 12개(대소문자 무관).
pub fn parse_mac_string(b: &[u8]) -> Option<[u8; 6]> {
    if b.len() < 2 + 24 || b[1] != 3 {
        return None;
    }
    let n = usize::from(b[0]).min(b.len());
    if n < 2 + 24 {
        return None;
    }
    let mut out = [0u8; 6];
    for (k, o) in out.iter_mut().enumerate() {
        let hi = hex(b[2 + 4 * k], b[3 + 4 * k])?;
        let lo = hex(b[4 + 4 * k], b[5 + 4 * k])?;
        *o = hi << 4 | lo;
    }
    Some(out)
}

fn hex(lo: u8, hi: u8) -> Option<u8> {
    if hi != 0 {
        return None;
    }
    match lo {
        b'0'..=b'9' => Some(lo - b'0'),
        b'a'..=b'f' => Some(lo - b'a' + 10),
        b'A'..=b'F' => Some(lo - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// QEMU `usb-net` 의 CDC 설정과 같은 모양(통신 인터페이스 + 기능 서술자 + 인터럽트 끝점, 데이터 인터페이스 대체 0/1)
    fn sample(config_value: u8) -> std::vec::Vec<u8> {
        let mut v = std::vec![
            9, 2, 0, 0, 2, config_value, 0, 0xA0, 50, // 설정 (wTotalLength 는 뒤에서 채움)
            9, 4, 0, 0, 1, 0x02, 0x06, 0x00, 0, // 통신 인터페이스
            5, 0x24, 0x00, 0x10, 0x01, // 머리
            5, 0x24, 0x06, 0, 1, // 연합: 주 0, 종속 1
            13, 0x24, 0x0F, 4, 0, 0, 0, 0, 0xEA, 0x05, 0, 0, 0, // 이더넷 네트워킹: iMAC=4, 세그먼트 1514
            7, 5, 0x81, 3, 16, 0, 11, // 인터럽트 IN
            9, 4, 1, 0, 0, 0x0A, 0x00, 0x00, 0, // 데이터 대체 0 (끝점 없음)
            9, 4, 1, 1, 2, 0x0A, 0x00, 0x00, 0, // 데이터 대체 1
            7, 5, 0x82, 2, 0, 2, 0, // 벌크 IN 512
            7, 5, 0x03, 2, 0, 2, 0, // 벌크 OUT 512
        ];
        let n = v.len() as u16;
        v[2..4].copy_from_slice(&n.to_le_bytes());
        v
    }

    #[test]
    fn finds_ecm_pair_and_endpoints() {
        let e = find_ecm(&sample(2)).unwrap();
        assert_eq!(
            e,
            Ecm { config_value: 2, comm_iface: 0, data_iface: 1, data_alt: 1, in_ep: 0x82, in_max_packet: 512, out_ep: 0x03, out_max_packet: 512, mac_string: 4, max_segment: 1514 }
        );
    }

    #[test]
    fn rejects_other_configs() {
        // 통신 인터페이스만 (RNDIS 는 분류 02/02 + 벌크 데이터 0A) → 02/06 이 아니라 None
        let mut v = sample(1);
        v[9 + 6] = 0x02; // 하위 클래스 06 → 02
        assert_eq!(find_ecm(&v), None);
        // 연합이 다른 인터페이스를 가리키면 None
        let mut w = sample(1);
        let at = w.windows(5).position(|x| x == [5, 0x24, 0x06, 0, 1]).unwrap();
        w[at + 4] = 7;
        assert_eq!(find_ecm(&w), None);
        assert_eq!(find_ecm(&[]), None);
        assert_eq!(find_ecm(&[9, 1, 0, 0, 0, 0, 0, 0, 0]), None);
        // 벌크 끝점이 없는 데이터 인터페이스만 → None
        let mut x = sample(1);
        x.truncate(x.len() - 14);
        let n = x.len() as u16;
        x[2..4].copy_from_slice(&n.to_le_bytes());
        assert_eq!(find_ecm(&x), None);
    }

    #[test]
    fn mac_string_and_requests() {
        let mut s = std::vec![26u8, 3];
        for c in b"525400123456" {
            s.extend_from_slice(&[*c, 0]);
        }
        assert_eq!(parse_mac_string(&s), Some([0x52, 0x54, 0x00, 0x12, 0x34, 0x56]));
        let mut up = s.clone();
        up[2] = b'a';
        up[4] = b'F';
        assert_eq!(parse_mac_string(&up).map(|m| m[0]), Some(0xAF));
        let mut bad = s.clone();
        bad[2] = b'g';
        assert_eq!(parse_mac_string(&bad), None);
        assert_eq!(parse_mac_string(&s[..10]), None);
        assert_eq!(get_string(4, 0x0409, 255), [0x80, 6, 4, 3, 0x09, 0x04, 255, 0]);
        assert_eq!(set_packet_filter(0, FILTER_DEFAULT), [0x21, 0x43, 0x0E, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn any_bytes_never_panic() {
        let mut seed = 5u32;
        let base = sample(1);
        for _ in 0..3000 {
            let mut v = base.clone();
            for _ in 0..4 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let i = (seed >> 8) as usize % v.len();
                v[i] = (seed >> 24) as u8;
            }
            let _ = find_ecm(&v);
            let _ = parse_mac_string(&v);
        }
    }
}
