// made in Kim.T.W. 수정일 : 2026-12-03
//! `Volume` 수준의 쓰기 시험 — 앞으로 USB 에 되쓰는 일(SRAM·스크린샷·가상 하드 폴더 되쓰기)이 FAT16·FAT32·exFAT 에서 같게 되는지,
//! 자리가 모자라면 **옛 내용이 그대로 남는지**, FAT12 는 분명히 "못 씀"으로 거절하는지 본다. 끝난 그림은 `target/fs_write_out/vw_*.img` 로 내보내
//! WSL 의 `fsck.vfat -n`·`fsck.exfat` 로 구조를 확인한다(`tools/fs_write_fsck.sh`).

use crate::testutil::*;
use crate::volume::Volume;
use crate::{Error, IoError};

fn pat(seed: u8, n: usize) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(7).wrapping_add(seed).wrapping_add((i / 251) as u8)).collect()
}

fn export(name: &str, v: Volume<ImageDisk>) {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fs_write_out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join(name), v.into_inner().data).unwrap();
}

fn read(v: &mut Volume<ImageDisk>, path: &str) -> Vec<u8> {
    let n = v.lookup(path).unwrap_or_else(|e| panic!("{path}: {e:?}"));
    let mut b = vec![0u8; n.size as usize];
    assert_eq!(v.read_at(&n, 0, &mut b).unwrap(), b.len());
    b
}

fn scenario(img: &str, out: &str) {
    let mut v = Volume::mount(load(img)).unwrap();
    // 폴더 만들기(SRAM·중첩) — 부모가 없으면 NotFound, 같은 이름이 있으면 Exists
    v.create_dir("SRAM").unwrap();
    assert_eq!(v.create_dir("SRAM"), Err(Error::Exists), "{img}");
    assert_eq!(v.create_dir("NOPARENT/SUB"), Err(Error::NotFound), "{img}");
    v.create_dir("Storage Device").unwrap();
    v.create_dir("Storage Device/VMFolder").unwrap();
    v.create_dir("Storage Device/VMFolder/NEXTORA").unwrap();
    // 새 파일 → 더 큰 내용으로 덮어쓰기(여러 클러스터) → 더 작은 내용으로 덮어쓰기: 매번 다시 읽어 같아야 함
    for (i, n) in [8192usize, 70_000, 100, 0, 3000].into_iter().enumerate() {
        let d = pat(i as u8, n);
        v.save_atomic("SRAM/GAME.SAV", &d).unwrap_or_else(|e| panic!("{img} save {n}: {e:?}"));
        assert!(read(&mut v, "SRAM/GAME.SAV") == d, "{img} {n}");
    }
    // 긴 이름·한글 이름
    let d = pat(9, 5000);
    v.save_atomic("Storage Device/VMFolder/NEXTORA/Long File Name 한글.txt", &d).unwrap();
    assert!(read(&mut v, "Storage Device/VMFolder/NEXTORA/Long File Name 한글.txt") == d, "{img}");
    // 가상 하드 되쓰기처럼 여러 파일을 만들고 일부는 지운다
    for k in 0..20u8 {
        v.save_atomic(&format!("Storage Device/VMFolder/NEXTORA/F{k:02}.BIN"), &pat(k, 300 + usize::from(k) * 211)).unwrap();
    }
    for k in (0..20u8).step_by(3) {
        v.remove_file(&format!("Storage Device/VMFolder/NEXTORA/F{k:02}.BIN")).unwrap();
        assert_eq!(v.lookup(&format!("Storage Device/VMFolder/NEXTORA/F{k:02}.BIN")), Err(Error::NotFound), "{img}");
    }
    assert_eq!(v.remove_file("Storage Device/VMFolder/NEXTORA/F00.BIN"), Err(Error::NotFound), "{img} remove twice");
    assert_eq!(v.remove_file("SRAM"), Err(Error::WrongKind), "{img} remove dir");
    for k in 0..20u8 {
        if k % 3 != 0 {
            let want = pat(k, 300 + usize::from(k) * 211);
            assert!(read(&mut v, &format!("Storage Device/VMFolder/NEXTORA/F{k:02}.BIN")) == want, "{img} F{k:02}");
        }
    }
    // 자리 모자람: 디스크가 찰 때까지 새 파일을 만든다 → NoSpace 에서 멈춘다. 그 뒤 있는 파일을 너무 큰 내용으로 덮어쓰려다 실패해도 옛 내용이 그대로여야 한다
    let keep = read(&mut v, "SRAM/GAME.SAV");
    let big = pat(1, 400_000);
    let mut filled = 0;
    let mut hit = false;
    for k in 0..400 {
        match v.save_atomic(&format!("FILL{k:03}.BIN"), &big) {
            Ok(()) => filled += 1,
            Err(Error::NoSpace) => {
                hit = true;
                break;
            }
            Err(e) => panic!("{img}: 채우기 {k}: {e:?}"),
        }
    }
    assert!(hit && filled > 0, "{img}: 디스크가 안 참 ({filled})");
    let huge = pat(2, 40_000_000);
    assert_eq!(v.save_atomic("SRAM/GAME.SAV", &huge), Err(Error::NoSpace), "{img}: 자리가 모자라면 NoSpace");
    assert!(read(&mut v, "SRAM/GAME.SAV") == keep, "{img}: 덮어쓰기에 실패하면 옛 내용이 그대로여야 함");
    assert!(read(&mut v, &format!("FILL{:03}.BIN", filled - 1)) == big, "{img}: 이미 쓴 파일은 그대로");
    // 지우면 자리가 돌아온다
    for k in 0..filled {
        v.remove_file(&format!("FILL{k:03}.BIN")).unwrap();
    }
    v.save_atomic("SRAM/AFTER.SAV", &pat(5, 200_000)).unwrap();
    assert!(read(&mut v, "SRAM/AFTER.SAV") == pat(5, 200_000), "{img}");
    export(out, v);
}

