// made in Kim.T.W. 수정일 : 2026-12-23
//! 볼륨: 디스크 하나를 열어 FAT/exFAT 를 알아서 고르고, 에뮬 본체가 `EFI_FILE` 로 하던 일(파일 열기·읽기·쓰기·저장)을 같은 모양으로 해 준다.
//!
//! 9.0.23 본체의 쓰임과 맞춘 것 (`ref\v9.0.23\msxemu\uefi\main.c`·`hdcache.inc`):
//! - 하드 이미지: `SetPosition + Read/Write`(64 KiB 칸) → [`Volume::read_at`] / [`Volume::write_at`] (제자리, 크기 고정)
//! - ini·ROM·로그: 통째로 읽기 → [`Volume::load`]
//! - 상태 저장·SRAM: **끊겨도 옛것 또는 새것** → [`Volume::save_atomic`]
//!
//! 아래 계층(BOT/xHCI 또는 펌웨어 블록)은 `BlockWrite` 하나로 가려져 있다.

use crate::fat_write::SaveJob;
use crate::exfat::ExFat;
use crate::fat::Fat;
use crate::fat_create::FatTime;
use crate::part::{Partition, scan};
use crate::{BlockWrite, Error, Node};

/// 열린 볼륨. FAT12/16/32 또는 exFAT.
pub enum Volume<D: BlockWrite> {
    Fat(Fat<D>),
    ExFat(ExFat<D>),
}

/// 부트 섹터가 FAT/exFAT 처럼 보이는가. (`true` = exFAT, `false` = FAT)
fn classify(b: &[u8; 512]) -> Option<bool> {
    if b[510] != 0x55 || b[511] != 0xAA {
        return None;
    }
    if &b[3..11] == b"EXFAT   " {
        return Some(true);
    }
    // FAT 부트 섹터: 섹터당 바이트 수와 클러스터당 섹터 수가 있어야 함(MBR 은 여기가 코드라 보통 걸러짐)
    let bps = u16::from_le_bytes([b[11], b[12]]);
    (bps == 512 && b[13] != 0 && (b[0] == 0xEB || b[0] == 0xE9)).then_some(false)
}

impl<D: BlockWrite> Volume<D> {
    /// 디스크의 파티션을 훑어 **처음 마운트되는 FAT/exFAT 파티션**을 연다(파티션 표가 없으면 디스크 전체).
    pub fn mount(mut d: D) -> Result<Self, Error> {
        let mut parts = [Partition::default(); 8];
        let n = scan(&mut d, &mut parts)?;
        let mut sec = [0u8; 512];
        for p in &parts[..n] {
            d.read(p.start, &mut sec)?;
            match classify(&sec) {
                Some(true) => return Ok(Volume::ExFat(ExFat::mount(d, p.start)?)),
                Some(false) => return Ok(Volume::Fat(Fat::mount(d, p.start)?)),
                None => {}
            }
        }
        Err(Error::Corrupt("no FAT/exFAT volume"))
    }

