// made in Kim.T.W. 수정일 : 2026-12-07
//! 저장장치 개편 R4b: 열린 이미지 **파일 하나**를 [`BlockDev`](crate::blockio::BlockDev) 로 보이게 하는 어댑터.
//!
//! 예약 코어는 같은 볼륨을 파일 서비스([`crate::Server`])와 블록 서버([`crate::blockio::BlockServer`])가 번갈아 쓴다. 블록 서버의 장치가
//! 볼륨을 **소유**할 수 없으므로 [`Lend`] 로 "그때그때 빌려 쓴다": 빌려 주는 쪽(io-boot)이 서버 `step` 직전에 볼륨을 빌려 주고 직후에 거둔다.
//! 이 크레이트는 `unsafe` 가 없다 — 빌려 주는 구현의 안전은 그쪽이 책임진다.
//!
//! 안전 규칙(HdCache 의 쓰기 통과와 같다 — 같은 [`Store::write_at`] 를 쓴다):
//! - 위치·길이는 **열 때 알려 준 크기** 안만(`code::RANGE`). 파일은 **절대 늘지 않는다**([`Store::write_at`] 도 실제 크기를 다시 확인한다).
//! - 쓰기는 `write_ok` 가 켜진 이미지만. 아니면 디스크에 닿기 전에 `code::WRITE_DENIED`.
//! - 첫 접근에서 실제 파일 크기가 알려 준 크기 이상인지 한 번 확인한다(`code::BAD_SIZE`).
//! - `flush` 는 할 일이 없다: `Volume::write_at`(`write_in_place`)이 끝에서 이미 장치 flush 까지 한다.

use crate::blockio::{BlockDev, code};
use crate::{PATH_MAX, Store};
use fs::Error;

/// 볼륨을 빌려 주는 쪽. 빌릴 수 없으면 `None`(→ `code::NO_VOLUME`).
pub trait Lend {
    type S: Store;
    fn lend<R>(&mut self, f: impl FnOnce(&mut Self::S) -> R) -> Option<R>;
}

fn code_of(e: &Error) -> u8 {
    match e {
        Error::NotFound | Error::WrongKind => code::NOT_FOUND,
        Error::OutOfRange => code::RANGE,
        _ => code::IO,
    }
}

/// 이미지 파일 하나를 바이트 위치로 읽고 쓰는 장치.
pub struct FileDev<L: Lend> {
    lend: L,
    path: [u8; PATH_MAX],
    plen: usize,
    size: u64,
    write_ok: bool,
    checked: bool,
}

impl<L: Lend> FileDev<L> {
    /// `path` 는 비어 있지 않고 [`PATH_MAX`] 이하, `size` 는 512 이상이어야 한다(아니면 `None`).
    pub fn new(lend: L, path: &str, size: u64, write_ok: bool) -> Option<Self> {
        if path.is_empty() || path.len() > PATH_MAX || size < 512 {
            return None;
        }
        let mut p = [0u8; PATH_MAX];
        p[..path.len()].copy_from_slice(path.as_bytes());
        Some(Self { lend, path: p, plen: path.len(), size, write_ok, checked: false })
    }

    /// 빌려 주는 쪽 손잡이(io-boot 가 `step` 앞뒤로 볼륨을 걸고 뗀다).
    pub fn lender_mut(&mut self) -> &mut L {
        &mut self.lend
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    fn in_range(&self, off: u64, len: usize) -> bool {
        off.checked_add(len as u64).is_some_and(|e| e <= self.size)
    }

    /// 첫 접근: 실제 크기가 알려 준 크기 이상인가.
    fn verify(&mut self) -> Result<(), u8> {
        if self.checked {
            return Ok(());
        }
        let Self { lend, path, plen, size, .. } = self;
        let p = core::str::from_utf8(&path[..*plen]).map_err(|_| code::NOT_FOUND)?;
        match lend.lend(|s| s.size(p)) {
            None => Err(code::NO_VOLUME),
            Some(Err(e)) => Err(code_of(&e)),
            Some(Ok(real)) if real >= *size => {
                self.checked = true;
                Ok(())
            }
            Some(Ok(_)) => Err(code::BAD_SIZE),
        }
    }
}

impl<L: Lend> BlockDev for FileDev<L> {
    fn read(&mut self, off: u64, out: &mut [u8]) -> Result<(), u8> {
        if !self.in_range(off, out.len()) {
            return Err(code::RANGE);
        }
        if out.is_empty() {
            return Ok(());
        }
        self.verify()?;
        let Self { lend, path, plen, .. } = self;
        let p = core::str::from_utf8(&path[..*plen]).map_err(|_| code::NOT_FOUND)?;
        let want = out.len();
        match lend.lend(|s| s.read(p, off, out)) {
            None => Err(code::NO_VOLUME),
            Some(Ok(n)) if n == want => Ok(()),
            Some(Ok(_)) => Err(code::IO), // 파일이 알려 준 것보다 짧다
            Some(Err(e)) => Err(code_of(&e)),
        }
    }

