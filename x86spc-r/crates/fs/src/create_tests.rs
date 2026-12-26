// made in Kim.T.W. 수정일 : 2026-12-05
//! 새 파일·폴더 만들기 시험 (IO1-6b).

use crate::fat::{Fat, Flow};
use crate::fat_create::{FatTime, alias, fits_short, split_leaf, validate_name};
use crate::part::{Partition, scan};
use crate::testutil::*;
use crate::{DirEntry, Error};

fn part_start(d: &mut ImageDisk) -> u64 {
    let mut p = [Partition::default(); 4];
    assert!(scan(d, &mut p).unwrap() >= 1);
    p[0].start
}

fn mount_data(data: Vec<u8>, start: u64) -> Fat<ImageDisk> {
    Fat::mount(ImageDisk { data, reads: 0 }, start).unwrap()
}

fn list(v: &mut Fat<ImageDisk>, dir: &str) -> Vec<DirEntry> {
    let node = v.lookup(dir).unwrap();
    let mut out = Vec::new();
    v.walk(node, &mut |e| {
        out.push(*e);
        Flow::Continue
    })
    .unwrap();
    out
}

fn read_all(v: &mut Fat<ImageDisk>, path: &str) -> Vec<u8> {
    let n = v.lookup(path).unwrap_or_else(|e| panic!("{path}: {e:?}"));
    let mut b = vec![0u8; n.size as usize];
    assert_eq!(v.read(&n, 0, &mut b).unwrap(), b.len());
    b
}

fn pat(seed: u8, n: usize) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(3).wrapping_add(seed)).collect()
}

fn export(name: &str, data: &[u8]) {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fs_write_out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join(name), data).unwrap();
}

#[test]
fn name_rules() {
    assert_eq!(fits_short("NEW.TXT"), Some((*b"NEW     TXT", 0)));
    assert_eq!(fits_short("small.rom"), Some((*b"SMALL   ROM", 0x18)));
    assert_eq!(fits_short("Readme.txt"), None, "대소문자가 섞이면 긴 이름");
    assert_eq!(fits_short("toolongname.txt"), None);
    assert_eq!(fits_short("a b.txt"), None, "공백은 짧은 이름에 못 씀");
    assert_eq!(fits_short("noext"), Some((*b"NOEXT      ", 0x08)));
    assert_eq!(&alias("Long File Name Test.txt", 1), b"LONGFI~1TXT");
    assert_eq!(&alias("한글 파일.txt", 1), b"____~1  TXT");
    assert_eq!(&alias("abcdefgh.txt1", 12), b"ABCDE~12TXT");
    for bad in ["", ".", "..", "a:b", "x*y", "end.", "end ", " lead", "a\\b"] {
        assert_eq!(validate_name(bad), Err(Error::InvalidName), "{bad:?}");
    }
    assert_eq!(split_leaf("ROMS/KONAMI/new.rom"), ("ROMS/KONAMI", "new.rom"));
    assert_eq!(split_leaf("top.txt"), ("", "top.txt"));
}

#[test]
fn create_files_of_many_names_and_sizes() {
    for name in ["fat16.img", "mbr_fat32.img"] {
        let mut d = load(name);
        let start = part_start(&mut d);
        let mut v = mount_data(d.data, start);
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("NEW.TXT", pat(1, 100)),
            ("lower.rom", pat(2, 20000)),
            ("Mixed Case.bin", pat(3, 5000)),
            ("한글 새 파일.txt", "새 파일 내용\n".as_bytes().to_vec()),
            ("A Rather Long File Name For Testing.dat", pat(4, 513)),
            ("Collision One.txt", pat(5, 10)),
            ("Collision Two.txt", pat(6, 11)),
            ("empty.dat", Vec::new()),
            ("ROMS/KONAMI/new.rom", pat(7, 33333)),
            ("ROMS/Other Game.rom", pat(8, 70000)),
        ];
        for (path, data) in &cases {
            v.create_file(path, data).unwrap_or_else(|e| panic!("{name} {path}: {e:?}"));
        }
        for (path, data) in &cases {
            assert!(&read_all(&mut v, path) == data, "{name} {path} 내용");
            assert!(v.lookup(&path.to_uppercase()).is_ok(), "{name} {path} 대문자 조회");
        }
        assert_eq!(v.create_file("new.txt", b"x"), Err(Error::Exists));
        assert_eq!(v.create_file("a:b.txt", b"x"), Err(Error::InvalidName));
        assert_eq!(v.create_file("NOFOLDER/x.txt", b"x"), Err(Error::NotFound));
        let names: Vec<String> = list(&mut v, "").iter().map(|e| e.name.as_str().to_string()).collect();
        for want in ["Collision One.txt", "Collision Two.txt", "한글 새 파일.txt", "NEW.TXT", "lower.rom", "empty.dat"] {
            assert!(names.iter().any(|n| n == want), "{name}: 목록에 {want} 없음 {names:?}");
        }
        for (path, size) in expected() {
            assert!(read_all(&mut v, &path) == expected_bytes(&path, size), "{name} {path} 이 달라짐");
        }
        export(&format!("create_{name}"), &v.into_inner().data);
    }
}