    /// 이 볼륨의 표식: 부트 섹터의 크기·배치 값과 볼륨 일련번호를 섞은 값. USB 메모리를 다시 꽂았을 때 **같은 볼륨인지** 가리는 데 쓴다.
    /// (쓰는 중 표시처럼 바뀔 수 있는 칸은 넣지 않는다.)
    pub fn ident(&mut self) -> Result<u64, Error> {
        let (lba, exfat) = match self {
            Volume::Fat(v) => (v.part_lba, false),
            Volume::ExFat(v) => (v.part_lba, true),
        };
        let mut b = [0u8; 512];
        self.disk_mut().read(lba, &mut b)?;
        // FAT: BPB(11..36) + FAT32 쪽 크기(36..52)와 일련번호(67..71), FAT16 일련번호(39..43)는 36..52 안. exFAT: 배치·일련번호(64..104)
        let parts: &[core::ops::Range<usize>] = if exfat { &[3..11, 64..104] } else { &[11..32, 32..52, 67..71] };
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for r in parts {
            for &x in &b[r.clone()] {
                h = (h ^ u64::from(x)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        Ok(h)
    }

    /// 읽어 둔 것(FAT 섹터·클러스터 위치·비트맵 자리)을 버린다 — 빠져 있던 동안 다른 곳에서 고쳤을 수 있으므로 다시 꽂은 뒤 부른다.
    pub fn forget_cache(&mut self) {
        match self {
            Volume::Fat(v) => v.forget_cache(),
            Volume::ExFat(v) => v.forget_cache(),
        }
    }

    pub fn is_exfat(&self) -> bool {
        matches!(self, Volume::ExFat(_))
    }

    /// 아래 디스크를 빌려 쓴다(IO 코어가 같은 컨트롤러의 키보드를 같이 살필 때처럼, 디스크 쪽 자원이 더 필요할 때).
    pub fn disk_mut(&mut self) -> &mut D {
        match self {
            Volume::Fat(v) => &mut v.r,
            Volume::ExFat(v) => &mut v.r,
        }
    }

    pub fn into_inner(self) -> D {
        match self {
            Volume::Fat(v) => v.into_inner(),
            Volume::ExFat(v) => v.into_inner(),
        }
    }

    /// 새로 만드는 파일에 찍을 시각(시계가 없으므로 본체가 넣는다).
    pub fn set_time(&mut self, t: FatTime) {
        match self {
            Volume::Fat(v) => v.set_time(t),
            Volume::ExFat(v) => v.set_time(t),
        }
    }

    /// 파일·폴더 찾기(= `EFI_FILE.Open`). 돌려준 [`Node`]를 `read_at`/`write_at` 에 계속 쓴다.
    pub fn lookup(&mut self, path: &str) -> Result<Node, Error> {
        match self {
            Volume::Fat(v) => v.lookup(path),
            Volume::ExFat(v) => v.lookup(path),
        }
    }

    /// 폴더 `dir` 의 항목을 차례로 `f` 에 준다(= `EFI_FILE.Read` 로 폴더 읽기). `f` 가 `Stop` 을 돌려주면 멈춘다.
    pub fn walk(&mut self, dir: Node, f: &mut dyn FnMut(&crate::DirEntry) -> crate::fat::Flow) -> Result<(), Error> {
        match self {
            Volume::Fat(v) => v.walk(dir, f),
            Volume::ExFat(v) => v.walk(dir, f),
        }
    }

    /// 조각 목록을 이어 갈 자리: `dir` 에서 `skip` 개를 이미 주었을 때 그 마지막 항목 (FAT 만, 없거나 바뀌었으면 `None`)
    pub fn list_mark(&mut self, dir: &Node, skip: u32) -> Option<(u64, u16)> {
        match self {
            Volume::Fat(v) => v.list_mark(dir, skip),
            Volume::ExFat(_) => None,
        }
    }

    /// 조각 목록이 어디까지 갔는지 적어 둔다
    pub fn set_list_mark(&mut self, dir: &Node, skip: u32, entry: Option<(u64, u16)>) {
        if let Volume::Fat(v) = self {
            v.set_list_mark(dir, skip, entry);
        }
    }

    /// [`Volume::walk`] 인데 `after`([`Volume::list_mark`])가 있으면 그 항목 다음부터
    pub fn walk_after(&mut self, dir: Node, after: Option<(u64, u16)>, f: &mut dyn FnMut(&crate::DirEntry) -> crate::fat::Flow) -> Result<(), Error> {
        match self {
            Volume::Fat(v) => v.walk_after(dir, after, f),
            Volume::ExFat(v) => v.walk(dir, f),
        }
    }

    /// `offset` 부터 읽는다(= `SetPosition + Read`). 파일 끝에서 잘려 읽은 바이트 수를 돌려준다.
    pub fn read_at(&mut self, node: &Node, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        match self {
            Volume::Fat(v) => v.read(node, offset, out),
            Volume::ExFat(v) => v.read(node, offset, out),
        }
    }

    /// `offset` 부터 **크기를 안 바꾸고** 덮어쓴다(= 하드 이미지 쓰기). 끝에서 flush.
    pub fn write_at(&mut self, node: &Node, offset: u64, data: &[u8]) -> Result<(), Error> {
        match self {
            Volume::Fat(v) => v.write_in_place(node, offset, data),
            Volume::ExFat(v) => v.write_in_place(node, offset, data),
        }
    }

    /// 새 파일 만들기. 같은 이름이 있으면 [`Error::Exists`].
    pub fn create_file(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.guarded(|s| match s {
            Volume::Fat(v) => v.create_file(path, data),
            Volume::ExFat(v) => v.create_file(path, data),
        })
    }

    pub fn create_dir(&mut self, path: &str) -> Result<(), Error> {
        self.guarded(|s| match s {
            Volume::Fat(v) => v.create_dir(path),
            Volume::ExFat(v) => v.create_dir(path),
        })
    }

    pub fn remove_file(&mut self, path: &str) -> Result<(), Error> {
        self.guarded(|s| match s {
            Volume::Fat(v) => v.remove_file(path),
            Volume::ExFat(v) => v.remove_file(path),
        })
    }

    /// **빈** 폴더 지우기. 든 것이 있으면 [`Error::NotEmpty`].
    pub fn remove_dir(&mut self, path: &str) -> Result<(), Error> {
        self.guarded(|s| match s {
            Volume::Fat(v) => v.remove_dir(path),
            Volume::ExFat(v) => v.remove_dir(path),
        })
    }

    /// 볼륨 더티 표시(FAT16/32 `FAT[1]` ClnShutBitMask, exFAT `VolumeFlags` VolumeDirty)를 **메타데이터를 고치기 전에** 세우고
    /// 정상으로 끝나면(또는 아무것도 안 바꾼 오류면) 내린다. 장치 오류(`Io`)로 중간에 끝나면 구조가 어떤지 모르므로 더티로 **남긴다**.
    /// 원래 더티였던 볼륨은 그대로 둔다(우리가 깨끗이 만들면 안 됨). 표시 쓰기 자체가 실패하면 표시 없이 진행한다(어차피 같은 장치).
    /// 제자리 덮어쓰기(`write_at`: 가상 하드·SRAM 고정 크기)는 FAT·폴더를 안 건드리므로 표시하지 않는다.
    fn guarded<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, Error>) -> Result<T, Error> {
        let armed = match self {
            Volume::Fat(v) => v.mark_dirty_bit(true),
            Volume::ExFat(v) => v.mark_dirty_bit(true),
        }
        .unwrap_or(false);
        let r = f(self);
        if armed && !matches!(r, Err(Error::Io)) {
            let _ = match self {
                Volume::Fat(v) => v.mark_dirty_bit(false),
                Volume::ExFat(v) => v.mark_dirty_bit(false),
            };
        }
        r
    }

    /// 파일 전체를 `out` 에 읽는다(ini·ROM·로그). 읽은 바이트 수를 돌려준다. `out` 이 모자라면 [`Error::OutOfRange`].
    /// `path` 가 없고 `path.tmp`(저장 도중 끊긴 흔적)가 있으면 그것을 읽는다.
    pub fn load(&mut self, path: &str, out: &mut [u8]) -> Result<usize, Error> {
        let mut tmp = [0u8; TMP_MAX];
        let node = match self.lookup(path) {
            Ok(n) => n,
            Err(Error::NotFound) => {
                let t = tmp_name(path, &mut tmp)?;
                self.lookup(t)?
            }
            Err(e) => return Err(e),
        };
        if node.is_dir {
            return Err(Error::WrongKind);
        }
        if node.size > out.len() as u64 {
            return Err(Error::OutOfRange);
        }
        self.read_at(&node, 0, &mut out[..node.size as usize])
    }

    /// **끊겨도 옛것 또는 새것**이 남게 파일을 통째로 저장한다(상태 저장·SRAM). 없으면 새로 만들고, 있으면 바꾼다.
    /// - FAT: 새 사슬을 쓰고 폴더 항목 섹터 하나로 바꿔치기(`replace_file`).
    /// - exFAT: `path.tmp` 에 새것을 다 쓴 뒤 옛것을 지우고 새 이름으로 다시 만들고 tmp 를 지운다(어느 순간에 끊겨도 `path` 나 `path.tmp` 중 하나는 온전 — `load` 가 알아서 찾는다).
    pub fn save_atomic(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.guarded(|s| s.save_atomic_raw(path, data))
    }

    /// [`Volume::save_atomic`] 을 **걸음으로**: 한 번 부를 때 한 걸음(FAT 는 검사 → 새 사슬 `step` 바이트씩 → 전환), 다 끝나면 `Ok(true)`.
    /// 걸음 사이에 이 볼륨을 읽는 것은 되고(바꾸기 전에는 옛 내용), FAT·폴더를 바꾸는 다른 쓰기는 끼면 안 된다.
    /// exFAT·FAT12 는 첫 걸음에 통째로 한다(그 길은 tmp 파일을 거쳐 걸음으로 못 나눔).
    pub fn save_step(&mut self, path: &str, data: &[u8], j: &mut SaveJob, step: usize) -> Result<bool, Error> {
        let fat = match self {
            Volume::Fat(v) if v.kind != crate::fat::Kind::Fat12 => v,
            _ => return self.save_atomic(path, data).map(|()| true),
        };
        if j.fresh() {
            j.armed = fat.mark_dirty_bit(true).unwrap_or(false);
        }
        let armed = j.armed;
        let r = fat.save_step(path, data, j, step);
        let end = !matches!(r, Ok(false));
        if end && armed && !matches!(r, Err(Error::Io)) {
            let _ = fat.mark_dirty_bit(false);
        }
        if end {
            *j = SaveJob::default();
        }
        r
    }

    fn save_atomic_raw(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        match self.lookup(path) {
            Err(Error::NotFound) => {}
            Err(e) => return Err(e),
            Ok(n) if n.is_dir => return Err(Error::WrongKind),
            Ok(_) => {
                if let Volume::Fat(v) = self {
                    return v.replace_file(path, data);
                }
            }
        }
        match self {
            Volume::Fat(v) => v.create_file(path, data),
            Volume::ExFat(v) => {
                let mut tmp = [0u8; TMP_MAX];
                let t = tmp_name(path, &mut tmp)?;
                match v.remove_file(t) {
                    Ok(()) | Err(Error::NotFound) => {}
                    Err(e) => return Err(e),
                }
                v.create_file(t, data)?;
                match v.remove_file(path) {
                    Ok(()) | Err(Error::NotFound) => {}
                    Err(e) => return Err(e),
                }
                v.create_file(path, data)?;
                v.remove_file(t)
            }
        }
    }
}

const TMP_MAX: usize = 300;

/// `path` + ".tmp" 를 `buf` 에 만든다(할당 없이).
fn tmp_name<'a>(path: &str, buf: &'a mut [u8; TMP_MAX]) -> Result<&'a str, Error> {
    let n = path.len();
    if n + 4 > TMP_MAX {
        return Err(Error::InvalidName);
    }
    buf[..n].copy_from_slice(path.as_bytes());
    buf[n..n + 4].copy_from_slice(b".tmp");
    core::str::from_utf8(&buf[..n + 4]).map_err(|_| Error::InvalidName)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    fn vol(name: &str) -> Volume<ImageDisk> {
        Volume::mount(load(name)).unwrap()
    }

