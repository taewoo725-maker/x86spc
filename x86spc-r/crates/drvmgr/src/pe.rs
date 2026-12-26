// made in Kim.T.W. 수정일 : 2026-12-19
//! 작은 PE 적재기 (드라이버 블록 .DRV 용) — 펌웨어의 LoadImage 를 쓰지 않는다.
//!
//! 하는 일: 머리 확인(x86-64 PE32+) → 구역(section)을 새 자리에 펼침(파일에 없는 뒷부분은 0) → 재배치(DIR64 만) 적용 → 진입점 자리를 알려 줌.
//! 하지 않는 일(있으면 거절): 가져오기(import — 드라이버는 아무 함수도 가져오면 안 된다), DIR64 아닌 재배치, TLS·지연 가져오기.
//! 이 파일에는 `unsafe` 가 없다: 펼칠 곳은 부르는 쪽이 준 바이트 칸이고, 진입점을 부르는 일은 [`crate::load`] 가 한다.

/// 거절 까닭
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeErr {
    /// 머리가 짧거나 'MZ'·'PE' 표지가 없음
    NotPe,
    /// x86-64(0x8664) PE32+(0x20B) 가 아님
    WrongMachine,
    /// 구역·머리 크기·자리가 파일·이미지를 벗어남
    Bounds,
    /// 가져오기 표가 있음 (드라이버는 아무것도 가져오면 안 된다)
    Imports,
    /// DIR64(10)·ABSOLUTE(0) 가 아닌 재배치
    Reloc(u16),
    /// TLS·지연 가져오기 같은 쓰지 않는 표가 있음
    Unsupported,
    /// 펼칠 칸이 이미지 크기보다 작음
    Small,
    /// 이미지가 너무 큼 (16 MiB 넘음)
    TooBig,
}

