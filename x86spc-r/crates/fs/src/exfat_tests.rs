// made in Kim.T.W. 수정일 : 2026-11-25
//! exFAT 만들기·지우기 시험 (IO1-6c).

use crate::exfat::ExFat;
use crate::testutil::*;
use crate::{BlockWrite, Error};

fn load_fat() -> ExFat<ImageDisk> {
    ExFat::mount(load("exfat.img"), 0).unwrap()
}

fn pat(seed: u8, n: usize) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(7).wrapping_add(seed)).collect()
}

fn read_all<R: BlockWrite>(v: &mut ExFat<R>, path: &str) -> Vec<u8> {
    let n = v.lookup(path).unwrap_or_else(|e| panic!("{path}: {e:?}"));
    let mut b = vec![0u8; n.size as usize];
    assert_eq!(v.read(&n, 0, &mut b).unwrap(), b.len());
    b
}

fn export(name: &str, data: &[u8]) {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fs_write_out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join(name), data).unwrap();
}

fn check_originals<R: BlockWrite>(v: &mut ExFat<R>, ctx: &str) {
    for (p, size) in expected() {
        let n = v.lookup(&p).unwrap_or_else(|e| panic!("{ctx}: {p}: {e:?}"));
        let mut b = vec![0u8; size];
        assert_eq!(v.read(&n, 0, &mut b).unwrap(), size, "{ctx}: {p}");
        assert!(b == expected_bytes(&p, size), "{ctx}: {p} 내용");
    }
}

fn root_chain_len<R: BlockWrite>(v: &mut ExFat<R>) -> u32 {
    let (mut c, mut n) = (v.root().cluster, 1);
    while let Some(x) = v.next(c, false).unwrap() {
        c = x;
        n += 1;
    }
    n
}

#[test]
fn create_read_remove_and_reuse() {
    let mut v = load_fat();
    v.create_file("NEW.TXT", &pat(1, 100)).unwrap();
    v.create_file("A Long Name With Spaces.bin", &pat(2, 70000)).unwrap();
    v.create_file("empty.dat", &[]).unwrap();
    v.create_dir("SAVES").unwrap();
    v.create_file("SAVES/slot1.sav", &pat(3, 5000)).unwrap();
    assert!(read_all(&mut v, "new.txt") == pat(1, 100));
    assert!(read_all(&mut v, "A Long Name With Spaces.bin") == pat(2, 70000));
    assert_eq!(read_all(&mut v, "empty.dat").len(), 0);
    assert!(read_all(&mut v, "SAVES/SLOT1.SAV") == pat(3, 5000));
    assert_eq!(v.create_file("new.TXT", &[1]), Err(Error::Exists));
    assert_eq!(v.create_file("NODIR/x.txt", &[1]), Err(Error::NotFound));
    check_originals(&mut v, "after create");
    let created = v.into_inner().data;
    export("exfat_create.img", &created);

    let mut v = ExFat::mount(ImageDisk { data: created, reads: 0 }, 0).unwrap();
    v.remove_file("A Long Name With Spaces.bin").unwrap();
    v.remove_file("NEW.TXT").unwrap();
    v.remove_file("empty.dat").unwrap();
    v.remove_file("SAVES/slot1.sav").unwrap();
    assert_eq!(v.lookup("new.txt"), Err(Error::NotFound));
    assert_eq!(v.remove_file("new.txt"), Err(Error::NotFound));
    assert_eq!(v.remove_file("SAVES"), Err(Error::WrongKind));
    // 빈 폴더만 지운다: 든 것이 있으면 못 지움, 비우면 지워지고 다시 만들 수 있다. 파일은 폴더 지우기로 못 지움
    v.create_file("SAVES/keep.sav", &pat(4, 300)).unwrap();
    assert_eq!(v.remove_dir("SAVES"), Err(Error::NotEmpty));
    assert!(read_all(&mut v, "SAVES/keep.sav") == pat(4, 300));
    v.remove_file("SAVES/keep.sav").unwrap();
    v.create_file("plain.bin", &[1, 2, 3]).unwrap();
    assert_eq!(v.remove_dir("plain.bin"), Err(Error::WrongKind));
    v.remove_file("plain.bin").unwrap();
    v.remove_dir("SAVES").unwrap();
    assert_eq!(v.lookup("SAVES"), Err(Error::NotFound));
    assert_eq!(v.remove_dir("SAVES"), Err(Error::NotFound));
    v.create_dir("SAVES").unwrap();
    v.remove_dir("SAVES").unwrap();
    // 지우고 만들기를 되풀이해도 공간·폴더 칸이 새지 않는다
    for i in 0..40 {
        v.create_file("loop.bin", &pat(i, 90000)).unwrap();
        assert!(read_all(&mut v, "loop.bin") == pat(i, 90000));
        v.remove_file("loop.bin").unwrap();
    }
    check_originals(&mut v, "after remove");
    export("exfat_remove.img", &v.into_inner().data);
}

/// 한글·악센트·짝 글자(이모지) 이름: 만들기·찾기(대소문자 무시)·중복 거부·지우기. 이름 해시는 `fsck.exfat` 이 따로 확인한다.
#[test]
fn unicode_names() {
    let mut v = load_fat();
    let names = [
        "한글.txt",
        "메가롬 게임 모음집 제1권 - 대한민국 MSX 사용자 모임.rom",
        "Café Éclair.bin",
        "ÀÉÎÕÜ.dat",
        "😀 smile.txt",
        "日本語のファイル名.rom",
    ];
    for (i, n) in names.iter().enumerate() {
        v.create_file(n, &pat(i as u8, 300 + i * 50)).unwrap();
    }
    for (i, n) in names.iter().enumerate() {
        assert!(read_all(&mut v, n) == pat(i as u8, 300 + i * 50), "{n}");
        assert_eq!(v.create_file(n, &[1]), Err(Error::Exists), "{n}");
    }
    assert!(read_all(&mut v, "CAFÉ ÉCLAIR.BIN") == pat(2, 400)); // 악센트 글자의 대소문자 무시
    assert!(read_all(&mut v, "àéîõü.DAT") == pat(3, 450));
    check_originals(&mut v, "unicode");
    export("exfat_unicode.img", &v.into_inner().data.clone());
}