    fn pat(seed: u8, n: usize) -> Vec<u8> {
        (0..n).map(|i| (i as u8).wrapping_mul(11).wrapping_add(seed)).collect()
    }

    const IMAGES: [&str; 4] = ["fat16.img", "fat12.img", "mbr_fat32.img", "exfat.img"];

    #[test]
    fn mounts_every_kind_and_reads_like_efi_file() {
        for name in IMAGES {
            let mut v = vol(name);
            assert_eq!(v.is_exfat(), name == "exfat.img", "{name}");
            for (p, size) in expected() {
                let n = v.lookup(&p).unwrap_or_else(|e| panic!("{name} {p}: {e:?}"));
                // 64 KiB 칸 단위로 이어 읽기(hdcache 방식)
                let want = expected_bytes(&p, size);
                let mut got = vec![0u8; size];
                let mut off = 0usize;
                while off < size {
                    let end = (off + 65536).min(size);
                    assert_eq!(v.read_at(&n, off as u64, &mut got[off..end]).unwrap(), end - off);
                    off = end;
                }
                assert!(got == want, "{name} {p}");
                // 파일 끝을 넘겨 읽으면 잘림
                if size >= 10 {
                    let mut tail = [0u8; 100];
                    assert_eq!(v.read_at(&n, size as u64 - 10, &mut tail).unwrap(), 10);
                }
            }
        }
    }

