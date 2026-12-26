// made in Kim.T.W. 수정일 : 2026-12-17
//! ACPI 직접 끄기(S5)에 필요한 값 풀이 — 순수 함수(PC 에서 시험).

/// DSDT 의 AML 에서 `_S5_` 묶음을 찾아 (SLP_TYPa, SLP_TYPb) 를 돌려준다. 모양이 다르면 `None`.
/// 모양: `"_S5_"  0x12(Package)  PkgLength  개수  값  값 …`, 값은 `0x0A nn` 또는 `0x00`(0) · `0x01`(1).
pub fn parse_s5(aml: &[u8]) -> Option<(u8, u8)> {
    for i in 0..aml.len() {
        if !aml[i..].starts_with(b"_S5_") || aml.get(i + 4) != Some(&0x12) {
            continue;
        }
        // PkgLength 의 위 2비트 = 뒤따르는 바이트 수. 그 다음이 개수
        let mut p = i + 5 + usize::from(*aml.get(i + 5)? >> 6) + 1;
        if *aml.get(p)? < 2 {
            continue;
        }
        p += 1;
        let mut next = || -> Option<u8> {
            let v = match *aml.get(p)? {
                0x0A => {
                    p += 1;
                    *aml.get(p)?
                }
                v @ (0 | 1) => v,
                _ => return None,
            };
            p += 1;
            (v <= 7).then_some(v)
        };
        let a = next()?;
        let b = next()?;
        return Some((a, b));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::parse_s5;

    #[test]
    fn s5_package_forms() {
        // Intel 실기에서 흔한 모양: Name(_S5_, Package(4){7,0,0,0})
        assert_eq!(parse_s5(b"\x08_S5_\x12\x07\x04\x0a\x07\x00\x00\x00"), Some((7, 0)));
        // QEMU 모양: 바이트 접두어 없이 0, 0
        assert_eq!(parse_s5(b"\x08_S5_\x12\x06\x04\x00\x00\x00\x00"), Some((0, 0)));
        // 두 바이트 PkgLength
        assert_eq!(parse_s5(b"_S5_\x12\x48\x00\x04\x0a\x05\x0a\x05\x00\x00"), Some((5, 5)));
    }

    #[test]
    fn s5_rejects_other_shapes() {
        assert_eq!(parse_s5(b""), None);
        assert_eq!(parse_s5(b"_S5_"), None);
        assert_eq!(parse_s5(b"_S5_\x08\x00"), None);
        assert_eq!(parse_s5(b"_S5_\x12\x07\x04\x0b\x07\x00"), None);
        assert_eq!(parse_s5(b"_S5_\x12\x07\x04\x0a\x70\x00"), None);
    }
}
