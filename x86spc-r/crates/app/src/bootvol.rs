//! 켤 때 파일(드라이버 블록)을 읽는 길 — 1단계는 펌웨어의 부팅 볼륨만 (USB 를 넘겨받기 전에만 읽는다).

use hal::BspToken;
use hal::uefi::file::{BootVolume, Error};

pub struct BootVol(pub BootVolume);

impl BootVol {
    pub fn size(&self, t: &BspToken, path: &str) -> Option<u64> {
        self.0.size(t, path)
    }
    pub fn read(&self, t: &BspToken, path: &str, out: &mut [u8]) -> Result<usize, Error> {
        self.0.read(t, path, out)
    }
    /// 폴더 목록은 SimpleFS 길(`drvboot::list`)이 맡는다
    pub fn list(&self, _dir: &str, _f: &mut dyn FnMut(&str, bool) -> bool) -> bool {
        false
    }
}