    #[test]
    fn disk_image_style_writes_and_loads() {
        for name in ["fat16.img", "mbr_fat32.img", "exfat.img"] {
            let mut v = vol(name);
            let n = v.lookup("ROMS/KONAMI/GAME.ROM").unwrap();
            let patch = pat(3, 70000);
            v.write_at(&n, 1000, &patch).unwrap();
            let mut back = vec![0u8; 70000];
            v.read_at(&n, 1000, &mut back).unwrap();
            assert!(back == patch, "{name}");
            assert_eq!(v.write_at(&n, n.size - 1, &[1, 2]), Err(Error::OutOfRange));
            // 통째로 읽기
            let mut all = vec![0u8; 400000];
            assert_eq!(v.load("ROMS/KONAMI/GAME.ROM", &mut all).unwrap() as u64, n.size);
            let mut small = [0u8; 10];
            assert_eq!(v.load("ROMS/KONAMI/GAME.ROM", &mut small), Err(Error::OutOfRange));
            assert_eq!(v.load("NOPE.INI", &mut small), Err(Error::NotFound));
        }
    }

    #[test]
    fn save_atomic_creates_then_replaces_with_other_sizes() {
        for name in ["fat16.img", "mbr_fat32.img", "exfat.img"] {
            let mut v = vol(name);
            let mut buf = vec![0u8; 100_000];
            for (i, len) in [1000usize, 70_000, 300, 0, 5000].into_iter().enumerate() {
                let d = pat(i as u8, len);
                v.save_atomic("STATE.SAV", &d).unwrap();
                assert_eq!(v.load("STATE.SAV", &mut buf).unwrap(), len, "{name} #{i}");
                assert!(buf[..len] == d[..], "{name} #{i}");
            }
            assert_eq!(v.save_atomic("ROMS", &[1]), Err(Error::WrongKind));
            for (p, size) in expected() {
                let n = v.lookup(&p).unwrap();
                let mut b = vec![0u8; size];
                v.read_at(&n, 0, &mut b).unwrap();
                assert!(b == expected_bytes(&p, size), "{name} {p}");
            }
        }
    }

