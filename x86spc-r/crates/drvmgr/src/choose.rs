// made in Kim.T.W. 수정일 : 2026-12-19
//! 어느 드라이버 파일을 쓸지 고르기 (블록 폴더 하나 안에서) — 순서와 까닭을 정하고, 읽은 파일의 지문을 확인한다.
//!
//! 순서 규칙 (마스터님 결정 2026-12-18):
//! 1. 시험 스위치(`WifiDrvTest=1`)가 켜져 있으면 가장 새 판을 먼저.
//! 2. 이 PC 에서 IP 까지 됐던 파일(기억)이 있으면 그것.
//! 3. 없으면 보호된 파일(가장 새 보호 판).
//! 4. 보호된 것도 없으면 가장 새 시험 판.
//!
//! 그 뒤는 대신 쓸 것(같은 부팅 안 바로 바꿔 쓸 것)의 순서: 기억 → 보호 → 새 판부터.
//! 이 PC 에서 실패(멈춤·켜기 실패·IP 못 받음)로 적힌 파일은 맨 뒤로(다른 것이 하나도 없을 때만 씀).
//!
//! 지문 잠금: 보호된 파일(BLOCK.INI `Protected=1` 이거나 X86MSX 가 아는 파일 [`crate::KNOWN`])의 바이트가 적힌 지문과 다르면 쓰지 않는다.

use crate::ini::{BlockIni, Name, drv_name_version};

/// 고른 까닭
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// 시험 스위치: 가장 새 판
    TestSwitch,
    /// 이 PC 에서 IP 까지 됐던 파일
    Remembered,
    /// 보호된 파일
    Protected,
    /// 보호된 것이 없어 가장 새 판
    Newest,
    /// 대신 쓸 것
    Spare,
    /// 실패로 적힌 것 (다른 것이 없을 때만)
    LastResort,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::TestSwitch => "test_switch",
            Why::Remembered => "remembered",
            Why::Protected => "protected",
            Why::Newest => "newest",
            Why::Spare => "spare",
            Why::LastResort => "last_resort",
        }
    }
}

/// 후보 하나
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cand {
    pub file: Name,
    pub version: u32,
    /// 적힌 지문 (BLOCK.INI 또는 X86MSX 가 아는 값)
    pub expect: Option<[u8; 32]>,
    pub protected: bool,
    /// BLOCK.INI 에 있나 (없으면 폴더에만 있는 시험 파일)
    pub listed: bool,
    pub why: Why,
    /// 이 PC 에서 실패로 적힘 (적힌 지문 기준)
    pub failed: bool,
}

/// 고르는 데 쓰는 사실들
pub struct Facts<'a> {
    pub ini: &'a BlockIni,
    /// 폴더에 실제로 있는 .DRV 파일 이름 (목록을 못 읽으면 BLOCK.INI 의 것)
    pub present: &'a [Name],
    /// 이 PC·칩의 기억 (파일 이름, 지문)
    pub good: Option<(Name, [u8; 32])>,
    /// 시험 스위치
    pub test_first: bool,
}

pub const MAX_CANDS: usize = 8;

/// X86MSX 가 아는 지문 (이름이 같으면 이 값이어야 한다)
pub fn known(file: &str) -> Option<[u8; 32]> {
    crate::KNOWN.iter().find(|k| k.0.eq_ignore_ascii_case(file)).map(|k| k.1)
}

