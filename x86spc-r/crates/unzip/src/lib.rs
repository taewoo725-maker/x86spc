//! zip·7z·lzh 읽기: 테이프·디스크 이미지를 압축 파일째 넣을 때
#![cfg_attr(not(test), no_std)]

#[allow(dead_code)]
mod gunzip;
mod lzh;
mod lzma;
mod sevenz;
#[allow(dead_code)]
mod zipx;

pub use lzma::PROBS;
pub use zipx::{ZipError, extract_nth};

/// 7z 를 풀 때 쓰는 작업 자리
pub struct Work<'a> {
    /// 묶음(솔리드) 하나를 통째로 푸는 곳
    pub buf: &'a mut [u8],
    /// [`PROBS`] 칸
    pub probs: &'a mut [u16],
}

/// 앞머리로 7z·lzh 를 알아보고, 아니면 zip. 돌려주는 값은 [`extract_nth`] 와 같음
pub fn extract_any(data: &[u8], exts: &str, nth: i32, out: &mut [u8], name: &mut [u8], work: &mut Work<'_>) -> Result<(usize, usize, usize), ZipError> {
    if data.starts_with(sevenz::MAGIC) {
        sevenz::extract_nth(data, exts, nth, out, name, work)
    } else if lzh::is_lha(data) {
        lzh::extract_nth(data, exts, nth, out, name)
    } else {
        extract_nth(data, exts, nth, out, name)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    #[test]
    fn picks_files_in_name_order_and_inflates() {
        let zip = include_bytes!("../tests/two.zip");
        let (mut out, mut name) = ([0u8; 4096], [0u8; 64]);
        let (n, l, total) = super::extract_nth(zip, "tap|cas", 0, &mut out, &mut name).unwrap();
        assert_eq!((&name[..l], total), (&b"a.tap"[..], 2));
        assert_eq!(&out[..n], "0101".repeat(100).as_bytes());
        let (n, l, _) = super::extract_nth(zip, "tap|cas", 1, &mut out, &mut name).unwrap();
        assert_eq!((&name[..l], &out[..n]), (&b"b.CAS"[..], &b"stored"[..]));
    }

    fn any(data: &[u8], exts: &str, nth: i32, out: &mut [u8]) -> Result<(usize, std::string::String, usize), super::ZipError> {
        let (mut name, mut buf, mut probs) = ([0u8; 64], std::vec![0u8; 1 << 20], std::vec![0u16; super::PROBS]);
        let (n, l, total) = super::extract_any(data, exts, nth, out, &mut name, &mut super::Work { buf: &mut buf, probs: &mut probs })?;
        Ok((n, std::string::String::from_utf8_lossy(&name[..l]).into_owned(), total))
    }

    #[test]
    fn seven_zip_copy_lzma_lzma2() {
        let mut out = std::vec![0u8; 1 << 17];
        for z in [&include_bytes!("../tests/copy.7z")[..], include_bytes!("../tests/lzma1.7z"), include_bytes!("../tests/lzma2.7z")] {
            // 내용은 묶음 안의 CRC 로 확인됨
            let (n, name, total) = any(z, "tap|cas", 0, &mut out).unwrap();
            assert!(n > 10_000 && out[..n].windows(4).any(|w| w == b"tape"));
            assert_eq!((name.as_str(), total), ("a.tap", 2));
            let (n, name, _) = any(z, "tap|cas", 1, &mut out).unwrap();
            assert_eq!((name.as_str(), &out[..n]), ("b.CAS", "stored".repeat(50).as_bytes()));
            // 망가진 것은 죽지 않고 오류
            for cut in [0, 6, 33, 100, z.len() - 1] {
                assert!(any(&z[..cut], "tap", 0, &mut out).is_err());
            }
            let mut bad = z.to_vec();
            for i in (32..bad.len()).step_by(97) {
                bad[i] ^= 0x5A;
                let _ = any(&bad, "tap", 0, &mut out);
                bad[i] ^= 0x5A;
            }
        }
    }

    #[test]
    fn lha_methods() {
        let mut out = std::vec![0u8; 1 << 20];
        for z in [&include_bytes!("../tests/lh1.lzh")[..], include_bytes!("../tests/lh5.lzh"), include_bytes!("../tests/l1_lh6.lzh"), include_bytes!("../tests/l2_lh7.lzh"), include_bytes!("../tests/l2_subdir.lzh")] {
            // 내용은 머리글의 CRC16 으로 확인됨
            let r = any(z, "", 0, &mut out);
            assert!(r.is_ok(), "{:?}", r.map_err(|e| e.code()));
            for i in (0..z.len()).step_by(89) {
                let mut bad = z.to_vec();
                bad[i] ^= 0x5A;
                let _ = any(&bad, "", 0, &mut out);
                let _ = any(&z[..i], "", 0, &mut out);
            }
        }
    }
}