    /// 저장 도중 모든 쓰기 위치에서 끊겨도 `load` 는 **옛것 또는 새것 그대로**를 돌려준다(섞이지 않음). 다른 파일은 그대로.
    #[test]
    fn save_atomic_power_cut_everywhere() {
        for name in ["fat16.img", "mbr_fat32.img", "exfat.img"] {
            let old = pat(1, 9000);
            let new = pat(2, 40000);
            let mut v = vol(name);
            v.save_atomic("STATE.SAV", &old).unwrap();
            let image = v.into_inner().data;
            let faulty = |budget: usize| Volume::mount(FaultDisk { inner: ImageDisk { data: image.clone(), reads: 0 }, budget, writes: 0 }).unwrap();
            let mut v = faulty(usize::MAX);
            v.save_atomic("STATE.SAV", &new).unwrap();
            let total = match v {
                Volume::Fat(f) => f.into_inner().writes,
                Volume::ExFat(f) => f.into_inner().writes,
            };
            for k in 0..=total {
                let mut v = faulty(k);
                let r = v.save_atomic("STATE.SAV", &new);
                let mut v = Volume::mount(v.into_inner().inner).unwrap();
                let mut buf = vec![0u8; 100_000];
                let n = v.load("STATE.SAV", &mut buf).unwrap_or_else(|e| panic!("{name} k={k}: 저장 파일이 사라짐 {e:?}"));
                assert!(buf[..n] == old[..] || buf[..n] == new[..], "{name} k={k}: 섞임(길이 {n})");
                if r.is_ok() {
                    assert!(buf[..n] == new[..], "{name} k={k}: 성공이라는데 옛것");
                }
                for (p, size) in expected() {
                    let nd = v.lookup(&p).unwrap_or_else(|e| panic!("{name} k={k} {p}: {e:?}"));
                    let mut b = vec![0u8; size];
                    v.read_at(&nd, 0, &mut b).unwrap();
                    assert!(b == expected_bytes(&p, size), "{name} k={k} {p}");
                }
                // 끊긴 뒤에도 다시 저장할 수 있어야 한다
                v.save_atomic("STATE.SAV", &new).unwrap();
                let n = v.load("STATE.SAV", &mut buf).unwrap();
                assert!(buf[..n] == new[..], "{name} k={k}: 재저장");
            }
        }
    }
    /// 걸음 저장을 끝까지 돌린다. 걸음마다 `between` 을 부른다(다른 읽기가 끼는 자리). 걸음 수를 돌려준다
    fn step_all<D: BlockWrite>(v: &mut Volume<D>, path: &str, data: &[u8], step: usize, between: &mut dyn FnMut(&mut Volume<D>)) -> Result<usize, Error> {
        let mut j = SaveJob::default();
        let mut n = 0;
        loop {
            n += 1;
            if v.save_step(path, data, &mut j, step)? {
                return Ok(n);
            }
            between(v);
        }
    }

    /// 걸음 저장 (2026-12-21 개편 6단계): 새로 만들기·바꾸기 모두 통째 저장과 같은 결과, 걸음 사이 읽기는 **옛것 그대로**(새 파일이면 없음),
    /// 다른 파일 그대로. FAT 는 조각 수만큼 걸음이 나뉘고, exFAT 는 한 걸음.
    #[test]
    fn save_step_matches_save_atomic_and_reads_old_between_steps() {
        for name in ["fat16.img", "mbr_fat32.img", "exfat.img"] {
            let mut v = vol(name);
            let mut buf = vec![0u8; 200_000];
            let mut prev: Option<Vec<u8>> = None;
            for (i, len) in [1000usize, 150_000, 300, 0, 70_000].into_iter().enumerate() {
                let d = pat(i as u8 + 7, len);
                let old = prev.clone();
                let mut switched = false;
                let steps = step_all(&mut v, "STATE.SAV", &d, 4096, &mut |v| {
                    let mut b = vec![0u8; 200_000];
                    match (&old, v.load("STATE.SAV", &mut b)) {
                        // 전환 전에는 옛것, 전환(옛것 풀기 걸음 앞) 뒤에는 새것 — 다시 옛것으로 돌아가지 않음
                        (Some(o), Ok(n)) if !switched && b[..n] == o[..] => {}
                        (Some(_), Ok(n)) if b[..n] == d[..] => switched = true,
                        (Some(_), Ok(n)) => panic!("{name} #{i}: 걸음 사이에 섞임(길이 {n}, 전환 {switched})"),
                        (None, Err(Error::NotFound)) => {}
                        (o, r) => panic!("{name} #{i}: 걸음 사이 {:?} {r:?}", o.as_ref().map(Vec::len)),
                    }
                    let (p, size) = &expected()[0];
                    let nd = v.lookup(p).unwrap();
                    let mut b = vec![0u8; *size];
                    v.read_at(&nd, 0, &mut b).unwrap();
                    assert!(b == expected_bytes(p, *size), "{name} #{i}: 다른 파일");
                })
                .unwrap();
                if name == "exfat.img" {
                    assert_eq!(steps, 1, "{name}");
                } else if len > 8192 {
                    assert!(steps > 3, "{name} #{i}: 걸음이 안 나뉨 ({steps})");
                }
                assert_eq!(v.load("STATE.SAV", &mut buf).unwrap(), len, "{name} #{i}");
                assert!(buf[..len] == d[..], "{name} #{i}");
                prev = Some(d);
            }
            // 기록 폴더가 아니면 없는 폴더는 그대로 실패, 폴더 자리는 WrongKind
            assert_eq!(step_all(&mut v, "NODIR/X.SAV", &[1], 4096, &mut |_| {}), Err(Error::NotFound));
            assert_eq!(step_all(&mut v, "ROMS", &[1], 4096, &mut |_| {}), Err(Error::WrongKind));
            for (p, size) in expected() {
                let n = v.lookup(&p).unwrap();
                let mut b = vec![0u8; size];
                v.read_at(&n, 0, &mut b).unwrap();
                assert!(b == expected_bytes(&p, size), "{name} {p}");
            }
            // 빈 클러스터가 새지 않음: 같은 크기로 여러 번 바꿔도 마지막에 큰 파일이 들어간다
            for k in 0..20 {
                step_all(&mut v, "STATE.SAV", &pat(k, 150_000), 8192, &mut |_| {}).unwrap();
            }
        }
    }