#[test]
fn mkdir_then_files_inside() {
    for name in ["fat16.img", "mbr_fat32.img"] {
        let mut d = load(name);
        let start = part_start(&mut d);
        let mut v = mount_data(d.data, start);
        v.create_dir("SAVES").unwrap();
        v.create_dir("SAVES/Slot One").unwrap();
        v.create_file("SAVES/Slot One/state.sta", &pat(9, 12345)).unwrap();
        v.create_file("SAVES/sram.bin", &pat(10, 8192)).unwrap();
        assert!(v.lookup("SAVES").unwrap().is_dir);
        assert!(read_all(&mut v, "saves/slot one/STATE.STA") == pat(9, 12345));
        assert!(read_all(&mut v, "SAVES/sram.bin") == pat(10, 8192));
        assert_eq!(v.create_dir("SAVES"), Err(Error::Exists));
        export(&format!("mkdir_{name}"), &v.into_inner().data);
    }
}

/// 빈 클러스터 찾기는 FAT 섹터 하나를 한 번만 읽어야 한다. 항목마다 장치를 다시 읽으면 앞쪽이 찬 USB 에서 폴더 하나 만들기가
/// 수천~수십만 번 읽기가 되어 부팅이 `frame.first` 에서 수십 초 멈춘다(넘겨받은 USB 의 기본 폴더 만들기).
#[test]
fn mkdir_reads_each_fat_sector_once() {
    let mut d = load("mbr_fat32.img");
    let start = part_start(&mut d);
    let mut v = mount_data(d.data, start);
    v.create_file("BIG.BIN", &pat(1, 1 << 20)).unwrap(); // 앞쪽 클러스터를 많이 채운다
    let mut d = v.into_inner();
    d.reads = 0;
    let mut v = Fat::mount(d, start).unwrap();
    v.create_dir("AFTERBIG").unwrap();
    let reads = v.into_inner().reads;
    assert!(reads < 200, "폴더 하나에 읽기 {reads} 번");
}

/// 앞 글자가 같은 긴 이름(화면 저장 `X86MSX_NNNN.png` 같은 것)이 한 폴더에 99개를 넘어도 저장되고, 짧은 별칭이 겹치지 않는다.
#[test]
fn many_long_names_with_one_prefix() {
    for img in ["fat16.img", "mbr_fat32.img"] {
        let mut d = load(img);
        let start = part_start(&mut d);
        let mut v = mount_data(d.data, start);
        v.create_dir("SHOTS").unwrap();
        let path = |i: usize| format!("SHOTS/X86MSX_{i:04}.png");
        for i in 1..=130 {
            v.create_file(&path(i), &pat(i as u8, 20)).unwrap_or_else(|e| panic!("{img} {i}: {e:?}"));
        }
        // 지운 별칭 번호는 다시 쓸 수 있다
        v.remove_file(&path(50)).unwrap();
        v.create_file(&path(131), &pat(131, 20)).unwrap();
        for i in (1..=131).filter(|&i| i != 50) {
            assert!(read_all(&mut v, &path(i)) == pat(i as u8, 20), "{img} {i}");
        }
        let node = v.lookup("SHOTS").unwrap();
        let mut shorts = Vec::new();
        v.walk_slots(node.cluster, &mut |e, _, _, after_end| {
            if !after_end && e[0] != 0xE5 && e[11] != 0x0F && e[0] != b'.' {
                shorts.push(e[..11].to_vec());
            }
            Flow::Continue
        })
        .unwrap();
        assert_eq!(shorts.len(), 130, "{img}");
        shorts.sort();
        shorts.dedup();
        assert_eq!(shorts.len(), 130, "{img}: 짧은 별칭이 겹침");
        export(&format!("alias_{img}"), &v.into_inner().data);
    }
}