/// 머리에서 읽은 것
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeInfo {
    /// 메모리에 펼친 크기 (`SizeOfImage`)
    pub image_size: usize,
    /// 진입점 자리 (이미지 시작에서)
    pub entry: usize,
    /// 링커가 정한 시작 주소 (재배치 기준)
    pub image_base: u64,
    /// 머리 크기 (`SizeOfHeaders`)
    pub headers: usize,
    /// 구역 표 자리·수
    sect_off: usize,
    nsect: usize,
    /// 재배치 표 (자리, 크기)
    reloc: (usize, usize),
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

/// 가장 큰 이미지
pub const MAX_IMAGE: usize = 16 << 20;

/// 머리를 읽고 확인한다
pub fn parse(img: &[u8]) -> Result<PeInfo, PeErr> {
    if img.len() < 0x40 || &img[..2] != b"MZ" {
        return Err(PeErr::NotPe);
    }
    let pe = u32_at(img, 0x3C).ok_or(PeErr::NotPe)? as usize;
    if img.get(pe..pe + 4) != Some(b"PE\0\0") {
        return Err(PeErr::NotPe);
    }
    let coff = pe + 4;
    let machine = u16_at(img, coff).ok_or(PeErr::NotPe)?;
    let nsect = usize::from(u16_at(img, coff + 2).ok_or(PeErr::NotPe)?);
    let opt_size = usize::from(u16_at(img, coff + 16).ok_or(PeErr::NotPe)?);
    let opt = coff + 20;
    let magic = u16_at(img, opt).ok_or(PeErr::NotPe)?;
    if machine != 0x8664 || magic != 0x20B {
        return Err(PeErr::WrongMachine);
    }
    let entry = u32_at(img, opt + 16).ok_or(PeErr::Bounds)? as usize;
    let image_base = u64_at(img, opt + 24).ok_or(PeErr::Bounds)?;
    let image_size = u32_at(img, opt + 56).ok_or(PeErr::Bounds)? as usize;
    let headers = u32_at(img, opt + 60).ok_or(PeErr::Bounds)? as usize;
    let ndir = u32_at(img, opt + 108).ok_or(PeErr::Bounds)? as usize;
    if image_size > MAX_IMAGE {
        return Err(PeErr::TooBig);
    }
    if headers > img.len() || headers > image_size || entry >= image_size || opt_size < 112 {
        return Err(PeErr::Bounds);
    }
    let dir = |i: usize| -> (usize, usize) {
        if i >= ndir || 112 + 8 * i + 8 > opt_size {
            return (0, 0);
        }
        (u32_at(img, opt + 112 + 8 * i).unwrap_or(0) as usize, u32_at(img, opt + 116 + 8 * i).unwrap_or(0) as usize)
    };
    // 1 = 가져오기, 9 = TLS, 13 = 지연 가져오기
    if dir(1).1 != 0 {
        return Err(PeErr::Imports);
    }
    if dir(9).1 != 0 || dir(13).1 != 0 {
        return Err(PeErr::Unsupported);
    }
    let reloc = dir(5);
    let sect_off = opt + opt_size;
    if sect_off + nsect * 40 > img.len() || sect_off + nsect * 40 > headers {
        return Err(PeErr::Bounds);
    }
    let info = PeInfo { image_size, entry, image_base, headers, sect_off, nsect, reloc };
    // 구역 확인
    for i in 0..nsect {
        let (va, vs, raw, rs) = sect(img, &info, i).ok_or(PeErr::Bounds)?;
        if va.checked_add(vs.max(rs.min(vs))).is_none_or(|e| e > image_size) || raw.checked_add(rs).is_none_or(|e| e > img.len()) {
            return Err(PeErr::Bounds);
        }
    }
    if reloc.0.checked_add(reloc.1).is_none_or(|e| e > image_size) {
        return Err(PeErr::Bounds);
    }
    Ok(info)
}

/// 구역 `i`: (메모리 자리, 메모리 크기, 파일 자리, 파일에서 옮길 크기)
fn sect(img: &[u8], p: &PeInfo, i: usize) -> Option<(usize, usize, usize, usize)> {
    let s = p.sect_off + 40 * i;
    let vs = u32_at(img, s + 8)? as usize;
    let va = u32_at(img, s + 12)? as usize;
    let rs = u32_at(img, s + 16)? as usize;
    let raw = u32_at(img, s + 20)? as usize;
    // 파일 쪽이 메모리 크기보다 크면(정렬 때문에) 메모리 크기만큼만
    let vs = if vs == 0 { rs } else { vs };
    Some((va, vs, raw, rs.min(vs)))
}

/// `dst`(이미지 크기 이상, 0 으로 채워져 있지 않아도 됨)에 펼치고 `dst_base`(그 칸의 실제 주소) 기준으로 재배치한다.
/// 돌려주는 값: 고친 재배치 수
pub fn map(img: &[u8], dst: &mut [u8], dst_base: u64) -> Result<usize, PeErr> {
    let p = parse(img)?;
    if dst.len() < p.image_size {
        return Err(PeErr::Small);
    }
    dst[..p.image_size].fill(0);
    dst[..p.headers].copy_from_slice(&img[..p.headers]);
    for i in 0..p.nsect {
        let (va, _vs, raw, rs) = sect(img, &p, i).ok_or(PeErr::Bounds)?;
        dst[va..va + rs].copy_from_slice(&img[raw..raw + rs]);
    }
    // 재배치: 덩어리마다 (쪽 주소 4, 덩어리 크기 4, 항목 2 바이트 × n)
    let delta = dst_base.wrapping_sub(p.image_base);
    let (mut o, end) = (p.reloc.0, p.reloc.0 + p.reloc.1);
    let mut fixed = 0usize;
    while o + 8 <= end {
        let page = u32_at(dst, o).ok_or(PeErr::Bounds)? as usize;
        let size = u32_at(dst, o + 4).ok_or(PeErr::Bounds)? as usize;
        if size < 8 || o + size > end {
            return Err(PeErr::Bounds);
        }
        let mut e = o + 8;
        while e + 2 <= o + size {
            let v = u16_at(dst, e).ok_or(PeErr::Bounds)?;
            e += 2;
            let (ty, off) = (v >> 12, usize::from(v & 0xFFF));
            match ty {
                0 => {}
                10 => {
                    let at = page + off;
                    let old = u64_at(dst, at).filter(|_| at + 8 <= p.image_size).ok_or(PeErr::Bounds)?;
                    dst[at..at + 8].copy_from_slice(&old.wrapping_add(delta).to_le_bytes());
                    fixed += 1;
                }
                t => return Err(PeErr::Reloc(t)),
            }
        }
        o += size;
    }
    Ok(fixed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// 구역 하나·재배치 하나짜리 작은 PE 를 만든다
    pub(crate) fn tiny_pe(imports: bool) -> Vec<u8> {
        let mut b = std::vec![0u8; 0x600];
        b[..2].copy_from_slice(b"MZ");
        b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        let coff = 0x84;
        b[coff..coff + 2].copy_from_slice(&0x8664u16.to_le_bytes());
        b[coff + 2..coff + 4].copy_from_slice(&2u16.to_le_bytes()); // .data, .reloc
        b[coff + 16..coff + 18].copy_from_slice(&240u16.to_le_bytes());
        let opt = coff + 20;
        b[opt..opt + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
        b[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes()); // 진입점
        b[opt + 24..opt + 32].copy_from_slice(&0x1_4000_0000u64.to_le_bytes());
        b[opt + 56..opt + 60].copy_from_slice(&0x3000u32.to_le_bytes());
        b[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes());
        b[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
        // 재배치 표 (디렉터리 5) = 0x2000, 크기 12
        b[opt + 112 + 40..opt + 112 + 44].copy_from_slice(&0x2000u32.to_le_bytes());
        b[opt + 112 + 44..opt + 112 + 48].copy_from_slice(&12u32.to_le_bytes());
        if imports {
            b[opt + 120..opt + 124].copy_from_slice(&0x1100u32.to_le_bytes());
            b[opt + 124..opt + 128].copy_from_slice(&40u32.to_le_bytes());
        }
        let s = opt + 240;
        // .data: va 0x1000 vs 0x1800(뒤는 0), raw 0x200 rs 0x200
        b[s + 8..s + 12].copy_from_slice(&0x1800u32.to_le_bytes());
        b[s + 12..s + 16].copy_from_slice(&0x1000u32.to_le_bytes());
        b[s + 16..s + 20].copy_from_slice(&0x200u32.to_le_bytes());
        b[s + 20..s + 24].copy_from_slice(&0x200u32.to_le_bytes());
        // .reloc: va 0x2000, raw 0x400 rs 0x200
        let s = s + 40;
        b[s + 8..s + 12].copy_from_slice(&12u32.to_le_bytes());
        b[s + 12..s + 16].copy_from_slice(&0x2000u32.to_le_bytes());
        b[s + 16..s + 20].copy_from_slice(&0x200u32.to_le_bytes());
        b[s + 20..s + 24].copy_from_slice(&0x400u32.to_le_bytes());
        // .data 의 0x1008 에 절대 주소(이미지 시작 + 0x1010)
        b[0x208..0x210].copy_from_slice(&(0x1_4000_0000u64 + 0x1010).to_le_bytes());
        // 재배치 덩어리: 쪽 0x1000, 크기 12, DIR64 @ 0x008, 채움 0
        b[0x400..0x404].copy_from_slice(&0x1000u32.to_le_bytes());
        b[0x404..0x408].copy_from_slice(&12u32.to_le_bytes());
        b[0x408..0x40A].copy_from_slice(&((10u16 << 12) | 8).to_le_bytes());
        b
    }

    #[test]
    fn maps_and_relocates() {
        let img = tiny_pe(false);
        let p = parse(&img).unwrap();
        assert_eq!((p.image_size, p.entry), (0x3000, 0x1000));
        let mut dst = std::vec![0xAAu8; 0x3000];
        let n = map(&img, &mut dst, 0x7700_0000).unwrap();
        assert_eq!(n, 1);
        assert_eq!(u64::from_le_bytes(dst[0x1008..0x1010].try_into().unwrap()), 0x7700_0000 + 0x1010);
        assert!(dst[0x1200..0x1800].iter().all(|&b| b == 0), "파일에 없는 뒷부분은 0");
        assert_eq!(map(&img, &mut dst[..0x2000], 0), Err(PeErr::Small));
    }

    #[test]
    fn refuses_imports_and_garbage() {
        assert_eq!(parse(&tiny_pe(true)), Err(PeErr::Imports));
        assert_eq!(parse(b"hello"), Err(PeErr::NotPe));
        let mut bad = tiny_pe(false);
        bad[0x84] = 0x4C; // i386
        bad[0x85] = 0x01;
        assert_eq!(parse(&bad), Err(PeErr::WrongMachine));
        let mut bad = tiny_pe(false);
        let s = 0x84 + 20 + 240;
        bad[s + 12..s + 16].copy_from_slice(&0x2F00u32.to_le_bytes()); // 구역이 이미지 밖
        assert_eq!(parse(&bad), Err(PeErr::Bounds));
        let mut bad = tiny_pe(false);
        bad[0x408..0x40A].copy_from_slice(&((3u16 << 12) | 8).to_le_bytes()); // HIGHLOW
        assert_eq!(map(&bad, &mut std::vec![0u8; 0x3000], 0), Err(PeErr::Reloc(3)));
    }
}