/// 순서를 정한다. `failed(지문)` = 이 PC 에서 실패로 적혔나. 후보 수.
pub fn order(f: &Facts<'_>, failed: &dyn Fn(&[u8; 32]) -> bool, out: &mut [Cand; MAX_CANDS]) -> usize {
    // 후보 모으기: 폴더에 있는 .DRV 중 블록 이름과 같은 것
    let mut all = [Cand { file: Name::EMPTY, version: 0, expect: None, protected: false, listed: false, why: Why::Spare, failed: false }; MAX_CANDS];
    let mut n = 0;
    for p in f.present {
        let Some((base, v)) = drv_name_version(p.as_str()) else { continue };
        if !base.eq_ignore_ascii_case(f.ini.name.as_str()) || n >= MAX_CANDS || all[..n].iter().any(|c| c.file.same(p.as_str())) {
            continue;
        }
        let e = f.ini.drv(p.as_str());
        let k = known(p.as_str());
        let expect = k.or(e.and_then(|e| e.sha));
        let protected = k.is_some() || e.is_some_and(|e| e.protected && e.sha.is_some());
        all[n] = Cand { file: *p, version: v, expect, protected, listed: e.is_some(), why: Why::Spare, failed: expect.as_ref().is_some_and(failed) };
        n += 1;
    }
    let all = &mut all[..n];
    // 새 판부터
    all.sort_unstable_by(|a, b| b.version.cmp(&a.version).then_with(|| a.file.as_str().cmp(b.file.as_str())));
    let mut m = 0;
    let mut take = |i: usize, why: Why, out: &mut [Cand; MAX_CANDS], used: &mut [bool; MAX_CANDS]| {
        if !used[i] {
            used[i] = true;
            out[m] = Cand { why, ..all[i] };
            m += 1;
        }
    };
    let mut used = [false; MAX_CANDS];
    let ok = |c: &Cand| !c.failed;
    if f.test_first
        && let Some(i) = all.iter().position(ok)
    {
        take(i, Why::TestSwitch, out, &mut used);
    }
    if let Some((g, sha)) = f.good
        && let Some(i) = all.iter().position(|c| c.file.same(g.as_str()) && ok(c) && c.expect.is_none_or(|e| e == sha))
    {
        take(i, Why::Remembered, out, &mut used);
    }
    if let Some(i) = all.iter().position(|c| c.protected && ok(c)) {
        take(i, Why::Protected, out, &mut used);
    }
    if let Some(i) = all.iter().position(ok) {
        take(i, Why::Newest, out, &mut used);
    }
    for (i, c) in all.iter().enumerate() {
        if ok(c) {
            take(i, Why::Spare, out, &mut used);
        }
    }
    // 실패로 적힌 것: 보호 판 먼저
    for i in (0..all.len()).filter(|&i| all[i].protected).chain(0..all.len()) {
        take(i, Why::LastResort, out, &mut used);
    }
    m
}

/// 읽은 파일의 지문 판정
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 써도 됨 (보호 파일이면 지문이 맞음)
    Ok,
    /// 보호 파일인데 바이트가 바뀜 — 쓰지 않는다
    Changed,
    /// 보호 표시가 아닌 파일인데 적힌 지문과 다름 (시험 파일로 쓴다 — 기록만)
    Unlisted,
}

