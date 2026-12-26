// made in Kim.T.W. 수정일 : 2026-12-21
//! 파일 서비스 시험: 가짜 저장소로 규약을, 두 스레드로 동시성을, 진짜 `Volume`(FAT16·exFAT 그림 파일)으로 연결을 본다.

use super::*;
use fs::{BlockRead, IoError};

/// 시험 도중 패닉해도 IO 스레드가 멈추게 하는 손잡이 포장: 버려질 때 멈춤 요청을 보낸다.
/// (이게 없으면 패닉한 시험이 `thread::scope` 에서 돌고 있는 IO 스레드를 영원히 기다려 시험 전체가 멈춘 것처럼 보인다.)
struct StopGuard<'c, 'a, const CH: usize, const Q: usize>(&'c mut Client<'a, CH, Q>);

impl<'a, const CH: usize, const Q: usize> core::ops::Deref for StopGuard<'_, 'a, CH, Q> {
    type Target = Client<'a, CH, Q>;
    fn deref(&self) -> &Self::Target {
        self.0
    }
}

impl<const CH: usize, const Q: usize> core::ops::DerefMut for StopGuard<'_, '_, CH, Q> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0
    }
}

impl<const CH: usize, const Q: usize> Drop for StopGuard<'_, '_, CH, Q> {
    fn drop(&mut self) {
        let mut n = 0u32;
        while self.0.stop().is_err() {
            std::thread::yield_now();
            n += 1;
            if n > 5_000_000 {
                break; // 요청 링이 영영 안 빈다면 포기(그래도 멈추지 않는 건 서버 쪽 문제)
            }
        }
    }
}

/// 메모리 속 저장소.
#[derive(Default)]
struct Mem {
    files: Vec<(String, Vec<u8>)>,
    saves: usize,
}

impl Store for Mem {
    fn size(&mut self, path: &str) -> Result<u64, Error> {
        self.files.iter().find(|(n, _)| n == path).map(|(_, d)| d.len() as u64).ok_or(Error::NotFound)
    }
    fn read(&mut self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        let (_, d) = self.files.iter().find(|(n, _)| n == path).ok_or(Error::NotFound)?;
        let o = (offset as usize).min(d.len());
        let n = out.len().min(d.len() - o);
        out[..n].copy_from_slice(&d[o..o + n]);
        Ok(n)
    }
    fn save(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        if path == "full" {
            return Err(Error::NoSpace);
        }
        self.saves += 1;
        self.save_inner(path, data)
    }
    fn list(&mut self, _path: &str, skip: u32, out: &mut [u8]) -> Result<(u32, usize, bool), Error> {
        let (mut count, mut used, mut more) = (0u32, 0usize, false);
        for (i, (n, d)) in self.files.iter().enumerate() {
            if (i as u32) < skip {
                continue;
            }
            match crate::dirent::pack(&mut out[used..], crate::dirent::Kind::File, d.len() as u64, n) {
                Some(k) => {
                    used += k;
                    count += 1;
                }
                None => {
                    more = true;
                    break;
                }
            }
        }
        Ok((count, used, more))
    }
    fn write_at(&mut self, path: &str, offset: u64, data: &[u8]) -> Result<(), Error> {
        let (_, d) = self.files.iter_mut().find(|(n, _)| n == path).ok_or(Error::NotFound)?;
        let o = offset as usize;
        if o + data.len() > d.len() {
            return Err(Error::OutOfRange);
        }
        d[o..o + data.len()].copy_from_slice(data);
        Ok(())
    }
}

impl Mem {
    fn save_inner(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        match self.files.iter_mut().find(|(n, _)| n == path) {
            Some((_, d)) => *d = data.to_vec(),
            None => self.files.push((path.to_string(), data.to_vec())),
        }
        Ok(())
    }
}

/// 저장을 `need` 걸음에 나눠 하는 저장소 (개편 6단계 시험). 걸음마다 무엇을 했는지 적는다
struct Stepper {
    m: Mem,
    need: usize,
    done_steps: usize,
    log: Vec<String>,
}

impl Store for Stepper {
    fn size(&mut self, path: &str) -> Result<u64, Error> {
        self.m.size(path)
    }
    fn read(&mut self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        self.log.push(format!("read {path}"));
        self.m.read(path, offset, out)
    }
    fn save(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.log.push(format!("save {path}"));
        self.m.save(path, data)
    }
    fn list(&mut self, path: &str, skip: u32, out: &mut [u8]) -> Result<(u32, usize, bool), Error> {
        self.m.list(path, skip, out)
    }
    fn write_at(&mut self, path: &str, offset: u64, data: &[u8]) -> Result<(), Error> {
        self.log.push(format!("write_at {path}"));
        self.m.write_at(path, offset, data)
    }
    fn save_step(&mut self, path: &str, data: &[u8], _job: &mut fs::SaveJob) -> Result<bool, Error> {
        self.done_steps += 1;
        self.log.push(format!("step {path} {}", self.done_steps));
        if self.done_steps < self.need {
            return Ok(false);
        }
        self.done_steps = 0;
        self.m.save_inner(path, data).map(|()| true)
    }
}

