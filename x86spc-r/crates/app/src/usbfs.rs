//! 실행 중 USB 파일 읽기·쓰기. 넘겨받은 USB 는 IO 코어 파일 서비스, 아니면 펌웨어(SimpleFS).
//! 끝날 때까지 기다린다 (파일을 고르거나 디스크를 저장할 때만 부름).

use hal::BspToken;
use io_svc::{dirent, status};

const CH: usize = io_boot::CH;
const WAIT_US: u64 = 5_000_000;
/// 목록·읽기 요청의 꼬리표 (드라이버 관리자의 PCMEM 쓰기 꼬리표와 겹치지 않게)
const TAG: u32 = 0x5FC0_0000;

pub struct Fs {
    scratch: &'static mut [u8],
    seq: u32,
    tsc_hz: u64,
}

/// `\a\b` → `a/b`
fn svc_path<'a>(path: &str, b: &'a mut [u8; io_svc::PATH_MAX]) -> Option<&'a str> {
    let mut n = 0;
    for &c in path.trim_matches(['\\', '/']).as_bytes() {
        *b.get_mut(n)? = if c == b'\\' { b'/' } else { c };
        n += 1;
    }
    core::str::from_utf8(&b[..n]).ok()
}

impl Fs {
    pub fn new(t: &BspToken, tsc_hz: u64) -> Option<Self> {
        Some(Self { scratch: hal::uefi::alloc_pages(t, CH, false)?, seq: 0, tsc_hz })
    }

    fn tag(&mut self) -> u32 {
        self.seq = (self.seq + 1) & 0xFFFF;
        TAG | self.seq
    }

    /// 요청을 걸고(바쁘면 다시) 그 꼬리표의 완료를 기다림
    fn call(&mut self, st: &mut io_boot::Storage, mut post: impl FnMut(&mut io_boot::Svc, u32) -> bool) -> Option<io_svc::Done> {
        let tag = self.tag();
        let start = hal::time::tsc();
        let limit = self.tsc_hz / 1_000_000 * WAIT_US;
        while !post(st.client(), tag) {
            let _ = st.client().poll(self.scratch);
            if hal::time::tsc() - start > limit {
                return None;
            }
        }
        loop {
            if let Some(d) = st.client().poll(self.scratch)
                && d.tag == tag
            {
                return Some(d);
            }
            if hal::time::tsc() - start > limit {
                return None;
            }
            core::hint::spin_loop();
        }
    }

    /// 폴더의 항목을 `f(이름, 폴더인가, 크기)` 로. 읽지 못하면 거짓
    pub fn list(&mut self, t: &BspToken, st: Option<&mut io_boot::Storage>, dir: &str, f: &mut dyn FnMut(&str, bool, u64)) -> bool {
        let Some(st) = st else {
            let Some(v) = hal::uefi::file::boot_device_handle(t).and_then(|h| hal::uefi::sfs::Vol::open(t, h)) else { return false };
            return v.list(dir, |n, d, size, _| {
                f(n, d, size);
                true
            });
        };
        let mut pb = [0u8; io_svc::PATH_MAX];
        let Some(p) = svc_path(dir, &mut pb) else { return false };
        let mut skip = 0;
        loop {
            let Some(d) = self.call(st, |c, tag| c.list(tag, p, skip).is_ok()) else { return false };
            if d.status == status::BUSY {
                continue;
            }
            if d.status != status::OK {
                return false;
            }
            let (count, more, bytes) = d.list_info();
            for e in dirent::entries(&self.scratch[..bytes.min(CH)]) {
                f(e.name, e.kind == dirent::Kind::Dir, e.size);
            }
            if !more || count == 0 {
                return true;
            }
            skip += count;
        }
    }

    /// 새 이름을 고를 때의 목록: 못 읽으면 폴더를 만들고 다시. 그래도 못 읽으면 거짓 (있는 파일을 덮지 않게)
    pub fn list_or_make(&mut self, t: &BspToken, mut st: Option<&mut io_boot::Storage>, dir: &str, f: &mut dyn FnMut(&str, bool, u64)) -> bool {
        if self.list(t, st.as_deref_mut(), dir, f) {
            return true;
        }
        for (i, _) in dir.match_indices('\\') {
            self.mkdir(t, st.as_deref_mut(), &dir[..i]);
        }
        self.mkdir(t, st.as_deref_mut(), dir);
        self.list(t, st, dir, f)
    }