/// 폴더가 가득 차면 사슬을 늘린다(FAT32 는 512 B 클러스터라 16칸마다), 고정 크기 FAT16 루트는 깨끗이 실패한다.
#[test]
fn directory_grows_and_fixed_root_fills() {
    let mut d = load("mbr_fat32.img");
    let start = part_start(&mut d);
    let mut v = mount_data(d.data, start);
    let before = v.lookup("ROMS").unwrap();
    for i in 0..60 {
        let p = format!("ROMS/Generated Game Number {i:03}.rom");
        v.create_file(&p, &pat(i as u8, 100 + i * 7)).unwrap_or_else(|e| panic!("{p}: {e:?}"));
    }
    for i in 0..60 {
        let p = format!("ROMS/Generated Game Number {i:03}.rom");
        assert!(read_all(&mut v, &p) == pat(i as u8, 100 + i * 7), "{p}");
    }
    assert_eq!(v.lookup("ROMS").unwrap().cluster, before.cluster, "폴더의 첫 클러스터는 그대로");
    assert!(list(&mut v, "ROMS").len() >= 61);
    assert!(read_all(&mut v, "ROMS/KONAMI/GAME.ROM") == expected_bytes("ROMS/KONAMI/GAME.ROM", 300000));
    export("grow_mbr_fat32.img", &v.into_inner().data);

    let mut d = load("fat16.img");
    let start = part_start(&mut d);
    let mut v = mount_data(d.data, start);
    let mut made = 0usize;
    loop {
        let p = format!("F{made:05}.TXT");
        match v.create_file(&p, b"x") {
            Ok(()) => made += 1,
            Err(Error::DirFull) => break,
            Err(e) => panic!("{p}: {e:?}"),
        }
        assert!(made < 1000, "끝이 없음");
    }
    assert!(made > 400, "루트 폴더에 {made}개만 들어감");
    for i in (0..made).step_by(37) {
        assert_eq!(read_all(&mut v, &format!("F{i:05}.TXT")), b"x");
    }
    assert!(read_all(&mut v, "README.TXT") == expected_bytes("README.TXT", 10));
    export("full_root_fat16.img", &v.into_inner().data);
}

/// 전원 차단: 만드는 도중 어느 쓰기에서 끊어도 새 파일은 "없거나 온전히 있다", 다른 파일·폴더는 그대로.
#[test]
fn power_cut_at_every_write_while_creating() {
    for name in ["fat16.img", "mbr_fat32.img"] {
        let mut d = load(name);
        let start = part_start(&mut d);
        let image = d.data;
        for (path, data) in [
            ("Power Cut Test File.bin", pat(11, 5000)),
            ("short.bin", pat(12, 700)),
            ("ROMS/KONAMI/Deep Folder File.rom", pat(13, 9000)),
        ] {
            let faulty = |budget: usize| Fat::mount(FaultDisk { inner: ImageDisk { data: image.clone(), reads: 0 }, budget, writes: 0 }, start).unwrap();
            let mut v = faulty(usize::MAX);
            v.create_file(path, &data).unwrap();
            let total = v.into_inner().writes;
            assert!(total >= 3, "{name} {path}: 쓰기 {total}");
            for k in 0..=total {
                let mut v = faulty(k);
                let r = v.create_file(path, &data);
                let mut v = mount_data(v.into_inner().inner.data, start);
                match v.lookup(path) {
                    Ok(n) => {
                        assert_eq!(n.size as usize, data.len(), "{name} {path} k={k}: 크기");
                        assert!(read_all(&mut v, path) == data, "{name} {path} k={k}: 내용");
                    }
                    Err(Error::NotFound) => assert!(r.is_err(), "{name} {path} k={k}: 성공했다는데 없음"),
                    Err(e) => panic!("{name} {path} k={k}: {e:?}"),
                }
                let mut ranges: Vec<(u64, u64, String)> = Vec::new();
                for (p, size) in expected() {
                    assert!(read_all(&mut v, &p) == expected_bytes(&p, size), "{name} {path} k={k}: {p}");
                    let n = v.lookup(&p).unwrap();
                    v.extents(&n, &mut |l, s| ranges.push((l, l + s, p.clone()))).unwrap();
                }
                if let Ok(n) = v.lookup(path) {
                    v.extents(&n, &mut |l, s| ranges.push((l, l + s, path.to_string()))).unwrap();
                }
                ranges.sort();
                for w in ranges.windows(2) {
                    assert!(w[0].1 <= w[1].0, "{name} {path} k={k}: 구간 겹침 {} / {}", w[0].2, w[1].2);
                }
                let _ = list(&mut v, "");
                let _ = list(&mut v, "ROMS/KONAMI");
            }
        }
    }
}