/// 걸음 저장 (2026-12-21 개편 6단계): 저장 걸음 사이에 **다른 파일 읽기**가 먼저 끝나고, 같은 파일 읽기·쓰기는 저장 뒤 차례를 지킨다.
/// 큰 파일(모음 버퍼 `Commit`)도 같다
#[test]
fn reads_of_other_files_go_between_save_steps() {
    let mut sb = vec![0u8; 256];
    let mut stage = vec![0u8; 1024];
    let sh: Shared<256, 8> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    s.set_save_buf(&mut sb);
    s.set_stage(&mut stage);
    let mut st = Stepper { m: Mem::default(), need: 3, done_steps: 0, log: Vec::new() };
    st.m.files.push(("a.bin".to_string(), pat(1, 100)));
    st.m.files.push(("b.bin".to_string(), pat(2, 100)));
    let new = pat(9, 200);
    c.save(10, "a.bin", &new).unwrap();
    c.read(11, "b.bin", 0, 10).unwrap();
    c.read(12, "a.bin", 0, 200).unwrap(); // 같은 파일 — 저장 뒤
    c.write_at(13, "b.bin", 0, &[7]).unwrap(); // 쓰기 — 저장 뒤
    c.read(14, "b.bin", 0, 5).unwrap();
    assert!(s.saving() || s.step(&mut st) == Step::Did);
    while s.step(&mut st) != Step::Idle {}
    assert!(!s.saving());
    let mut order = Vec::new();
    let mut out = [0u8; 256];
    while let Some(d) = c.poll(&mut out) {
        assert_eq!(d.status, status::OK, "꼬리표 {}", d.tag);
        if d.tag == 10 {
            assert_eq!(d.value, 200);
        }
        if d.tag == 12 {
            assert!(out[..200] == new[..], "저장 뒤 같은 파일 읽기는 새 내용");
        }
        if d.tag == 14 {
            assert_eq!(out[0], 7);
        }
        order.push(d.tag);
    }
    assert_eq!(order, [11, 10, 12, 13, 14], "다른 파일 읽기만 저장 앞으로");
    assert_eq!(st.log, ["step a.bin 1", "read b.bin", "step a.bin 2", "step a.bin 3", "read a.bin", "write_at b.bin", "read b.bin"]);

    // 큰 파일: 모음 버퍼에 넣고 확정 — 확정도 걸음으로, 사이에 다른 파일 읽기
    st.log.clear();
    let big = pat(3, 600);
    for (k, part) in big.chunks(256).enumerate() {
        c.append(20 + k as u32, (k * 256) as u64, part).unwrap();
    }
    while s.step(&mut st) != Step::Idle {}
    while c.poll(&mut out).is_some() {}
    c.commit(30, "big.sav", 600).unwrap();
    c.read(31, "b.bin", 0, 5).unwrap();
    while s.step(&mut st) != Step::Idle {}
    let mut order = Vec::new();
    while let Some(d) = c.poll(&mut out) {
        assert_eq!(d.status, status::OK);
        order.push((d.tag, d.value));
    }
    assert_eq!(order, [(31, 5), (30, 600)]);
    assert_eq!(st.m.files.iter().find(|(n, _)| n == "big.sav").map(|(_, d)| d.clone()), Some(big));
    let _ = c.stop();
    assert_eq!(s.step(&mut st), Step::Stop);
}

/// 저장 걸음 사이에 읽기가 끝없이 와도 저장은 `READS_PER_STEP` 번마다 한 걸음씩 나아간다
#[test]
fn save_steps_are_not_starved_by_reads() {
    let mut sb = vec![0u8; 256];
    let sh: Shared<256, 8> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    s.set_save_buf(&mut sb);
    let mut st = Stepper { m: Mem::default(), need: 4, done_steps: 0, log: Vec::new() };
    st.m.files.push(("b.bin".to_string(), pat(2, 100)));
    c.save(1, "a.bin", &pat(5, 50)).unwrap();
    s.step(&mut st);
    let mut out = [0u8; 256];
    let mut tag = 100;
    let mut saved = false;
    for _ in 0..200 {
        while c.read(tag, "b.bin", 0, 4).is_ok() {
            tag += 1;
        }
        s.step(&mut st);
        while let Some(d) = c.poll(&mut out) {
            saved |= d.tag == 1;
        }
        if saved {
            break;
        }
    }
    assert!(saved, "읽기에 밀려 저장이 안 끝남");
    let reads = st.log.iter().filter(|l| l.starts_with("read")).count();
    assert!(reads <= 3 * usize::from(READS_PER_STEP) + 8, "걸음 사이 읽기 {reads}");
    let _ = c.stop();
}

/// 걸음 저장 중 USB 가 빠지면(창고 비우기) 저장은 더 쓰지 않고 `IO` 로 끝난다
#[test]
fn save_job_ends_with_io_error_when_media_goes() {
    let mut sb = vec![0u8; 256];
    let sh: Shared<256, 8> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    s.set_save_buf(&mut sb);
    let mut st = Stepper { m: Mem::default(), need: 3, done_steps: 0, log: Vec::new() };
    c.save(1, "a.bin", &pat(5, 50)).unwrap();
    assert_eq!(s.step(&mut st), Step::Did);
    assert!(s.saving());
    s.forget_cache();
    assert_eq!(s.step(&mut st), Step::Did);
    assert!(!s.saving());
    let mut out = [0u8; 256];
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.status), (1, status::IO));
    assert_eq!(st.log, ["step a.bin 1"]);
    assert!(st.m.files.is_empty());
    let _ = c.stop();
}

/// 진짜 FAT 볼륨에서 큰 확정이 여러 걸음으로 나뉘고 결과는 같다
#[test]
fn commit_on_fat_volume_is_stepped() {
    let mut stage = vec![0u8; 2 << 20];
    let sh: Shared<65536, 8> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    s.set_stage(&mut stage);
    let mut v = Volume::mount(fixture("fat16.img")).unwrap();
    let big = pat(4, 900_000);
    for (k, part) in big.chunks(65536).enumerate() {
        c.append(k as u32, (k * 65536) as u64, part).unwrap();
        while s.step(&mut v) != Step::Idle {}
        let mut out = vec![0u8; 65536];
        while c.poll(&mut out).is_some() {}
    }
    c.commit(99, "STATE.SAV", big.len() as u64).unwrap();
    let mut steps = 0;
    while s.step(&mut v) != Step::Idle {
        steps += 1;
    }
    assert!(steps >= 4, "걸음 {steps}");
    let mut out = vec![0u8; 65536];
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.status, d.value), (99, status::OK, big.len() as u64));
    let mut buf = vec![0u8; 1 << 20];
    assert_eq!(v.load("STATE.SAV", &mut buf).unwrap(), big.len());
    assert!(buf[..big.len()] == big[..]);
    let _ = c.stop();
}

fn pat(seed: u8, n: usize) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(13).wrapping_add(seed)).collect()
}