    fn write(&mut self, off: u64, data: &[u8]) -> Result<(), u8> {
        if !self.write_ok {
            return Err(code::WRITE_DENIED);
        }
        if !self.in_range(off, data.len()) {
            return Err(code::RANGE);
        }
        if data.is_empty() {
            return Ok(());
        }
        self.verify()?;
        let Self { lend, path, plen, .. } = self;
        let p = core::str::from_utf8(&path[..*plen]).map_err(|_| code::NOT_FOUND)?;
        match lend.lend(|s| s.write_at(p, off, data)) {
            None => Err(code::NO_VOLUME),
            Some(Ok(())) => Ok(()),
            Some(Err(e)) => Err(code_of(&e)),
        }
    }

    fn flush(&mut self) -> Result<(), u8> {
        Ok(()) // write_at 이 끝에서 이미 flush 한다(모듈 설명)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blockio::{BlockShared, FlushState, ReadResult, WriteResult};
    use crate::mirror::SECTOR;

    struct Mem {
        data: Vec<u8>,
        writes: u32,
    }

    impl Store for Mem {
        fn size(&mut self, path: &str) -> Result<u64, Error> {
            if path == "hd.img" { Ok(self.data.len() as u64) } else { Err(Error::NotFound) }
        }
        fn read(&mut self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
            if path != "hd.img" {
                return Err(Error::NotFound);
            }
            let o = (offset as usize).min(self.data.len());
            let n = out.len().min(self.data.len() - o);
            out[..n].copy_from_slice(&self.data[o..o + n]);
            Ok(n)
        }
        fn save(&mut self, _: &str, _: &[u8]) -> Result<(), Error> {
            panic!("save must never be called by FileDev")
        }
        fn write_at(&mut self, path: &str, offset: u64, data: &[u8]) -> Result<(), Error> {
            if path != "hd.img" {
                return Err(Error::NotFound);
            }
            let o = offset as usize;
            if o + data.len() > self.data.len() {
                return Err(Error::OutOfRange);
            }
            self.data[o..o + data.len()].copy_from_slice(data);
            self.writes += 1;
            Ok(())
        }
        fn list(&mut self, _: &str, _: u32, _: &mut [u8]) -> Result<(u32, usize, bool), Error> {
            Ok((0, 0, false))
        }
    }

    struct Own(Option<Mem>);
    impl Lend for Own {
        type S = Mem;
        fn lend<R>(&mut self, f: impl FnOnce(&mut Mem) -> R) -> Option<R> {
            self.0.as_mut().map(f)
        }
    }

    fn mem(sectors: usize) -> Mem {
        Mem { data: (0..sectors * SECTOR).map(|i| (i as u32).wrapping_mul(2654435761) as u8).collect(), writes: 0 }
    }

    #[test]
    fn bounds_and_write_gate() {
        let m = mem(8);
        let before = m.data.clone();
        let mut d = FileDev::new(Own(Some(m)), "hd.img", 8 * SECTOR as u64, false).unwrap();
        let mut buf = [0u8; 1024];
        assert_eq!(d.read(0, &mut buf), Ok(()));
        assert_eq!(&buf[..], &before[..1024]);
        assert_eq!(d.read(7 * SECTOR as u64, &mut buf), Err(code::RANGE));
        assert_eq!(d.read(u64::MAX - 10, &mut buf), Err(code::RANGE));
        // 쓰기 금지: 디스크에 닿지 않는다
        assert_eq!(d.write(0, &buf), Err(code::WRITE_DENIED));
        assert_eq!(d.lender_mut().0.as_ref().unwrap().writes, 0);
        assert_eq!(d.lender_mut().0.as_ref().unwrap().data, before);

        let mut d = FileDev::new(Own(Some(mem(8))), "hd.img", 8 * SECTOR as u64, true).unwrap();
        assert_eq!(d.write(7 * SECTOR as u64, &buf), Err(code::RANGE), "never extends");
        assert_eq!(d.write(7 * SECTOR as u64, &buf[..SECTOR]), Ok(()));
        assert_eq!(d.write(8 * SECTOR as u64, &buf[..1]), Err(code::RANGE));
        assert_eq!(d.lender_mut().0.as_ref().unwrap().data.len(), 8 * SECTOR);
        assert_eq!(d.flush(), Ok(()));
    }

    #[test]
    fn declared_size_checked_and_errors_mapped() {
        // 파일이 알려 준 것보다 작다
        let mut d = FileDev::new(Own(Some(mem(4))), "hd.img", 8 * SECTOR as u64, true).unwrap();
        let mut b = [0u8; SECTOR];
        assert_eq!(d.read(0, &mut b), Err(code::BAD_SIZE));
        assert_eq!(d.write(0, &b), Err(code::BAD_SIZE));
        // 없는 파일 / 볼륨 없음
        let mut d = FileDev::new(Own(Some(mem(8))), "nope.img", 8 * SECTOR as u64, true).unwrap();
        assert_eq!(d.read(0, &mut b), Err(code::NOT_FOUND));
        let mut d = FileDev::new(Own(None), "hd.img", 8 * SECTOR as u64, true).unwrap();
        assert_eq!(d.read(0, &mut b), Err(code::NO_VOLUME));
        assert_eq!(d.write(0, &b), Err(code::NO_VOLUME));
        // 잘못된 인자
        assert!(FileDev::new(Own(None), "", 4096, true).is_none());
        assert!(FileDev::new(Own(None), "hd.img", 100, true).is_none());
        assert!(FileDev::new(Own(None), &"x".repeat(PATH_MAX + 1), 4096, true).is_none());
    }

    type Sh = BlockShared<4, 256, 32, 8, 128>; // 블록 2048 B

    #[test]
    fn through_block_server_read_only_and_writable() {
        for write_ok in [false, true] {
            let sectors = 32usize;
            let sh = Sh::new();
            let m = mem(sectors);
            let orig = m.data.clone();
            let dev = FileDev::new(Own(Some(m)), "hd.img", (sectors * SECTOR) as u64, write_ok).unwrap();
            let (mut c, mut s) = sh.open::<_, 8, 32>(dev, sectors as u64).unwrap();
            let pump = |c: &mut crate::blockio::BlockClient<'_, 8, 4, 256, 32, 8, 128>, s: &mut crate::blockio::BlockServer<'_, FileDev<Own>, 4, 256, 32, 8, 128, 32>| {
                c.service();
                for _ in 0..4 {
                    s.step();
                }
                c.service();
            };
            // 읽기
            let mut out = [0u8; SECTOR];
            for _ in 0..1000 {
                match c.read_sector(9, &mut out) {
                    ReadResult::Ready => break,
                    ReadResult::Pending => pump(&mut c, &mut s),
                    r => panic!("{r:?}"),
                }
            }
            assert_eq!(&out[..], &orig[9 * SECTOR..10 * SECTOR]);
            // 범위 밖은 클라이언트가 먼저 거른다
            assert_eq!(c.read_sector(sectors as u64, &mut out), ReadResult::Range);
            assert_eq!(c.write_sector(sectors as u64, &out), WriteResult::Range);
            // 쓰기
            let d = [0xA5u8; SECTOR];
            assert_eq!(c.write_sector(10, &d), WriteResult::Ok);
            for _ in 0..200 {
                pump(&mut c, &mut s);
            }
            let img = &s.dev_mut().lender_mut().0.as_ref().unwrap().data;
            if write_ok {
                assert_eq!(c.flush_state(), FlushState::Clean);
                assert_eq!(&img[10 * SECTOR..11 * SECTOR], &d[..]);
                assert_eq!(img.len(), orig.len());
            } else {
                // 거절된 쓰기: 이미지 그대로, 오류가 걸림, 데이터는 덮개에 남음
                assert_eq!(c.sticky_error(), Some(code::WRITE_DENIED));
                assert_eq!(c.flush_state(), FlushState::Failed(code::WRITE_DENIED));
                assert_eq!(c.pending_writes(), 1);
                assert_eq!(img, &orig);
            }
        }
    }
}