#[test]
fn unicode_names_remove() {
    let mut v = load_fat();
    v.create_dir("저장").unwrap();
    v.create_file("저장/슬롯1.sav", &pat(9, 1000)).unwrap();
    assert!(read_all(&mut v, "저장/슬롯1.sav") == pat(9, 1000));
    v.remove_file("저장/슬롯1.sav").unwrap();
    assert_eq!(v.lookup("저장/슬롯1.sav"), Err(Error::NotFound));
    check_originals(&mut v, "unicode remove");
}

#[test]
fn root_directory_grows() {
    let mut v = load_fat();
    let before = root_chain_len(&mut v);
    for i in 0..300 {
        v.create_file(&format!("file_with_a_longer_name_{i:04}.dat"), &pat(i as u8, 700 + i)).unwrap();
    }
    assert!(root_chain_len(&mut v) > before, "루트가 늘어야 함");
    for i in [0usize, 77, 150, 299] {
        assert!(read_all(&mut v, &format!("file_with_a_longer_name_{i:04}.dat")) == pat(i as u8, 700 + i));
    }
    check_originals(&mut v, "grown");
    export("exfat_grow.img", &v.into_inner().data);
}

#[test]
fn no_space() {
    let mut v = load_fat();
    assert_eq!(v.create_file("huge.bin", &vec![0u8; 200 * 1024 * 1024]), Err(Error::NoSpace));
    check_originals(&mut v, "nospace");
}

/// 만드는 도중 모든 쓰기 위치에서 끊겨도: 파일은 "온전히 있거나 없거나", 옛 파일은 그대로, 이어서 쓸 수 있음.
fn cut_test(image: &[u8], name: &str, data: &[u8], ctx: &str) {
    let faulty = |budget: usize| ExFat::mount(FaultDisk { inner: ImageDisk { data: image.to_vec(), reads: 0 }, budget, writes: 0 }, 0).unwrap();
    let mut v = faulty(usize::MAX);
    v.create_file(name, data).unwrap();
    let total = v.into_inner().writes;
    for k in 0..=total {
        let mut v = faulty(k);
        let r = v.create_file(name, data);
        let mut v = ExFat::mount(v.into_inner().inner, 0).unwrap();
        match v.lookup(name) {
            Ok(_) => assert!(read_all(&mut v, name) == data, "{ctx} k={k}: 내용"),
            Err(Error::NotFound) => assert!(r.is_err(), "{ctx} k={k}: 성공이라는데 없음"),
            Err(e) => panic!("{ctx} k={k}: {e:?}"),
        }
        check_originals(&mut v, &format!("{ctx} k={k}"));
        v.create_file("after_cut.bin", &pat(9, 3000)).unwrap();
        assert!(read_all(&mut v, "after_cut.bin") == pat(9, 3000), "{ctx} k={k}: 이어 쓰기");
        check_originals(&mut v, &format!("{ctx} k={k} 이어 쓴 뒤"));
    }
}

#[test]
fn power_cut_while_creating() {
    let img = load("exfat.img").data;
    cut_test(&img, "Cut Test Long Name.bin", &pat(5, 20000), "file");
    cut_test(&img, "SAVES", &[], "empty");
}

#[test]
fn power_cut_while_growing_root() {
    let mut v = load_fat();
    let before = root_chain_len(&mut v);
    let mut i = 0;
    loop {
        let snap = v.into_inner().data;
        v = ExFat::mount(ImageDisk { data: snap.clone(), reads: 0 }, 0).unwrap();
        let name = format!("grow_{i:04}_long_enough_name.dat");
        v.create_file(&name, &pat(i as u8, 1000)).unwrap();
        if root_chain_len(&mut v) > before {
            cut_test(&snap, &name, &pat(i as u8, 1000), "grow");
            return;
        }
        i += 1;
        assert!(i < 1000);
    }
}

#[test]
fn power_cut_while_removing() {
    let mut v = load_fat();
    let data = pat(21, 30000);
    v.create_file("Long Name To Remove.bin", &data).unwrap();
    let image = v.into_inner().data;
    let faulty = |budget: usize| ExFat::mount(FaultDisk { inner: ImageDisk { data: image.clone(), reads: 0 }, budget, writes: 0 }, 0).unwrap();
    let mut v = faulty(usize::MAX);
    v.remove_file("Long Name To Remove.bin").unwrap();
    let total = v.into_inner().writes;
    for k in 0..=total {
        let mut v = faulty(k);
        let r = v.remove_file("Long Name To Remove.bin");
        let mut v = ExFat::mount(v.into_inner().inner, 0).unwrap();
        match v.lookup("Long Name To Remove.bin") {
            Ok(_) => {
                assert!(read_all(&mut v, "Long Name To Remove.bin") == data, "k={k}");
                assert!(r.is_err(), "k={k}");
            }
            Err(Error::NotFound) => {}
            Err(e) => panic!("k={k}: {e:?}"),
        }
        check_originals(&mut v, &format!("rm k={k}"));
        v.create_file("after.bin", &pat(8, 40000)).unwrap();
        assert!(read_all(&mut v, "after.bin") == pat(8, 40000));
        check_originals(&mut v, &format!("rm k={k} 이어 쓴 뒤"));
    }
}