    /// 50 KB 저장의 장치 쓰기 명령 수가 적다 — 클러스터 끝의 빈 섹터를 하나씩 쓰지 않는다 (2026-12-21: 예전에는 수십 번, 한 걸음 0.2 초)
    #[test]
    fn small_save_uses_few_device_writes() {
        for name in ["fat16.img", "mbr_fat32.img"] {
            let mut v = vol(name);
            v.save_atomic("STATE.SAV", &pat(1, 9000)).unwrap();
            let image = v.into_inner().data;
            let mut v = Volume::mount(FaultDisk { inner: ImageDisk { data: image, reads: 0 }, budget: usize::MAX, writes: 0 }).unwrap();
            step_all(&mut v, "STATE.SAV", &pat(2, 50_001), SAVE_STEP_TEST, &mut |_| {}).unwrap();
            let writes = match v {
                Volume::Fat(f) => f.into_inner().writes,
                Volume::ExFat(f) => f.into_inner().writes,
            };
            eprintln!("{name}: 50 KB 저장 쓰기 {writes} 번");
            // fat16 그림은 빈 자리가 이어져 있어 자료 한 번 + 끝 섹터 한 번 + FAT·폴더·표시 몇 번. fat32 그림은 빈 자리가 흩어져(조각마다 FAT 섹터) 많음
            let limit = if name == "fat16.img" { 12 } else { 40 };
            assert!(writes <= limit, "{name}: 쓰기 {writes} 번");
        }
    }

    const SAVE_STEP_TEST: usize = 256 << 10;

    /// 걸음 저장 도중 모든 쓰기 위치에서 끊겨도 옛것 또는 새것 그대로 (통째 저장과 같은 약속)
    #[test]
    fn save_step_power_cut_everywhere() {
        for name in ["fat16.img", "mbr_fat32.img"] {
            let old = pat(1, 9000);
            let new = pat(2, 40000);
            let mut v = vol(name);
            v.save_atomic("STATE.SAV", &old).unwrap();
            let image = v.into_inner().data;
            let faulty = |budget: usize| Volume::mount(FaultDisk { inner: ImageDisk { data: image.clone(), reads: 0 }, budget, writes: 0 }).unwrap();
            let mut v = faulty(usize::MAX);
            step_all(&mut v, "STATE.SAV", &new, 4096, &mut |_| {}).unwrap();
            let total = match v {
                Volume::Fat(f) => f.into_inner().writes,
                Volume::ExFat(f) => f.into_inner().writes,
            };
            for k in 0..=total {
                let mut v = faulty(k);
                let r = step_all(&mut v, "STATE.SAV", &new, 4096, &mut |_| {});
                let mut v = Volume::mount(v.into_inner().inner).unwrap();
                let mut buf = vec![0u8; 100_000];
                let n = v.load("STATE.SAV", &mut buf).unwrap_or_else(|e| panic!("{name} k={k}: 저장 파일이 사라짐 {e:?}"));
                assert!(buf[..n] == old[..] || buf[..n] == new[..], "{name} k={k}: 섞임(길이 {n})");
                if r.is_ok() {
                    assert!(buf[..n] == new[..], "{name} k={k}: 성공이라는데 옛것");
                }
                for (p, size) in expected() {
                    let nd = v.lookup(&p).unwrap_or_else(|e| panic!("{name} k={k} {p}: {e:?}"));
                    let mut b = vec![0u8; size];
                    v.read_at(&nd, 0, &mut b).unwrap();
                    assert!(b == expected_bytes(&p, size), "{name} k={k} {p}");
                }
                step_all(&mut v, "STATE.SAV", &new, 4096, &mut |_| {}).unwrap();
                let n = v.load("STATE.SAV", &mut buf).unwrap();
                assert!(buf[..n] == new[..], "{name} k={k}: 재저장");
            }
        }
    }

    fn fat32() -> crate::fat::Fat<ImageDisk> {
        match vol("mbr_fat32.img") {
            Volume::Fat(f) => f,
            Volume::ExFat(_) => unreachable!(),
        }
    }

