// made in Kim.T.W. 수정일 : 2026-11-24
//! 파티션 찾기: MBR(주 파티션 4개)·GPT. 파티션 표가 없는 디스크(플로피 모양, "superfloppy")는 LBA 0 하나로 본다.

use crate::{BlockRead, IoError};

/// 파티션 하나.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Partition {
    /// 시작 LBA
    pub start: u64,
    /// 섹터 수(모르면 0 — 파티션 표가 없는 디스크)
    pub sectors: u64,
    /// MBR 파티션 종류 값(GPT 는 0xEE, 표 없음은 0)
    pub kind: u8,
    /// 표에서의 번호(0부터)
    pub index: u8,
}

fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn le64(b: &[u8], o: usize) -> u64 {
    u64::from(le32(b, o)) | (u64::from(le32(b, o + 4)) << 32)
}

/// 부트 섹터처럼 보이는지(점프 명령 + 55AA).
fn looks_like_vbr(s: &[u8; 512]) -> bool {
    s[510] == 0x55 && s[511] == 0xAA && (s[0] == 0xEB || s[0] == 0xE9)
}

/// 디스크의 파티션들을 `out`에 채우고 개수를 돌려준다.
pub fn scan<R: BlockRead>(r: &mut R, out: &mut [Partition]) -> Result<usize, IoError> {
    let mut s0 = [0u8; 512];
    r.read(0, &mut s0)?;
    if s0[510] != 0x55 || s0[511] != 0xAA {
        return Ok(0);
    }
    // 파티션 표가 없는 디스크: LBA 0 자체가 파일 시스템 부트 섹터
    let entries_look_valid = (0..4).all(|i| matches!(s0[446 + i * 16], 0x00 | 0x80));
    if looks_like_vbr(&s0) && !entries_look_valid {
        if let Some(o) = out.first_mut() {
            *o = Partition { start: 0, sectors: 0, kind: 0, index: 0 };
            return Ok(1);
        }
        return Ok(0);
    }
    // GPT 보호 MBR
    if s0[446 + 4] == 0xEE {
        return scan_gpt(r, out);
    }
    let mut n = 0;
    for i in 0..4 {
        let e = &s0[446 + i * 16..446 + (i + 1) * 16];
        let kind = e[4];
        let (start, count) = (u64::from(le32(e, 8)), u64::from(le32(e, 12)));
        if kind == 0 || count == 0 || matches!(kind, 0x05 | 0x0F | 0x85) {
            continue; // 빈 칸·확장 파티션(논리 파티션은 아직 안 읽음)
        }
        if n < out.len() {
            out[n] = Partition { start, sectors: count, kind, index: i as u8 };
            n += 1;
        }
    }
    // 표가 비었는데 LBA 0 이 부트 섹터이면 그것 하나
    if n == 0
        && looks_like_vbr(&s0)
        && let Some(o) = out.first_mut()
    {
        *o = Partition { start: 0, sectors: 0, kind: 0, index: 0 };
        return Ok(1);
    }
    Ok(n)
}

fn scan_gpt<R: BlockRead>(r: &mut R, out: &mut [Partition]) -> Result<usize, IoError> {
    let mut h = [0u8; 512];
    r.read(1, &mut h)?;
    if &h[..8] != b"EFI PART" {
        return Ok(0);
    }
    let (entries_lba, count, size) = (le64(&h, 72), le32(&h, 80), le32(&h, 84) as usize);
    if !(128..=512).contains(&size) || count == 0 || count > 1024 {
        return Ok(0);
    }
    let per = 512 / size;
    let mut n = 0;
    let mut sec = [0u8; 512];
    for i in 0..count as usize {
        if i % per == 0 {
            r.read(entries_lba + (i / per) as u64, &mut sec)?;
        }
        let e = &sec[(i % per) * size..(i % per + 1) * size];
        if e[..16].iter().all(|&b| b == 0) {
            continue; // 안 쓰는 칸
        }
        let (first, last) = (le64(e, 32), le64(e, 40));
        if last < first {
            continue;
        }
        if n < out.len() {
            out[n] = Partition { start: first, sectors: last - first + 1, kind: 0xEE, index: i as u8 };
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    #[test]
    fn mbr_partition_found() {
        let mut d = load("mbr_fat32.img");
        let mut p = [Partition::default(); 4];
        let n = scan(&mut d, &mut p).unwrap();
        assert_eq!(n, 1);
        assert_eq!((p[0].start, p[0].kind), (2048, 0x0C));
        assert!(p[0].sectors > 60_000);
    }

    #[test]
    fn superfloppy_is_one_partition_at_zero() {
        for name in ["fat12.img", "fat16.img"] {
            let mut d = load(name);
            let mut p = [Partition::default(); 4];
            assert_eq!(scan(&mut d, &mut p).unwrap(), 1, "{name}");
            assert_eq!(p[0].start, 0);
        }
    }

    /// GPT: 보호 MBR + 헤더 + 항목 하나를 직접 만든다.
    #[test]
    fn gpt_entry() {
        let mut data = vec![0u8; 512 * 40];
        data[446 + 4] = 0xEE;
        data[510] = 0x55;
        data[511] = 0xAA;
        let h = &mut data[512..1024];
        h[..8].copy_from_slice(b"EFI PART");
        h[72..80].copy_from_slice(&2u64.to_le_bytes());
        h[80..84].copy_from_slice(&4u32.to_le_bytes());
        h[84..88].copy_from_slice(&128u32.to_le_bytes());
        let e = &mut data[1024 + 128..1024 + 256]; // 두 번째 항목
        e[0] = 0xA2;
        e[32..40].copy_from_slice(&2048u64.to_le_bytes());
        e[40..48].copy_from_slice(&4095u64.to_le_bytes());
        let mut d = ImageDisk { data, reads: 0 };
        let mut p = [Partition::default(); 4];
        assert_eq!(scan(&mut d, &mut p).unwrap(), 1);
        assert_eq!((p[0].start, p[0].sectors, p[0].index), (2048, 2048, 1));
    }
}