#[test]
fn volume_write_fat16() {
    scenario("fat16.img", "vw_fat16.img");
}

#[test]
fn volume_write_fat32() {
    scenario("mbr_fat32.img", "vw_fat32.img");
}

#[test]
fn volume_write_exfat() {
    scenario("exfat.img", "vw_exfat.img");
}

#[test]
fn fat12_write_is_refused_clearly() {
    let mut v = Volume::mount(load("fat12.img")).unwrap();
    assert!(matches!(v.save_atomic("A.SAV", b"x"), Err(Error::Unsupported(_))));
    assert!(matches!(v.create_dir("D"), Err(Error::Unsupported(_))));
    assert!(matches!(v.remove_file("README.TXT"), Err(Error::Unsupported(_))));
    // 읽기는 된다
    assert_eq!(read(&mut v, "README.TXT"), b"hello fat\n");
}

/// 쓰기 도중 장치가 실패(전원 차단·USB 빠짐)해도 `Err` 로 알리고 옛 파일은 온전해야 한다 — 몇 번째 쓰기에서 끊겨도.
#[test]
fn write_failure_is_reported_and_old_file_survives() {
    for img in ["fat16.img", "mbr_fat32.img", "exfat.img"] {
        for budget in 0..40 {
            let mut v = Volume::mount(FaultDisk { inner: load(img), budget: usize::MAX, writes: 0 }).unwrap();
            v.create_dir("SRAM").unwrap();
            let old = pat(1, 20_000);
            v.save_atomic("SRAM/A.SAV", &old).unwrap();
            let w0 = {
                let d = v.disk_mut();
                let w = d.writes;
                d.budget = w + budget;
                w
            };
            let _ = w0;
            let r = v.save_atomic("SRAM/A.SAV", &pat(2, 30_000));
            let d = v.disk_mut();
            d.budget = usize::MAX;
            let mut v2 = Volume::mount(FaultDisk { inner: ImageDisk { data: d.inner.data.clone(), reads: 0 }, budget: usize::MAX, writes: 0 }).unwrap();
            let mut out = vec![0u8; 40_000];
            let n = v2.load("SRAM/A.SAV", &mut out).unwrap_or_else(|e| panic!("{img} budget {budget}: 파일이 사라짐 {e:?}"));
            let new = pat(2, 30_000);
            assert!(out[..n] == old[..] || out[..n] == new[..], "{img} budget {budget}: 옛것도 새것도 아님 (result {r:?})");
            if r.is_ok() {
                assert!(out[..n] == new[..], "{img} budget {budget}: Ok 인데 새것이 아님");
            }
        }
    }
    let _ = IoError;
}