/// 없는 파일·폴더 읽기가 여러 번 실패해도 읽기 버퍼가 새지 않아, 뒤의 읽기가 "바쁨" 으로 막히지 않는다
/// (실물에서 가상 하드 저장·탐색기가 "바쁨(2)" 으로 영영 실패하던 일)
#[test]
fn failed_reads_do_not_leak_buffers() {
    let sh: Shared<256, 8> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    let mut st = Mem::default();
    st.files.push(("a.bin".to_string(), pat(1, 50)));
    let mut out = [0u8; 256];

    for round in 0..20u32 {
        c.read(1, "none", 0, 10).unwrap();
        c.list(2, "none-dir", 0).unwrap();
        c.read(3, "a.bin", 0, 50).unwrap();
        while s.step(&mut st) == Step::Did {}
        let mut got = [0u8; 3];
        for g in &mut got {
            *g = c.poll(&mut out).unwrap().status;
        }
        assert_eq!(got[0], status::NOT_FOUND, "round {round}");
        assert_ne!(got[2], status::BUSY, "round {round}: 읽기가 막힘");
        assert_eq!(got[2], status::OK);
    }
    // 실패만 연달아 와도 (자료 읽기가 하나도 없어도) 다음 읽기가 된다
    for _ in 0..10 {
        c.read(4, "none", 0, 10).unwrap();
        while s.step(&mut st) == Step::Did {}
        assert_eq!(c.poll(&mut out).unwrap().status, status::NOT_FOUND);
    }
    c.read(5, "a.bin", 0, 50).unwrap();
    while s.step(&mut st) == Step::Did {}
    assert_eq!(c.poll(&mut out).unwrap().status, status::OK);
}

/// 같은 스레드에서 한 걸음씩: 규약(상태 코드·잘림·꼬리표)을 확인.
#[test]
fn protocol_single_thread() {
    let sh: Shared<256, 8> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    assert!(sh.open().is_none(), "한 번만 나뉜다");
    let mut st = Mem::default();
    let mut out = [0u8; 256];

    assert_eq!(s.step(&mut st), Step::Idle);
    c.save(1, "a.bin", &pat(1, 200)).unwrap();
    c.ask_size(2, "a.bin").unwrap();
    c.read(3, "a.bin", 100, 256).unwrap(); // 끝에서 잘려 100 바이트
    c.read(4, "none", 0, 10).unwrap();
    c.save(5, "full", &[1, 2, 3]).unwrap();
    while s.step(&mut st) == Step::Did {}
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.status, d.value), (1, status::OK, 200));
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.status, d.value), (2, status::OK, 200));
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.status, d.value), (3, status::OK, 100));
    assert!(out[..100] == pat(1, 200)[100..]);
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.status), (4, status::NOT_FOUND));
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.status), (5, status::NO_SPACE));
    assert!(c.poll(&mut out).is_none());
    assert_eq!(st.saves, 1);

    // 제자리 쓰기: 크기는 그대로, 범위를 넘으면 거절
    c.write_at(6, "a.bin", 10, &[0xEE; 20]).unwrap();
    c.write_at(7, "a.bin", 190, &[0xEE; 20]).unwrap();
    c.read(8, "a.bin", 0, 256).unwrap();
    while s.step(&mut st) == Step::Did {}
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.status, d.value), (6, status::OK, 20));
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.status), (7, status::BAD_REQUEST));
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.value), (8, 200));
    let mut want = pat(1, 200);
    want[10..30].fill(0xEE);
    assert!(out[..200] == want[..]);

    // 너무 큰 요청·긴 경로는 넣기 전에 거절
    assert_eq!(c.read(9, "a", 0, 257), Err(PostError::TooBig));
    assert_eq!(c.save(9, "a", &[0; 257]), Err(PostError::TooBig));
    assert_eq!(c.ask_size(9, &"x".repeat(PATH_MAX + 1)), Err(PostError::TooBig));
}

/// 큰 파일: 모음 버퍼에 조각을 넣고 통째로 저장(S2d 상태 저장). 모음 버퍼가 없거나 넘치면 NO_SPACE.
#[test]
fn append_and_commit_big_file() {
    let sh: Shared<64, 8> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    let mut st = Mem::default();
    let mut out = [0u8; 64];
    // 모음 버퍼가 없으면
    c.append(1, 0, &[1; 10]).unwrap();
    c.commit(2, "big.sta", 10).unwrap();
    while s.step(&mut st) == Step::Did {}
    assert_eq!(c.poll(&mut out).unwrap().status, status::NO_SPACE);
    assert_eq!(c.poll(&mut out).unwrap().status, status::NO_SPACE);
    // 모음 버퍼 300 바이트: 64 바이트씩 넣어 250 바이트 파일
    let stage: &'static mut [u8] = Box::leak(vec![0u8; 300].into_boxed_slice());
    s.set_stage(stage);
    let want = pat(7, 250);
    for (k, part) in want.chunks(64).enumerate() {
        c.append(10 + k as u32, (k * 64) as u64, part).unwrap();
        while s.step(&mut st) == Step::Did {}
        let d = c.poll(&mut out).unwrap();
        assert_eq!((d.status, d.value), (status::OK, part.len() as u64));
    }
    c.commit(20, "big.sta", 250).unwrap();
    // 넘치는 조각·넘치는 길이
    c.append(21, 280, &[0; 30]).unwrap();
    c.commit(22, "big.sta", 301).unwrap();
    while s.step(&mut st) == Step::Did {}
    let d = c.poll(&mut out).unwrap();
    assert_eq!((d.tag, d.status, d.value), (20, status::OK, 250));
    assert_eq!(c.poll(&mut out).unwrap().status, status::NO_SPACE);
    assert_eq!(c.poll(&mut out).unwrap().status, status::NO_SPACE);
    assert_eq!(st.files.iter().find(|(n, _)| n == "big.sta").unwrap().1, want);
    assert_eq!(st.saves, 1, "통째 저장 한 번");
}