#[test]
fn time_stamps_follow_set_time() {
    let mut d = load("fat16.img");
    let start = part_start(&mut d);
    let mut v = mount_data(d.data, start);
    v.set_time(FatTime { year: 2026, month: 11, day: 24, hour: 15, min: 30, sec: 10 });
    v.create_file("stamped.txt", b"t").unwrap();
    let n = v.lookup("stamped.txt").unwrap();
    let (lba, off) = n.entry.unwrap();
    let data = v.into_inner().data;
    let e = &data[lba as usize * 512 + off as usize..][..32];
    let date = u16::from_le_bytes([e[24], e[25]]);
    let time = u16::from_le_bytes([e[22], e[23]]);
    assert_eq!((date >> 9, (date >> 5) & 15, date & 31), (46, 11, 24));
    assert_eq!((time >> 11, (time >> 5) & 63, (time & 31) * 2), (15, 30, 10));
}

/// 빈 폴더 지우기: 든 것이 있으면 못 지움(NotEmpty), 비우면 지워지고(긴 이름 조각도) 클러스터가 풀려 다시 만들 수 있다. 루트·파일은 못 지움.
#[test]
fn remove_empty_dirs_only() {
    for name in ["fat16.img", "mbr_fat32.img"] {
        let mut d = load(name);
        let start = part_start(&mut d);
        let mut v = mount_data(d.data, start);
        v.create_dir("Some Long Folder Name").unwrap();
        v.create_file("Some Long Folder Name/a.bin", &pat(1, 5000)).unwrap();
        assert_eq!(v.remove_dir("Some Long Folder Name"), Err(Error::NotEmpty), "{name}");
        assert!(read_all(&mut v, "Some Long Folder Name/a.bin") == pat(1, 5000), "{name}");
        assert_eq!(v.remove_dir("Some Long Folder Name/a.bin"), Err(Error::WrongKind), "{name}: file");
        v.remove_file("Some Long Folder Name/a.bin").unwrap();
        v.remove_dir("Some Long Folder Name").unwrap();
        assert_eq!(v.lookup("Some Long Folder Name"), Err(Error::NotFound), "{name}");
        assert_eq!(v.remove_dir("Some Long Folder Name"), Err(Error::NotFound), "{name}");
        // 지운 자리·클러스터를 다시 쓸 수 있다 (새지 않음)
        for _ in 0..30 {
            v.create_dir("LOOPDIR").unwrap();
            v.remove_dir("LOOPDIR").unwrap();
        }
        for (path, size) in expected() {
            assert!(read_all(&mut v, &path) == expected_bytes(&path, size), "{name} {path}");
        }
    }
}