/// 읽은 바이트의 지문으로 판정
pub fn verify(c: &Cand, actual: &[u8; 32]) -> Verdict {
    match (c.protected, c.expect) {
        (true, Some(e)) if &e != actual => Verdict::Changed,
        (false, Some(e)) if &e != actual => Verdict::Unlisted,
        (false, None) => Verdict::Unlisted,
        _ => Verdict::Ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini;

    fn names(v: &[&str]) -> std::vec::Vec<Name> {
        v.iter().map(|s| Name::new(s).unwrap()).collect()
    }

    fn ini_with(v1_prot: bool) -> BlockIni {
        let t = std::format!(
            "[Block]\nName=TESTCHIP\nIds=10EC:C822\nData=a.bin\n[TESTCHIP_v1.DRV]\nSha256={}\nProtected={}\n[TESTCHIP_v2.DRV]\nSha256={}\n",
            core::str::from_utf8(&crate::sha256::to_hex(&[1; 32])).unwrap(),
            u8::from(v1_prot),
            core::str::from_utf8(&crate::sha256::to_hex(&[2; 32])).unwrap()
        );
        ini::parse(t.as_bytes()).unwrap()
    }

    fn run(f: &Facts<'_>, failed: &[[u8; 32]]) -> std::vec::Vec<(std::string::String, Why)> {
        let mut out = [Cand { file: Name::EMPTY, version: 0, expect: None, protected: false, listed: false, why: Why::Spare, failed: false }; MAX_CANDS];
        let n = order(f, &|s| failed.contains(s), &mut out);
        out[..n].iter().map(|c| (std::string::String::from(c.file.as_str()), c.why)).collect()
    }

    #[test]
    fn protected_first_then_newest() {
        let ini = ini_with(true);
        let p = names(&["TESTCHIP_v2.DRV", "TESTCHIP_v1.DRV", "OTHER_v9.DRV", "readme.txt"]);
        let f = Facts { ini: &ini, present: &p, good: None, test_first: false };
        assert_eq!(run(&f, &[]), [("TESTCHIP_v1.DRV".into(), Why::Protected), ("TESTCHIP_v2.DRV".into(), Why::Newest)]);
        // 시험 스위치: 새 판 먼저, 보호 판이 대신
        let f = Facts { test_first: true, ..f };
        assert_eq!(run(&f, &[]), [("TESTCHIP_v2.DRV".into(), Why::TestSwitch), ("TESTCHIP_v1.DRV".into(), Why::Protected)]);
        // v2 가 이 PC 에서 실패로 적힘 → 스위치가 켜져도 v1 먼저, v2 는 마지막
        assert_eq!(run(&f, &[[2; 32]]), [("TESTCHIP_v1.DRV".into(), Why::TestSwitch), ("TESTCHIP_v2.DRV".into(), Why::LastResort)]);
    }

    #[test]
    fn remembered_wins_and_no_protection() {
        let ini = ini_with(false);
        let p = names(&["TESTCHIP_v1.DRV", "TESTCHIP_v2.DRV", "TESTCHIP_v3.DRV"]);
        // 보호 없음 → 가장 새 판(v3, BLOCK.INI 에 없는 시험 파일)
        let f = Facts { ini: &ini, present: &p, good: None, test_first: false };
        assert_eq!(run(&f, &[])[0], ("TESTCHIP_v3.DRV".into(), Why::Newest));
        // 기억(v2) 이 먼저
        let f = Facts { good: Some((Name::new("TESTCHIP_v2.DRV").unwrap(), [2; 32])), ..f };
        assert_eq!(run(&f, &[])[..2], [("TESTCHIP_v2.DRV".into(), Why::Remembered), ("TESTCHIP_v3.DRV".into(), Why::Newest)]);
        // 기억한 지문과 지금 적힌 지문이 다르면 기억은 쓰지 않는다
        let f = Facts { good: Some((Name::new("TESTCHIP_v2.DRV").unwrap(), [7; 32])), ..f };
        assert_eq!(run(&f, &[])[0].1, Why::Newest);
    }

    #[test]
    fn fingerprint_lock() {
        let c = Cand { file: Name::new("X_v1.DRV").unwrap(), version: 1, expect: Some([1; 32]), protected: true, listed: true, why: Why::Protected, failed: false };
        assert_eq!(verify(&c, &[1; 32]), Verdict::Ok);
        assert_eq!(verify(&c, &[2; 32]), Verdict::Changed);
        let t = Cand { protected: false, ..c };
        assert_eq!(verify(&t, &[2; 32]), Verdict::Unlisted);
        assert_eq!(verify(&Cand { expect: None, ..t }, &[2; 32]), Verdict::Unlisted);
        // X86MSX 가 아는 파일은 BLOCK.INI 를 고쳐도 보호된다
        let ini = ini::parse(b"[Block]\nName=RTL8822CE\n[RTL8822CE_v1.DRV]\nProtected=0\n").unwrap();
        let p = names(&["RTL8822CE_v1.DRV"]);
        let mut out = [c; MAX_CANDS];
        let n = order(&Facts { ini: &ini, present: &p, good: None, test_first: false }, &|_| false, &mut out);
        assert_eq!(n, 1);
        assert_eq!((out[0].protected, out[0].expect), (true, known("RTL8822CE_v1.DRV")));
    }
}