/// 파일 복사: 조각을 옆 자리(모음 버퍼 뒤쪽)로 읽고 거기서 저장 — 모음 버퍼 앞쪽(상태 저장 자리)은 안 건드림
#[test]
fn load_to_side_and_commit() {
    let sh: Shared<64, 8> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    let mut st = Mem::default();
    let want = pat(3, 150);
    st.files.push(("a.rom".into(), want.clone()));
    let mut out = [0u8; 64];
    let stage: &'static mut [u8] = Box::leak(vec![0u8; 400].into_boxed_slice());
    s.set_stage(stage);
    c.append(1, 0, &[9; 64]).unwrap();
    for (k, off) in [0usize, 64, 128].into_iter().enumerate() {
        c.load(2 + k as u32, "a.rom", off as u64, 64.min(150 - off)).unwrap();
    }
    c.commit_side(6, "b.rom", 150).unwrap();
    c.commit(7, "head.bin", 64).unwrap();
    // 옆 자리(200 바이트)를 넘는 조각·길이
    c.load(8, "a.rom", 190, 20).unwrap();
    while s.step(&mut st) == Step::Did {}
    for _ in 0..6 {
        assert_eq!(c.poll(&mut out).unwrap().status, status::OK);
    }
    assert_eq!(c.poll(&mut out).unwrap().status, status::NO_SPACE);
    assert_eq!(st.files.iter().find(|(n, _)| n == "b.rom").unwrap().1, want);
    assert_eq!(st.files.iter().find(|(n, _)| n == "head.bin").unwrap().1, vec![9u8; 64]);
}

/// 완료 링이 가득: 서버는 돌며 기다리지 않고 `Busy` 로 돌아오고, 메인이 비우면 쥔 완료를 순서대로 넣는다
#[test]
fn full_completion_ring_returns_busy() {
    let sh: Shared<512, 2> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    let mut st = Mem::default();
    let mut tag = 0;
    let mut steps = Vec::new();
    // 완료를 안 꺼내고 요청을 계속 넣어 링을 채운다
    for _ in 0..8 {
        if c.ask_size(tag + 1, "x").is_ok() {
            tag += 1;
        }
        steps.push(s.step(&mut st));
    }
    assert!(steps.contains(&Step::Busy), "{steps:?}");
    assert_eq!(s.step(&mut st), Step::Busy);
    let mut out = [0u8; 8];
    let mut got = Vec::new();
    for _ in 0..32 {
        while let Some(d) = c.poll(&mut out) {
            assert_eq!(d.data_len(), 0);
            got.push(d.tag);
        }
        s.step(&mut st);
    }
    assert_eq!(got, (1..=tag).collect::<Vec<_>>());
}

/// 대기열이 가득이면 `Busy`(기다리지 않음), 처리가 진행되면 다시 들어간다. 읽기 결과를 안 가져가면 `BUSY` 완료.
#[test]
fn backpressure_never_blocks() {
    let sh: Shared<64, 4> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    let mut st = Mem::default();
    st.files.push(("f".into(), pat(7, 64)));
    for t in 0..4 {
        c.ask_size(t, "f").unwrap();
    }
    assert_eq!(c.ask_size(99, "f"), Err(PostError::Busy));
    assert_eq!(s.step(&mut st), Step::Did);
    c.ask_size(99, "f").unwrap();
    let mut out = [0u8; 64];
    let mut n = 0;
    // 완료 링도 Q 칸이라 한 번에 Q 건까지만 쌓인다 → 메인이 가져가며 진행
    loop {
        let did = s.step(&mut st) == Step::Did;
        while c.poll(&mut out).is_some() {
            n += 1;
        }
        if !did {
            break;
        }
    }
    assert_eq!(n, 5);

    // 읽기 결과 버퍼는 3개: 가져가지 않고 계속 읽으면 4번째부터 BUSY
    for t in 0..4 {
        c.read(100 + t, "f", 0, 64).unwrap();
        s.step(&mut st);
    }
    let mut got = [0u8; 4];
    let mut raw = Vec::new();
    while let Some(d) = c.done.pop() {
        raw.push(d);
    }
    for (i, d) in raw.iter().enumerate() {
        got[i] = d.status;
    }
    assert_eq!(got, [status::OK, status::OK, status::OK, status::BUSY]);
}

/// IO 코어(스레드)가 루프를 돌고, 메인이 요청을 쏟아내며 결과를 맞춰 본다. 저장 → 읽어 확인 → 멈춤.
#[test]
fn two_threads_roundtrip() {
    static SH: Shared<1024, 8> = Shared::new();
    let (mut c, mut s) = SH.open().unwrap();
    let io = std::thread::spawn(move || {
        let mut st = Mem::default();
        s.serve(&mut st, std::thread::yield_now);
        st.saves
    });
    let rounds = if cfg!(miri) { 6 } else { 300 };
    let mut out = [0u8; 1024];
    for i in 0..rounds {
        let name = format!("f{}", i % 5);
        let data = pat(i as u8, 100 + (i * 7) % 900);
        let mut tries = 0u64;
        while c.save(i as u32, &name, &data).is_err() {
            std::thread::yield_now();
            tries += 1;
            assert!(tries < 50_000_000);
        }
        // 저장 완료를 기다린 뒤(같은 이름 읽기는 저장 뒤여야 하므로) 읽는다
        loop {
            if let Some(d) = c.poll(&mut out) {
                assert_eq!((d.tag, d.status), (i as u32, status::OK));
                break;
            }
            std::thread::yield_now();
        }
        c.read(1000 + i as u32, &name, 0, 1024).unwrap();
        loop {
            if let Some(d) = c.poll(&mut out) {
                assert_eq!((d.tag, d.status, d.value), (1000 + i as u32, status::OK, data.len() as u64));
                assert!(out[..data.len()] == data[..], "라운드 {i}: 내용이 다름");
                break;
            }
            std::thread::yield_now();
        }
    }
    while c.stop().is_err() {
        std::thread::yield_now();
    }
    assert_eq!(io.join().unwrap(), rounds);
}

// ---- 진짜 Volume ----

struct Img(Vec<u8>);
impl BlockRead for Img {
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), IoError> {
        let s = (lba * 512) as usize;
        buf.copy_from_slice(self.0.get(s..s + buf.len()).ok_or(IoError)?);
        Ok(())
    }
}
impl BlockWrite for Img {
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), IoError> {
        let s = (lba * 512) as usize;
        self.0.get_mut(s..s + buf.len()).ok_or(IoError)?.copy_from_slice(buf);
        Ok(())
    }
    fn flush(&mut self) -> Result<(), IoError> {
        Ok(())
    }
}

