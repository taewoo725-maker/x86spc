// made in Kim.T.W. 수정일 : 2026-12-19
//! 부팅 때 블록 폴더 하나에서 쓸 드라이버 파일(첫째 + 대신 쓸 것 하나)과 자료 파일을 읽어 고른다 (종류와 상관없는 공통 부분).
//! 읽기는 부르는 쪽([`Env`])이 한다 — 고른 파일만 읽는다(예전처럼 모든 칩의 펌웨어를 읽지 않는다).
//! 모든 결정은 `DRVM.*` 기록 줄로 남긴다 (지문은 앞 8 자리만, 비밀 없음).

use crate::choose::{self, Cand, Facts, MAX_CANDS, Verdict, Why};
use crate::ini::{BlockIni, Name};
use crate::sha256::{self, Short};

/// 드라이버 파일 최대 크기
pub const MAX_DRV: usize = 4 << 20;
/// 자료 파일 최대 크기
pub const MAX_DATA: usize = 4 << 20;

/// 부르는 쪽이 해 줄 일
pub trait Env {
    /// 블록 폴더 안 파일 하나를 새 메모리에 읽는다 (끝까지 풀지 않음). 없으면 `None`
    fn read(&mut self, file: &str, max: usize) -> Option<&'static [u8]>;
    /// 기록 한 줄
    fn log(&mut self, a: core::fmt::Arguments<'_>);
}

/// 고른 파일 하나
#[derive(Clone, Copy)]
pub struct Picked {
    pub cand: Cand,
    pub bytes: &'static [u8],
    pub sha: [u8; 32],
}

/// 드라이버 파일을 고른다: `out` 에 첫째와 대신 쓸 것(있으면). 고른 수.
/// `failed(지문)` = 이 PC 에서 안 되는 파일로 적혔나 (UEFI 변수 목록·PC 기억).
pub fn pick(f: &Facts<'_>, failed: &dyn Fn(&[u8; 32]) -> bool, env: &mut dyn Env, out: &mut [Option<Picked>; 2]) -> usize {
    let mut cands = [Cand { file: Name::EMPTY, version: 0, expect: None, protected: false, listed: false, why: Why::Spare, failed: false }; MAX_CANDS];
    let n = choose::order(f, failed, &mut cands);
    for c in &cands[..n] {
        env.log(format_args!(
            "DRVM.cand file={} v={} sha={} prot={} listed={} failed={} why={}",
            c.file,
            c.version,
            c.expect.map_or(Short([0; 32]), Short),
            u8::from(c.protected),
            u8::from(c.listed),
            u8::from(c.failed),
            c.why.word()
        ));
    }
    let mut got = 0;
    let mut spare: Option<Picked> = None;
    for c in &cands[..n] {
        if got == 2 {
            break;
        }
        if c.why == Why::LastResort && got > 0 {
            break; // 실패로 적힌 것은 다른 것이 없을 때만
        }
        let Some(b) = env.read(c.file.as_str(), MAX_DRV) else {
            env.log(format_args!("DRVM.read file={} res=fail why=missing", c.file));
            continue;
        };
        let sha = sha256::sha256(b);
        match choose::verify(c, &sha) {
            Verdict::Changed => {
                env.log(format_args!("DRVM.lock file={} res=fail why=changed sha={} want={} (protected file was modified - not used)", c.file, Short(sha), c.expect.map_or(Short([0; 32]), Short)));
                continue;
            }
            Verdict::Unlisted => env.log(format_args!("DRVM.lock file={} res=test sha={} (not protected)", c.file, Short(sha))),
            Verdict::Ok => env.log(format_args!("DRVM.lock file={} res=ok sha={}", c.file, Short(sha))),
        }
        let p = Picked { cand: *c, bytes: b, sha };
        if failed(&sha) && c.why != Why::LastResort {
            env.log(format_args!("DRVM.skip file={} why=failed_on_this_pc", c.file));
            spare.get_or_insert(p);
            continue;
        }
        out[got] = Some(p);
        got += 1;
    }
    if got == 0
        && let Some(p) = spare
    {
        env.log(format_args!("DRVM.pick file={} why=last_resort", p.cand.file));
        out[0] = Some(p);
        got = 1;
    }
    got
}

/// 자료 파일을 `Data=` 순서로 모두 읽는다. 적힌 지문과 다르거나 없으면 `None` (블록을 쓰지 않는다)
pub fn read_data(ini: &BlockIni, env: &mut dyn Env, out: &mut [&'static [u8]; drvabi::MAX_FILES]) -> Option<usize> {
    read_data_for(ini, None, env, out)
}

/// [`read_data`] 인데, `chip` 이 `Use=` 에 있으면 그 칩이 쓰는 자료 파일만 읽는다 (안 읽은 칸은 빈 조각 — `Data=` 번호는 그대로).
/// 예: 인텔 AX211 블록 (자료 3.6 MB 가운데 한 칩이 쓰는 것은 둘).
pub fn read_data_for(ini: &BlockIni, chip: Option<(u16, u16)>, env: &mut dyn Env, out: &mut [&'static [u8]; drvabi::MAX_FILES]) -> Option<usize> {
    let mask = chip.and_then(|c| ini.data_mask(c.0, c.1));
    for (i, d) in ini.data().iter().enumerate() {
        if mask.is_some_and(|m| m & (1 << i) == 0) {
            env.log(format_args!("DRVM.data file={} res=skip (not used by this chip)", d.file));
            continue;
        }
        let Some(b) = env.read(d.file.as_str(), MAX_DATA) else {
            env.log(format_args!("DRVM.data file={} res=fail why=missing", d.file));
            return None;
        };
        let sha = sha256::sha256(b);
        if let Some(e) = d.sha
            && e != sha
        {
            env.log(format_args!("DRVM.data file={} res=fail why=changed sha={} want={}", d.file, Short(sha), Short(e)));
            return None;
        }
        env.log(format_args!("DRVM.data file={} res=ok bytes={} sha={}", d.file, b.len(), Short(sha)));
        out[i] = b;
    }
    Some(ini.data().len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini;
    use std::string::String;
    use std::vec::Vec;

    struct Fake {
        files: Vec<(&'static str, &'static [u8])>,
        log: Vec<String>,
        reads: Vec<String>,
    }
    impl Env for Fake {
        fn read(&mut self, file: &str, _: usize) -> Option<&'static [u8]> {
            self.reads.push(file.into());
            self.files.iter().find(|f| f.0.eq_ignore_ascii_case(file)).map(|f| f.1)
        }
        fn log(&mut self, a: core::fmt::Arguments<'_>) {
            self.log.push(std::format!("{a}"));
        }
    }

    fn hx(b: &[u8]) -> String {
        String::from_utf8(sha256::to_hex(&sha256::sha256(b)).to_vec()).unwrap()
    }

    #[test]
    fn picks_protected_refuses_changed_and_reads_only_needed() {
        let (v1, v2, v3): (&'static [u8], &'static [u8], &'static [u8]) = (b"driver one", b"driver two", b"driver three");
        let t = std::format!(
            "[Block]\nName=TESTCHIP\nClass=WIFI\nIds=10EC:C822\nData=fw.bin\n[TESTCHIP_v1.DRV]\nSha256={}\nProtected=1\n[TESTCHIP_v2.DRV]\nSha256={}\n[fw.bin]\nSha256={}\n",
            hx(v1),
            hx(v2),
            hx(b"fw")
        );
        let b = ini::parse(t.as_bytes()).unwrap();
        let present: Vec<Name> = ["TESTCHIP_v1.DRV", "TESTCHIP_v2.DRV", "TESTCHIP_v3.DRV"].iter().map(|s| Name::new(s).unwrap()).collect();
        let mut env = Fake { files: std::vec![("TESTCHIP_v1.DRV", v1), ("TESTCHIP_v2.DRV", v2), ("TESTCHIP_v3.DRV", v3), ("fw.bin", b"fw")], log: Vec::new(), reads: Vec::new() };
        let f = Facts { ini: &b, present: &present, good: None, test_first: false };
        let mut out = [None, None];
        assert_eq!(pick(&f, &|_| false, &mut env, &mut out), 2);
        assert_eq!(out[0].unwrap().cand.file.as_str(), "TESTCHIP_v1.DRV");
        assert_eq!(out[1].unwrap().cand.file.as_str(), "TESTCHIP_v3.DRV");
        assert_eq!(env.reads, ["TESTCHIP_v1.DRV", "TESTCHIP_v3.DRV"], "고른 둘만 읽음");
        // 보호 파일이 바뀜 → 쓰지 않고 다음 것
        env.files[0].1 = b"driver one (edited)";
        env.reads.clear();
        let mut out = [None, None];
        assert_eq!(pick(&f, &|_| false, &mut env, &mut out), 2);
        assert_eq!(out[0].unwrap().cand.file.as_str(), "TESTCHIP_v3.DRV");
        assert!(env.log.iter().any(|l| l.starts_with("DRVM.lock file=TESTCHIP_v1.DRV res=fail why=changed")));
        // 자료 파일
        let mut d = [&[][..]; drvabi::MAX_FILES];
        assert_eq!(read_data(&b, &mut env, &mut d), Some(1));
        env.files[3].1 = b"fw!";
        assert_eq!(read_data(&b, &mut env, &mut d), None);
    }

    #[test]
    fn data_for_reads_only_what_the_chip_needs() {
        let t = "[Block]\nName=AX\nIds=8086:7E40,8086:51F0\nData=a.ucode,b.ucode,LICENCE.txt\nUse=8086:7E40=b.ucode;*=a.ucode\n";
        let b = ini::parse(t.as_bytes()).unwrap();
        let mut env = Fake { files: std::vec![("a.ucode", b"AAAA"), ("b.ucode", b"BBBB"), ("LICENCE.txt", b"L")], log: Vec::new(), reads: Vec::new() };
        let mut d = [&[][..]; drvabi::MAX_FILES];
        assert_eq!(read_data_for(&b, Some((0x8086, 0x7E40)), &mut env, &mut d), Some(3));
        assert_eq!(env.reads, ["b.ucode"], "그 칩이 쓰는 파일만 읽음 (3.6 MB 를 다 읽지 않음)");
        assert!(d[0].is_empty() && d[1] == b"BBBB" && d[2].is_empty(), "번호는 그대로, 안 읽은 칸은 빈 조각");
        env.reads.clear();
        assert_eq!(read_data_for(&b, Some((0x8086, 0x51F0)), &mut env, &mut d), Some(3));
        assert_eq!(env.reads, ["a.ucode"]);
        env.reads.clear();
        assert_eq!(read_data(&b, &mut env, &mut d), Some(3));
        assert_eq!(env.reads.len(), 3, "read_data 는 예전처럼 모두 읽음");
    }

    #[test]
    fn failed_on_this_pc_is_last_resort() {
        let v1: &'static [u8] = b"only one";
        let t = std::format!("[Block]\nName=X\nIds=1:2\n[X_v1.DRV]\nSha256={}\nProtected=1\n", hx(v1));
        let b = ini::parse(t.as_bytes()).unwrap();
        let present = [Name::new("X_v1.DRV").unwrap()];
        let mut env = Fake { files: std::vec![("X_v1.DRV", v1)], log: Vec::new(), reads: Vec::new() };
        let bad = sha256::sha256(v1);
        let mut out = [None, None];
        assert_eq!(pick(&Facts { ini: &b, present: &present, good: None, test_first: false }, &|s| *s == bad, &mut env, &mut out), 1);
        assert_eq!(out[0].unwrap().cand.why, Why::LastResort);
    }
}