    /// 같은 파일을 경로로 되풀이해 찾을 때(조각조각 읽기) 폴더를 다시 훑지 않고 섹터 하나만 읽는다. 파일이 바뀌거나 지워지면 새로 찾는다.
    #[test]
    fn repeated_lookup_of_one_path_reads_one_sector_and_follows_changes() {
        let mut f = fat32();
        f.create_dir("BIGDIR").unwrap();
        for i in 0..300 {
            f.create_file(&format!("BIGDIR/{i:04} a rather long file name.rom"), &pat(i as u8, 100)).unwrap();
        }
        let path = "BIGDIR/0299 a rather long file name.rom";
        let before = f.r.reads;
        let first = f.lookup(path).unwrap();
        let cold = f.r.reads - before;
        let before = f.r.reads;
        for _ in 0..10 {
            assert_eq!(f.lookup(path).unwrap(), first);
        }
        let warm = f.r.reads - before;
        eprintln!("lookup: first {cold} reads, next ten {warm} reads");
        assert_eq!(warm, 10, "되풀이 찾기는 한 번에 섹터 하나");
        assert!(cold > 10, "처음은 폴더를 훑는다 ({cold})");
        // 다른 파일을 찾으면 그쪽 것, 돌아와도 맞다
        let other = f.lookup("BIGDIR/0001 a rather long file name.rom").unwrap();
        assert_ne!(other, first);
        assert_eq!(f.lookup(path).unwrap(), first);
        // 목록 순서대로 다음 파일을 찾을 때는 폴더를 처음부터 훑지 않는다 (앞 항목 확인 1 + 그 다음 몇 섹터)
        f.lookup("BIGDIR/0200 a rather long file name.rom").unwrap();
        let before = f.r.reads;
        for i in 201..260 {
            let p = format!("BIGDIR/{i:04} a rather long file name.rom");
            let n = f.lookup(&p).unwrap();
            let mut b = [0u8; 100];
            assert_eq!(f.read(&n, 0, &mut b).unwrap(), 100);
            assert!(b[..] == pat(i as u8, 100)[..], "{p}");
        }
        let near = f.r.reads - before;
        eprintln!("lookup: 59 next-in-order files {near} reads (with the file reads)");
        assert!(near < 59 * 8, "이어 찾기 {near} 회");
        // 순서를 거슬러도, 다른 폴더·없는 이름도 맞다
        for i in [150, 3, 299, 0, 298] {
            let n = f.lookup(&format!("BIGDIR/{i:04} a rather long file name.rom")).unwrap();
            let mut b = [0u8; 100];
            f.read(&n, 0, &mut b).unwrap();
            assert!(b[..] == pat(i as u8, 100)[..], "{i}");
        }
        assert!(matches!(f.lookup("BIGDIR/0298 a rather long file nam.rom"), Err(Error::NotFound)));
        assert!(matches!(f.lookup("OTHER/0299 a rather long file name.rom"), Err(Error::NotFound)));
        assert_eq!(f.lookup(path).unwrap(), first);
        // 내용·크기가 바뀌면 새 것
        let new = pat(9, 70_000);
        f.remove_file(path).unwrap();
        f.create_file(path, &new).unwrap();
        let n = f.lookup(path).unwrap();
        assert_eq!(n.size, 70_000);
        let mut buf = vec![0u8; 70_000];
        assert_eq!(f.read(&n, 0, &mut buf).unwrap(), 70_000);
        assert!(buf == new);
        // 지우면 없다
        f.remove_file(path).unwrap();
        assert!(matches!(f.lookup(path), Err(Error::NotFound)));
    }

    /// FAT16 에서도(루트 폴더는 클러스터 사슬이 아님) 이어 찾기가 맞는 파일을 준다.
    #[test]
    fn lookup_in_order_is_correct_on_fat16_root_and_subfolder() {
        let Volume::Fat(mut f) = vol("fat16.img") else { unreachable!() };
        f.create_dir("SUB").unwrap();
        for i in 0..40 {
            f.create_file(&format!("{i:04} root file with a long name.rom"), &pat(i as u8, 64)).unwrap();
            f.create_file(&format!("SUB/{i:04} sub file with a long name.rom"), &pat(100 + i as u8, 64)).unwrap();
        }
        for round in 0..2 {
            for i in (0..40).chain([5, 39, 0]) {
                for (p, seed) in [(format!("{i:04} root file with a long name.rom"), i as u8), (format!("SUB/{i:04} sub file with a long name.rom"), 100 + i as u8)] {
                    let n = f.lookup(&p).unwrap();
                    let mut b = [0u8; 64];
                    assert_eq!(f.read(&n, 0, &mut b).unwrap(), 64);
                    assert!(b[..] == pat(seed, 64)[..], "round {round} {p}");
                }
            }
            for i in 0..40 {
                let p = format!("SUB/{i:04} sub file with a long name.rom");
                let n = f.lookup(&p).unwrap();
                let mut b = [0u8; 64];
                f.read(&n, 0, &mut b).unwrap();
                assert!(b[..] == pat(100 + i as u8, 64)[..], "round {round} in order {p}");
            }
        }
    }