fn fixture(name: &str) -> Img {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fs/fixtures").join(name);
    Img(std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
}

fn volume_service(img: &str) {
    static SH: Shared<4096, 8> = Shared::new();
    // 시험마다 새 자리가 필요하므로 정적 대신 지역 값 + 범위 스레드
    let sh: Shared<4096, 8> = Shared::new();
    let _ = &SH;
    let (mut c_raw, mut s) = sh.open().unwrap();
    let mut c = StopGuard(&mut c_raw);
    let vol = Volume::mount(fixture(img)).unwrap();
    std::thread::scope(|sc| {
        let io = sc.spawn(move || {
            let mut vol = vol;
            s.serve(&mut vol, std::thread::yield_now);
            vol
        });
        let mut out = [0u8; 4096];
        let wait = |c: &mut Client<'_, 4096, 8>, out: &mut [u8]| loop {
            if let Some(d) = c.poll(out) {
                return d;
            }
            std::thread::yield_now();
        };
        // 읽기: 그림 속 파일
        c.ask_size(1, "README.TXT").unwrap();
        let d = wait(&mut c, &mut out);
        assert_eq!((d.status, d.value), (status::OK, 10), "{img}");
        c.read(2, "ROMS/KONAMI/small.rom", 0, 4096).unwrap();
        let d = wait(&mut c, &mut out);
        assert_eq!((d.status, d.value), (status::OK, 700), "{img}");
        // 저장(새 파일·같은 이름 덮어쓰기·크기 변경) 뒤 읽기
        for (i, n) in [300usize, 4000, 50].into_iter().enumerate() {
            let data = pat(i as u8, n);
            c.save(10 + i as u32, "SAVE.DAT", &data).unwrap();
            let d = wait(&mut c, &mut out);
            assert_eq!((d.status, d.value), (status::OK, n as u64), "{img} save {i}");
            c.read(20 + i as u32, "SAVE.DAT", 0, 4096).unwrap();
            let d = wait(&mut c, &mut out);
            assert_eq!((d.status, d.value), (status::OK, n as u64), "{img} read {i}");
            assert!(out[..n] == data[..], "{img}: 저장한 내용이 다름 ({i})");
        }
        // 하드 이미지식 제자리 쓰기(작은 ROM 파일 가운데 100 바이트): 앞뒤는 그대로, 크기는 700 그대로, 끝을 넘으면 거절
        c.read(40, "ROMS/KONAMI/small.rom", 0, 4096).unwrap();
        wait(&mut c, &mut out);
        let before = out[..700].to_vec();
        c.write_at(41, "ROMS/KONAMI/small.rom", 300, &[0x5A; 100]).unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::OK, "{img}");
        c.write_at(42, "ROMS/KONAMI/small.rom", 650, &[1; 100]).unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::BAD_REQUEST, "{img}");
        c.read(43, "ROMS/KONAMI/small.rom", 0, 4096).unwrap();
        let d = wait(&mut c, &mut out);
        assert_eq!(d.value, 700, "{img}");
        let mut want = before;
        want[300..400].fill(0x5A);
        assert!(out[..700] == want[..], "{img}: 제자리 쓰기 결과가 다름");
        // 기록 폴더(Screenshots·Audio·Video·States)는 없으면 만들어 새 파일을 둔다 (스크린샷·소리 저장), 다른 폴더는 만들지 않는다
        for (i, (p, ok)) in [("Screenshots/X86MSX_0001.png", true), ("Screenshots/X86MSX_0002.png", true), ("AUDIO/X86MSX_0001.wav", true), ("Nope/x.bin", false)].into_iter().enumerate() {
            let data = pat(i as u8, 4000);
            c.save(50 + i as u32, p, &data).unwrap();
            let d = wait(&mut c, &mut out);
            assert_eq!(d.status == status::OK, ok, "{img} {p}");
            if ok {
                c.read(60 + i as u32, p, 0, 4096).unwrap();
                let d = wait(&mut c, &mut out);
                assert_eq!(d.value, 4000, "{img} {p}");
                assert!(out[..4000] == data[..], "{img} {p}");
            }
        }
        // 폴더 만들기(되풀이해도 성공)·그 안에 새 파일·파일 지우기·없는 파일 지우기·파일 자리에 폴더 만들기
        c.mkdir(70, "NEWDIR").unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::OK, "{img} mkdir");
        c.mkdir(71, "NEWDIR").unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::OK, "{img} mkdir again");
        c.mkdir(72, "README.TXT").unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::BAD_REQUEST, "{img} mkdir over a file");
        c.mkdir(73, "NOPARENT/SUB").unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::NOT_FOUND, "{img} mkdir without parent");
        let data = pat(9, 3000);
        c.save(74, "NEWDIR/FILE.BIN", &data).unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::OK, "{img} save in new dir");
        c.read(75, "NEWDIR/FILE.BIN", 0, 4096).unwrap();
        let d = wait(&mut c, &mut out);
        assert!(d.value == 3000 && out[..3000] == data[..], "{img} read back");
        c.remove(76, "NEWDIR/FILE.BIN").unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::OK, "{img} remove");
        c.ask_size(77, "NEWDIR/FILE.BIN").unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::NOT_FOUND, "{img} removed");
        c.remove(78, "NEWDIR/FILE.BIN").unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::NOT_FOUND, "{img} remove again");
        c.ask_size(30, "NOPE.TXT").unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::NOT_FOUND);
        c.ask_size(31, "ROMS").unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::BAD_REQUEST);
        c.stop().unwrap();
        // 원래 있던 파일은 그대로
        let mut vol = io.join().unwrap();
        let mut b = [0u8; 10];
        assert_eq!(vol.load("README.TXT", &mut b).unwrap(), 10);
    });
}

#[test]
fn volume_fat16() {
    volume_service("fat16.img");
}

#[test]
fn volume_exfat() {
    volume_service("exfat.img");
}