/// 더티 표시를 읽는다: FAT16/32 는 FAT[1] 의 ClnShutBitMask 가 0 이면, exFAT 은 VolumeFlags 비트 1 이 1 이면 더티.
fn is_dirty(data: &[u8]) -> bool {
    let v = Volume::mount(ImageDisk { data: data.to_vec(), reads: 0 }).unwrap();
    match v {
        Volume::Fat(f) => {
            let o = (f.fat_lba * 512) as usize;
            if f.kind == crate::fat::Kind::Fat32 {
                u32::from_le_bytes([data[o + 4], data[o + 5], data[o + 6], data[o + 7]]) & 0x0800_0000 == 0
            } else {
                u16::from_le_bytes([data[o + 2], data[o + 3]]) & 0x8000 == 0
            }
        }
        Volume::ExFat(f) => {
            let o = (f.part_lba * 512) as usize;
            u16::from_le_bytes([data[o + 106], data[o + 107]]) & 2 != 0
        }
    }
}

/// FAT 사본이 둘 이상이면 쓰기 뒤에도 모두 같아야 한다(FAT2 동기).
fn fat_copies_equal(data: &[u8]) -> bool {
    let v = Volume::mount(ImageDisk { data: data.to_vec(), reads: 0 }).unwrap();
    let Volume::Fat(f) = v else { return true };
    let sz = f.fatsz as usize * 512;
    let a = (f.fat_lba * 512) as usize;
    (1..f.nfats as usize).all(|k| data[a..a + sz] == data[a + k * sz..a + (k + 1) * sz])
}

#[test]
fn fat_copies_stay_in_sync_and_dirty_bit_is_cleared() {
    for img in ["fat16.img", "mbr_fat32.img", "exfat.img"] {
        let mut v = Volume::mount(load(img)).unwrap();
        assert!(!is_dirty(&v.disk_mut().data.clone()), "{img}: 시작은 깨끗");
        v.create_dir("SRAM").unwrap();
        for (i, n) in [8192usize, 70_000, 100, 0, 3000].into_iter().enumerate() {
            v.save_atomic("SRAM/G.SAV", &pat(i as u8, n)).unwrap();
        }
        v.create_file("NEW.BIN", &pat(3, 50_000)).unwrap();
        v.remove_file("NEW.BIN").unwrap();
        assert_eq!(v.remove_file("NEW.BIN"), Err(Error::NotFound));
        assert_eq!(v.create_dir("SRAM"), Err(Error::Exists));
        let data = v.into_inner().data;
        assert!(fat_copies_equal(&data), "{img}: FAT1 과 FAT2 가 다름");
        assert!(!is_dirty(&data), "{img}: 정상 완료·오류 끝난 뒤 더티가 남음");
    }
}

#[test]
fn dirty_bit_stays_after_device_failure_and_preexisting_dirt_is_kept() {
    for img in ["fat16.img", "mbr_fat32.img", "exfat.img"] {
        let image = load(img).data;
        let mut saw_err = false;
        for budget in 0..30 {
            let mut v = Volume::mount(FaultDisk { inner: ImageDisk { data: image.clone(), reads: 0 }, budget, writes: 0 }).unwrap();
            let r = v.save_atomic("SRAM.SAV", &pat(1, 40_000));
            let disk = v.into_inner();
            let (exhausted, data) = (disk.writes >= disk.budget, disk.inner.data);
            if r == Err(Error::Io) {
                saw_err = true;
                // 표시를 쓰기도 전에 끊긴 경우(budget 0)만 빼고 더티가 남아야 한다
                if budget >= 2 {
                    assert!(is_dirty(&data), "{img} budget {budget}: 장치 오류인데 더티 표시가 없음");
                }
            } else if r.is_ok() && !exhausted {
                assert!(!is_dirty(&data), "{img} budget {budget}: 성공했는데 더티가 남음");
            }
        }
        assert!(saw_err, "{img}");
        // 원래 더티였던 볼륨: 쓰기 뒤에도 더티 그대로
        let mut d = ImageDisk { data: image.clone(), reads: 0 };
        {
            let v = Volume::mount(ImageDisk { data: image.clone(), reads: 0 }).unwrap();
            let mut tmp = v;
            match &mut tmp {
                Volume::Fat(f) => {
                    let _ = f.mark_dirty_bit(true).unwrap();
                }
                Volume::ExFat(f) => {
                    let _ = f.mark_dirty_bit(true).unwrap();
                }
            }
            d.data = tmp.into_inner().data;
        }
        assert!(is_dirty(&d.data), "{img}");
        let mut v = Volume::mount(d).unwrap();
        v.save_atomic("X.SAV", b"hello").unwrap();
        assert!(is_dirty(&v.into_inner().data), "{img}: 원래 더티를 우리가 지워 버림");
    }
}