    /// 파일 전체를 `out` 에. 읽은 바이트 수 (`out` 보다 크면 `None`)
    pub fn read(&mut self, t: &BspToken, st: Option<&mut io_boot::Storage>, path: &str, out: &mut [u8]) -> Option<usize> {
        let Some(st) = st else {
            let v = hal::uefi::file::BootVolume::open(t).ok()?;
            let size = usize::try_from(v.size(t, path)?).ok()?;
            if size == 0 || size > out.len() {
                return None;
            }
            return v.read(t, path, out).ok();
        };
        let mut pb = [0u8; io_svc::PATH_MAX];
        let p = svc_path(path, &mut pb)?;
        let d = self.call(st, |c, tag| c.ask_size(tag, p).is_ok())?;
        let size = usize::try_from(d.value).ok()?;
        if d.status != status::OK || size == 0 || size > out.len() {
            return None;
        }
        let mut at = 0;
        while at < size {
            let n = (size - at).min(CH);
            let d = self.call(st, |c, tag| c.read(tag, p, at as u64, n).is_ok())?;
            if d.status == status::BUSY {
                continue;
            }
            let got = d.data_len().min(n);
            if d.status != status::OK || got == 0 {
                return None;
            }
            out[at..at + got].copy_from_slice(&self.scratch[..got]);
            at += got;
        }
        Some(size)
    }

    /// 같은 크기의 있는 파일을 덮어씀 (디스크 이미지 저장)
    pub fn overwrite(&mut self, t: &BspToken, st: Option<&mut io_boot::Storage>, path: &str, data: &[u8]) -> bool {
        self.overwrite_at(t, st, path, 0, data)
    }

    /// 있는 파일의 `from` 바이트부터 덮어씀
    pub fn overwrite_at(&mut self, t: &BspToken, st: Option<&mut io_boot::Storage>, path: &str, from: usize, data: &[u8]) -> bool {
        io_boot::allow_writes();
        let Some(st) = st else {
            let Some(v) = hal::uefi::file::boot_device_handle(t).and_then(|h| hal::uefi::sfs::Vol::open(t, h)) else { return false };
            return v.write_at(path, from as u64, data).is_ok();
        };
        let mut pb = [0u8; io_svc::PATH_MAX];
        let Some(p) = svc_path(path, &mut pb) else { return false };
        let mut at = 0;
        while at < data.len() {
            let n = (data.len() - at).min(CH);
            let Some(d) = self.call(st, |c, tag| c.write_at(tag, p, (from + at) as u64, &data[at..at + n]).is_ok()) else { return false };
            if d.status == status::BUSY {
                continue;
            }
            if d.status != status::OK {
                return false;
            }
            at += n;
        }
        true
    }

    /// 폴더 하나를 만듦 (부모는 있어야 함, 이미 있으면 그대로)
    pub fn mkdir(&mut self, t: &BspToken, st: Option<&mut io_boot::Storage>, dir: &str) {
        io_boot::allow_writes();
        match st {
            Some(st) => {
                let mut pb = [0u8; io_svc::PATH_MAX];
                if let Some(p) = svc_path(dir, &mut pb) {
                    let _ = self.call(st, |c, tag| c.mkdir(tag, p).is_ok());
                }
            }
            None => {
                if let Some(v) = hal::uefi::file::boot_device_handle(t).and_then(|h| hal::uefi::sfs::Vol::open(t, h)) {
                    let _ = v.mkdir(dir, true);
                }
            }
        }
    }

    /// 새 파일(또는 덮어쓰기)을 통째로. 64 KiB 를 넘으면 모음 버퍼에 나눠 담고 한 번에 저장 (끊겨도 옛것 또는 새것)
    pub fn save(&mut self, t: &BspToken, st: Option<&mut io_boot::Storage>, path: &str, data: &[u8]) -> bool {
        io_boot::allow_writes();
        let Some(st) = st else {
            let Some(v) = hal::uefi::file::boot_device_handle(t).and_then(|h| hal::uefi::sfs::Vol::open(t, h)) else { return false };
            return v.write_file(path, data, true).is_ok();
        };
        let mut pb = [0u8; io_svc::PATH_MAX];
        let Some(p) = svc_path(path, &mut pb) else { return false };
        if let Some((dir, _)) = p.rsplit_once('/') {
            let _ = self.call(st, |c, tag| c.mkdir(tag, dir).is_ok());
        }
        if data.len() <= CH {
            return self.call(st, |c, tag| c.save(tag, p, data).is_ok()).is_some_and(|d| d.status == status::OK);
        }
        let mut at = 0;
        while at < data.len() {
            let n = (data.len() - at).min(CH);
            let Some(d) = self.call(st, |c, tag| c.append(tag, at as u64, &data[at..at + n]).is_ok()) else { return false };
            if d.status == status::BUSY {
                continue;
            }
            if d.status != status::OK {
                return false;
            }
            at += n;
        }
        self.call(st, |c, tag| c.commit(tag, p, data.len() as u64).is_ok()).is_some_and(|d| d.status == status::OK)
    }
}