// ---- 하드 이미지 캐시 ----

use crate::hdcache::HdCache;
use core::task::Poll;

const HB: usize = 4096;

/// IO 코어 스레드를 띄우고 `f` 에 메인 쪽 손잡이를 준다. 끝나면 멈추고 저장소를 돌려준다.
fn with_hd_service<R>(file: Vec<u8>, f: impl FnOnce(&mut Client<'_, HB, 8>) -> R) -> (R, Mem) {
    let sh: Shared<HB, 8> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    std::thread::scope(|sc| {
        let io = sc.spawn(move || {
            let mut st = Mem::default();
            st.files.push(("hd.img".into(), file));
            s.serve(&mut st, std::thread::yield_now);
            st
        });
        let r = {
            let mut g = StopGuard(&mut c);
            f(&mut g)
            // g 가 버려지며 멈춤 요청을 보낸다(패닉해도)
        };
        (r, io.join().unwrap())
    })
}

/// 끝날 때까지 되풀이해 부른다(에뮬이 프레임마다 다시 부르는 것과 같다). (결과, 보류 횟수)
fn spin<T>(mut f: impl FnMut() -> Poll<T>) -> (T, u32) {
    let mut pend = 0;
    loop {
        if let Poll::Ready(v) = f() {
            return (v, pend);
        }
        pend += 1;
        assert!(pend < 50_000_000, "응답이 안 옴");
        std::thread::yield_now();
    }
}

#[test]
fn hdcache_sequential_and_random_reads() {
    let file = pat(3, 300_000);
    let want = file.clone();
    let ((hits, pending), _) = with_hd_service(file, |c| {
        let mut hd: HdCache<HB, 4> = HdCache::new("hd.img");
        let (mut off, mut buf, mut pending) = (0u64, [0u8; 512], 0u32);
        // 섹터(512 B)씩 앞에서부터 끝까지
        while off < 300_000 {
            let (r, p) = spin(|| hd.read(c, off, &mut buf));
            pending += u32::from(p > 0); // 기다린 읽기 수(되풀이 횟수가 아니라)
            let n = r.unwrap();
            assert_eq!(n, 512.min(300_000 - off as usize), "off {off}");
            assert!(buf[..n] == want[off as usize..off as usize + n], "off {off}");
            off += n as u64;
        }
        // 블록 경계를 넘는 읽기, 파일 끝에서 짧아지는 읽기, 무작위
        let mut big = [0u8; 3000];
        for &o in &[4000u64, 8000, 100_000, 5000, 299_000, 0] {
            let (r, _) = spin(|| hd.read(c, o, &mut big));
            let n = r.unwrap();
            assert_eq!(n, 3000.min(300_000 - o as usize), "o {o}");
            assert!(big[..n] == want[o as usize..o as usize + n], "o {o}");
        }
        // 칸 수(4)보다 많은 블록에 걸치는 읽기는 거절
        let mut huge = vec![0u8; HB * 5];
        assert_eq!(hd.read(c, 0, &mut huge), Poll::Ready(Err(status::BAD_REQUEST)));
        (300_000 / 512, pending)
    });
    // 기다린 읽기는 많아야 블록 수(74)만큼 — 섹터 수(585)보다 훨씬 적다
    assert!(pending <= 74, "기다린 읽기 {pending} / 전체 {hits}");
}

/// 블록 끝까지 읽혔으면 다음 블록이 (요청한 적 없이도) 저절로 캐시에 올라온다.
#[test]
fn hdcache_prefetches_next_block() {
    let ((a, b), _) = with_hd_service(pat(9, 20_000), |c| {
        let mut hd: HdCache<HB, 3> = HdCache::new("hd.img");
        let mut buf = [0u8; HB]; // 블록 0 전체
        spin(|| hd.read(c, 0, &mut buf)).0.unwrap();
        let mut n = 0u64;
        while !hd.cached(HB as u64) {
            hd.service(c);
            n += 1;
            assert!(n < 50_000_000);
            std::thread::yield_now();
        }
        // 파일 끝 블록(꽉 차지 않음)을 읽은 뒤에는 그 다음을 헛되이 읽지 않는다
        let mut tail = [0u8; 16];
        spin(|| hd.read(c, 19_990, &mut tail)).0.unwrap();
        for _ in 0..2000 {
            hd.service(c);
            std::thread::yield_now();
        }
        (hd.cached(HB as u64), hd.cached(5 * HB as u64))
    });
    assert!(a);
    assert!(!b, "20000 B 파일의 끝 블록 다음은 읽지 않는다");
}

#[test]
fn hdcache_write_through_and_stale_read() {
    let file = pat(5, 20_000);
    let mut want = file.clone();
    let (_, st) = with_hd_service(file.clone(), |c| {
        let mut hd: HdCache<HB, 3> = HdCache::new("hd.img");
        let mut b = [0u8; 512];
        // 블록 0 을 캐시에 올린 뒤 그 안을 덮어쓰면 바로 새것이 읽힌다
        let (r, _) = spin(|| hd.read(c, 0, &mut b));
        assert_eq!(r, Ok(512));
        let new = [0xA5u8; 512];
        assert_eq!(spin(|| hd.write(c, 1024, &new)).0, Ok(()));
        let (r, _) = spin(|| hd.read(c, 1024, &mut b));
        assert_eq!(r, Ok(512));
        assert!(b == new, "캐시에 반영");
        // 읽기를 걸어 둔 블록에 쓰기: 낡은 읽기 결과를 버리고 새것을 읽어야 한다
        assert!(matches!(hd.read(c, 3 * HB as u64, &mut b), Poll::Pending | Poll::Ready(Ok(_))));
        let new2 = [0x3Cu8; 512];
        assert_eq!(spin(|| hd.write(c, 3 * HB as u64 + 512, &new2)).0, Ok(()));
        let (r, _) = spin(|| hd.read(c, 3 * HB as u64 + 512, &mut b));
        assert_eq!(r, Ok(512));
        assert!(b == new2, "낡은 읽기를 쓰지 않음");
        // 한 블록을 넘는 쓰기는 거절
        assert_eq!(hd.write(c, HB as u64 - 100, &[0u8; 512]), Poll::Ready(Err(status::BAD_REQUEST)));
        // 파일 끝 밖 쓰기는 IO 코어가 거절 → 쓰기 오류 수 증가
        assert_eq!(spin(|| hd.write(c, 19_900, &[1u8; 512])).0, Ok(())); // 요청은 들어가고, 거절은 나중에 완료로 온다
        while hd.writes_pending() > 0 {
            hd.service(c);
            std::thread::yield_now();
        }
        assert_eq!((hd.write_errors, hd.last_write_status), (1, status::BAD_REQUEST));
    });
    want[1024..1536].fill(0xA5);
    want[3 * HB + 512..3 * HB + 1024].fill(0x3C);
    assert!(st.files[0].1 == want, "저장소에 쓴 것이 반영됨(다른 곳은 그대로)");
}

#[test]
fn hdcache_reports_failed_reads() {
    let (r, _) = with_hd_service(pat(1, 100), |c| {
        let mut hd: HdCache<HB, 2> = HdCache::new("missing.img");
        let mut b = [0u8; 16];
        spin(|| hd.read(c, 0, &mut b)).0
    });
    assert_eq!(r, Err(status::NOT_FOUND));
}

// ---- 폴더 목록 ----

use crate::dirent::{Kind, entries};

/// 가짜 저장소: 여러 항목을 조각으로 받아 모으기(자리가 작아 여러 번에 걸친다).
#[test]
fn list_pages_through_a_small_buffer() {
    let sh: Shared<48, 8> = Shared::new(); // 한 조각 48 바이트 = 항목 2~3개
    let (mut c, mut s) = sh.open().unwrap();
    let mut st = Mem::default();
    for i in 0..9 {
        st.files.push((format!("f{i}.rom"), vec![0u8; 10 + i]));
    }
    let mut out = [0u8; 48];
    let (mut skip, mut names, mut tag) = (0u32, Vec::<(String, u64)>::new(), 1u32);
    loop {
        c.list(tag, "", skip).unwrap();
        while s.step(&mut st) == Step::Did {}
        let d = c.poll(&mut out).unwrap();
        assert_eq!(d.status, status::OK);
        let (count, more, used) = d.list_info();
        assert!(count > 0, "조각마다 한 항목은 들어간다");
        let got: Vec<_> = entries(&out[..used]).collect();
        assert_eq!(got.len() as u32, count);
        names.extend(got.iter().map(|e| (e.name.to_string(), e.size)));
        skip += count;
        tag += 1;
        if !more {
            break;
        }
    }
    assert_eq!(names.len(), 9);
    assert_eq!(names[3], ("f3.rom".to_string(), 13));
}

/// 진짜 Volume(FAT16·exFAT 그림): 루트와 하위 폴더를 훑는다.
fn list_volume(img: &str) {
    let sh: Shared<4096, 8> = Shared::new();
    let (mut c_raw, mut s) = sh.open().unwrap();
    let mut c = StopGuard(&mut c_raw);
    let vol = Volume::mount(fixture(img)).unwrap();
    std::thread::scope(|sc| {
        let io = sc.spawn(move || {
            let mut vol = vol;
            s.serve(&mut vol, std::thread::yield_now);
        });
        let mut out = [0u8; 4096];
        let wait = |c: &mut Client<'_, 4096, 8>, out: &mut [u8]| loop {
            if let Some(d) = c.poll(out) {
                return d;
            }
            std::thread::yield_now();
        };
        c.list(1, "", 0).unwrap();
        let d = wait(&mut c, &mut out);
        assert_eq!(d.status, status::OK, "{img}");
        let (count, more, used) = d.list_info();
        assert!(!more && count >= 5, "{img}: 루트 항목 {count}");
        let root: Vec<_> = entries(&out[..used]).map(|e| (e.name.to_string(), e.kind, e.size)).collect();
        assert!(root.iter().any(|(n, k, s)| n == "README.TXT" && *k == Kind::File && *s == 10), "{img}: {root:?}");
        assert!(root.iter().any(|(n, k, _)| n == "ROMS" && *k == Kind::Dir), "{img}: {root:?}");
        assert!(root.iter().any(|(n, _, s)| n == "한글 파일.txt" && *s == 21), "{img}: {root:?}");
        c.list(2, "ROMS/KONAMI", 0).unwrap();
        let d = wait(&mut c, &mut out);
        assert_eq!(d.status, status::OK, "{img}");
        let (_, _, used) = d.list_info();
        let konami: Vec<_> = entries(&out[..used]).map(|e| (e.name.to_string(), e.size)).collect();
        assert!(konami.contains(&("GAME.ROM".to_string(), 300_000)), "{img}: {konami:?}");
        assert!(konami.contains(&("small.rom".to_string(), 700)), "{img}: {konami:?}");
        // 없는 폴더·파일을 폴더로
        c.list(3, "NOPE", 0).unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::NOT_FOUND, "{img}");
        c.list(4, "README.TXT", 0).unwrap();
        assert_eq!(wait(&mut c, &mut out).status, status::BAD_REQUEST, "{img}");
        c.stop().unwrap();
        io.join().unwrap();
    });
}

