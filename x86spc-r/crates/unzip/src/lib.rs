//! zip 읽기: 테이프·디스크 이미지를 zip 째로 넣을 때
#![cfg_attr(not(test), no_std)]

#[allow(dead_code)]
mod gunzip;
#[allow(dead_code)]
mod zipx;

pub use zipx::{ZipError, extract_nth};

#[cfg(test)]
mod tests {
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
}