    /// 큰 파일을 64 KiB 씩 이어 읽을 때, 클러스터 위치 캐시가 있으면 FAT 읽기가 크게 줄고 내용은 같다.
    #[test]
    fn chain_cache_makes_sequential_reads_cheap_and_correct() {
        let mut f = fat32();
        let big = pat(7, 24 * 1024 * 1024);
        f.create_file("BIG.IMG", &big).unwrap();
        let node = f.lookup("BIG.IMG").unwrap();
        let run = |f: &mut crate::fat::Fat<ImageDisk>, cached: bool| {
            let before = f.r.reads;
            let mut buf = vec![0u8; 65536];
            let mut off = 0usize;
            while off < big.len() {
                if !cached {
                    f.clear_chain_cache();
                }
                let n = f.read(&node, off as u64, &mut buf).unwrap();
                assert!(buf[..n] == big[off..off + n], "offset {off}");
                off += n;
            }
            f.r.reads - before
        };
        let with = run(&mut f, true);
        let without = run(&mut f, false);
        eprintln!("chain cache: reads with {with} without {without}");
        // 덩어리 384 개에 자료 읽기까지 넷씩. 캐시가 없어도 먼 자리는 묶음으로 찾으므로(`follow`) 비율이 아니라 횟수로 본다 (예전에는 없음 쪽이 섹터 하나씩이었음)
        assert!(with <= 384 * 4 + 16 && with < without, "캐시 {with} 회 vs 없음 {without} 회");
    }

    /// 무작위 위치 읽기·쓰기 뒤에도 내용이 맞고, 사슬이 바뀌는 쓰기(지우기·만들기·바꾸기) 뒤 옛 캐시가 새 파일을 망치지 않는다.
    #[test]
    fn chain_cache_stays_correct_across_random_access_and_chain_changes() {
        let mut f = fat32();
        let a = pat(1, 3_000_000);
        f.create_file("A.BIN", &a).unwrap();
        let na = f.lookup("A.BIN").unwrap();
        let mut seed = 12345u32;
        let mut rnd = |m: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as usize % m
        };
        for _ in 0..200 {
            let off = rnd(a.len() - 1);
            let len = 1 + rnd(70000.min(a.len() - off));
            let mut b = vec![0u8; len];
            let n = f.read(&na, off as u64, &mut b).unwrap();
            assert!(b[..n] == a[off..off + n], "off {off} len {len}");
        }
        // 지우고 다른 내용으로 다시 만들면(같은 클러스터를 다시 쓸 수 있음) 옛 캐시가 남아 있으면 안 된다
        f.remove_file("A.BIN").unwrap();
        let b = pat(2, 3_000_000);
        f.create_file("B.BIN", &b).unwrap();
        let nb = f.lookup("B.BIN").unwrap();
        for _ in 0..200 {
            let off = rnd(b.len() - 1);
            let len = 1 + rnd(70000.min(b.len() - off));
            let mut x = vec![0u8; len];
            let n = f.read(&nb, off as u64, &mut x).unwrap();
            assert!(x[..n] == b[off..off + n], "B off {off}");
        }
        // 바꾸기(크기 다르게) 뒤
        let c = pat(3, 1_200_000);
        f.replace_file("B.BIN", &c).unwrap();
        let nc = f.lookup("B.BIN").unwrap();
        for _ in 0..100 {
            let off = rnd(c.len() - 1);
            let len = 1 + rnd(70000.min(c.len() - off));
            let mut x = vec![0u8; len];
            let n = f.read(&nc, off as u64, &mut x).unwrap();
            assert!(x[..n] == c[off..off + n], "C off {off}");
        }
        // 제자리 쓰기 뒤 읽기
        let patch = pat(9, 5000);
        f.write_in_place(&nc, 700_000, &patch).unwrap();
        let mut x = vec![0u8; 5000];
        f.read(&nc, 700_000, &mut x).unwrap();
        assert!(x == patch);
    }

    #[test]
    fn chain_cache_exfat_chained_file_random_reads() {
        let mut v = match vol("exfat.img") {
            Volume::ExFat(e) => e,
            Volume::Fat(_) => unreachable!(),
        };
        let n = v.lookup("FRAG.BIN").unwrap();
        let want = expected_bytes("FRAG.BIN", n.size as usize);
        let mut seed = 99u32;
        for _ in 0..300 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let off = (seed >> 8) as usize % (want.len() - 1);
            let len = 1 + (seed >> 4) as usize % 20000.min(want.len() - off);
            let mut b = vec![0u8; len];
            let got = v.read(&n, off as u64, &mut b).unwrap();
            assert!(b[..got] == want[off..off + got], "off {off}");
        }
    }
}