#[test]
fn list_volume_fat16() {
    list_volume("fat16.img");
}

#[test]
fn list_volume_exfat() {
    list_volume("exfat.img");
}

/// 마스터·슬레이브 캐시 둘이 같은 완료 큐를 한 곳에서 `poll` 해 나눠 쓴다: 꼬리표 비트로 갈라 각자 자기 파일을 읽고 쓰며 서로의 완료를 훔치지 않는다.
#[test]
fn hdcache_two_units_share_one_queue() {
    let (fa, fb) = (pat(1, 20_000), pat(77, 30_000));
    let (wa, wb) = (fa.clone(), fb.clone());
    let sh: Shared<HB, 8> = Shared::new();
    let (mut c, mut s) = sh.open().unwrap();
    let st = std::thread::scope(|sc| {
        let io = sc.spawn(move || {
            let mut st = Mem::default();
            st.files.push(("a.img".into(), fa));
            st.files.push(("b.img".into(), fb));
            s.serve(&mut st, std::thread::yield_now);
            st
        });
        {
            let mut g = StopGuard(&mut c);
            let c = &mut *g;
            let mut ha: HdCache<HB, 4> = HdCache::new("a.img");
            let mut hb: HdCache<HB, 4> = HdCache::new_unit("b.img", 1);
            ha.set_external_poll(true);
            hb.set_external_poll(true);
            // 한 곳에서 큐를 비워 꼬리표 비트로 가른다 (`usbmenu::pump` 와 같은 방식)
            let drain = |ha: &mut HdCache<HB, 4>, hb: &mut HdCache<HB, 4>, c: &mut Client<'_, HB, 8>| {
                while let Some(d) = c.poll(ha.scratch_mut()) {
                    assert!(HdCache::<HB, 4>::owns_tag(d.tag));
                    if HdCache::<HB, 4>::unit_of(d.tag) == 1 {
                        let data = *ha.scratch_mut();
                        hb.handle_data(&d, &data);
                    } else {
                        ha.handle(&d);
                    }
                }
            };
            let (mut ba, mut bb) = ([0u8; 512], [0u8; 512]);
            // 두 캐시가 같은 블록 번호·같은 꼬리표 번호를 쓰는 읽기를 번갈아 건다
            for off in [0u64, 512, 5000, 9000, 0] {
                let (mut da, mut db) = (None, None);
                let mut n = 0u32;
                while da.is_none() || db.is_none() {
                    drain(&mut ha, &mut hb, c);
                    if da.is_none()
                        && let Poll::Ready(r) = ha.read(c, off, &mut ba)
                    {
                        da = Some(r);
                    }
                    if db.is_none()
                        && let Poll::Ready(r) = hb.read(c, off, &mut bb)
                    {
                        db = Some(r);
                    }
                    n += 1;
                    assert!(n < 50_000_000, "응답이 안 옴");
                    std::thread::yield_now();
                }
                assert_eq!(da, Some(Ok(512)));
                assert_eq!(db, Some(Ok(512)));
                assert!(ba[..] == wa[off as usize..off as usize + 512], "마스터 off {off}");
                assert!(bb[..] == wb[off as usize..off as usize + 512], "슬레이브 off {off}");
            }
            // 슬레이브에만 쓴다 — 마스터 파일은 그대로, 쓴 것의 완료는 슬레이브가 센다
            let new = [0xC3u8; 512];
            let mut n = 0u32;
            while !matches!(hb.write(c, 1024, &new), Poll::Ready(Ok(()))) {
                drain(&mut ha, &mut hb, c);
                n += 1;
                assert!(n < 50_000_000);
                std::thread::yield_now();
            }
            while !hb.idle() || !ha.idle() {
                drain(&mut ha, &mut hb, c);
                n += 1;
                assert!(n < 50_000_000);
                std::thread::yield_now();
            }
            assert_eq!((ha.write_errors, hb.write_errors, ha.writes_pending(), hb.writes_pending()), (0, 0, 0, 0));
        }
        io.join().unwrap()
    });
    assert!(st.files[0].1 == wa, "마스터 파일이 바뀌었다");
    assert!(st.files[1].1[1024..1536] == [0xC3u8; 512] && st.files[1].1[..1024] == wb[..1024], "슬레이브 파일");
}