/// 지우기: 파일이 사라지고 긴 이름 조각도 정리되며 클러스터가 풀리고 다른 파일은 그대로. 지운 자리에 다시 만들 수 있다.
#[test]
fn remove_files_and_reuse_space() {
    for name in ["fat16.img", "mbr_fat32.img"] {
        let mut d = load(name);
        let start = part_start(&mut d);
        let mut v = mount_data(d.data, start);
        let lfn_count = |v: &mut Fat<ImageDisk>| {
            let mut n = 0;
            v.walk_slots(0, &mut |e, _, _, after_end| {
                if !after_end && e[0] != 0xE5 && e[11] == 0x0F {
                    n += 1;
                }
                Flow::Continue
            })
            .unwrap();
            n
        };
        let before_lfn = lfn_count(&mut v);
        v.create_file("Some Long Temporary Name.tmp", &pat(1, 30000)).unwrap();
        v.create_file("TEMP.BIN", &pat(2, 100)).unwrap();
        assert!(lfn_count(&mut v) > before_lfn);
        v.remove_file("Some Long Temporary Name.tmp").unwrap();
        v.remove_file("temp.bin").unwrap();
        assert_eq!(lfn_count(&mut v), before_lfn, "{name}: 긴 이름 조각이 남음");
        assert_eq!(v.lookup("TEMP.BIN"), Err(Error::NotFound));
        assert_eq!(v.lookup("Some Long Temporary Name.tmp"), Err(Error::NotFound));
        assert_eq!(v.remove_file("TEMP.BIN"), Err(Error::NotFound));
        assert_eq!(v.remove_file("ROMS"), Err(Error::WrongKind));
        // 지운 클러스터를 다시 쓸 수 있다: 비슷한 크기를 여러 번 만들고 지워도 공간이 새지 않음
        for i in 0..20 {
            v.create_file("loop.bin", &pat(i, 60000)).unwrap();
            assert!(read_all(&mut v, "loop.bin") == pat(i, 60000));
            v.remove_file("loop.bin").unwrap();
        }
        for (path, size) in expected() {
            assert!(read_all(&mut v, &path) == expected_bytes(&path, size), "{name} {path}");
        }
        export(&format!("remove_{name}"), &v.into_inner().data);
    }
}

/// 지우는 도중 전원이 끊겨도: 파일은 "온전히 있거나 없거나", 다른 것은 그대로, 구간이 겹치지 않음.
#[test]
fn power_cut_at_every_write_while_removing() {
    for name in ["fat16.img", "mbr_fat32.img"] {
        let mut d = load(name);
        let start = part_start(&mut d);
        let mut v = mount_data(d.data, start);
        let data = pat(21, 7000);
        v.create_file("Long Name To Remove.bin", &data).unwrap();
        let image = v.into_inner().data;
        let faulty = |budget: usize| Fat::mount(FaultDisk { inner: ImageDisk { data: image.clone(), reads: 0 }, budget, writes: 0 }, start).unwrap();
        let mut v = faulty(usize::MAX);
        v.remove_file("Long Name To Remove.bin").unwrap();
        let total = v.into_inner().writes;
        for k in 0..=total {
            let mut v = faulty(k);
            let r = v.remove_file("Long Name To Remove.bin");
            let mut v = mount_data(v.into_inner().inner.data, start);
            match v.lookup("Long Name To Remove.bin") {
                Ok(_) => {
                    assert!(read_all(&mut v, "Long Name To Remove.bin") == data, "{name} k={k}: 남은 파일 내용");
                    assert!(r.is_err(), "{name} k={k}: 지웠다는데 남음");
                }
                Err(Error::NotFound) => {}
                Err(e) => panic!("{name} k={k}: {e:?}"),
            }
            let mut ranges: Vec<(u64, u64, String)> = Vec::new();
            for (p, size) in expected() {
                assert!(read_all(&mut v, &p) == expected_bytes(&p, size), "{name} k={k}: {p}");
                let n = v.lookup(&p).unwrap();
                v.extents(&n, &mut |l, s| ranges.push((l, l + s, p.clone()))).unwrap();
            }
            ranges.sort();
            for w in ranges.windows(2) {
                assert!(w[0].1 <= w[1].0, "{name} k={k}: 구간 겹침");
            }
            let _ = list(&mut v, "");
            // 끊긴 뒤 다시 만들 수도 있어야 한다(짝 없는 긴 이름 조각이 남아도 문제없음)
            v.create_file("After Cut.bin", &pat(22, 1234)).unwrap();
            assert!(read_all(&mut v, "After Cut.bin") == pat(22, 1234));
        }
    }
}