#[test]
fn changes_are_noted_per_folder() {
    let sh: &'static Shared<64, 8> = Box::leak(Box::new(Shared::new()));
    let (mut c, _srv) = sh.open().expect("처음");
    let at = c.change_count();
    assert!(!c.changed_since(at, dir_hash("Roms")));
    c.remove(1, "Roms/MSX2/a.rom").unwrap();
    assert!(c.changed_since(at, dir_hash("roms/msx2")), "대소문자 구분 없음");
    assert!(!c.changed_since(at, dir_hash("Roms")) && !c.changed_since(at, dir_hash("")));
    c.mkdir(2, "States").unwrap();
    assert!(c.changed_since(at, dir_hash("")));
    let at = c.change_count();
    c.commit(3, "SRAM/x.sav", 0).unwrap();
    assert!(c.changed_since(at, dir_hash("SRAM")) && c.changed_since(at, dir_hash("")), "없던 기록 폴더는 맨 위도");
    assert!(!c.changed_since(at, dir_hash("States")));
    // 읽기·목록은 바꾸지 않는다
    let at = c.change_count();
    c.list(4, "SRAM", 0).unwrap();
    c.ask_size(5, "SRAM/x.sav").unwrap();
    assert_eq!(c.change_count(), at);
    // 너무 많이 바뀌면 알 수 없음 = 바뀐 것으로
    for _ in 0..70 {
        let _ = c.mkdir(6, "a/b/c");
    }
    assert!(c.changed_since(at, dir_hash("Other")));
}

/// 작은 조각으로 나눠 받은 폴더 목록이 한 번에 받은 것과 같다 (FAT 은 앞 조각이 멈춘 자리에서 이어 읽음)
fn list_in_pieces(img: &str, files: usize) {
    let mut vol = Volume::mount(fixture(img)).unwrap();
    vol.create_dir("PIECES").unwrap();
    for i in 0..files {
        vol.save_atomic(&format!("PIECES/{i:03} a long file name for the list.rom"), &[1]).unwrap();
    }
    let mut all = |piece: usize| {
        let (mut names, mut skip, mut buf) = (Vec::new(), 0u32, vec![0u8; piece]);
        loop {
            let (count, used, more) = Store::list(&mut vol, "PIECES", skip, &mut buf).unwrap();
            names.extend(entries(&buf[..used]).map(|e| e.name.to_string()));
            skip += count;
            if !more {
                return names;
            }
            assert!(count > 0);
        }
    };
    let whole = all(32768);
    assert_eq!(whole.len(), files, "{img}");
    assert_eq!(all(300), whole, "{img}");
}

#[test]
fn list_pieces_fat16() {
    list_in_pieces("fat16.img", 120);
}

#[test]
fn list_pieces_exfat() {
    list_in_pieces("exfat.img", 12);
}
