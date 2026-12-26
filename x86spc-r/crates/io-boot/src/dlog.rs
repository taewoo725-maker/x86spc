// made in Kim.T.W.
//! 시험판 기록 (IO 코어에서 만든 USB 줄을 메인이 가져가 껍데기 기록에 쓴다)

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicUsize, Ordering};
const N: usize = 16384;
struct Ring {
    b: UnsafeCell<[u8; N]>,
    head: AtomicUsize,
    tail: AtomicUsize,
}
// SAFETY: 한 코어가 쓰고(head) 한 코어가 읽는다(tail). 칸은 head·tail 이 가른다.
unsafe impl Sync for Ring {}
static R: Ring = Ring { b: UnsafeCell::new([0; N]), head: AtomicUsize::new(0), tail: AtomicUsize::new(0) };

struct Line {
    b: [u8; 110],
    n: usize,
}
impl core::fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for &c in s.as_bytes() {
            if self.n < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
        Ok(())
    }
}

/// 한 줄을 쌓는다(가득이면 버림). 쓰는 코어는 하나만이어야 한다 — IO 코어.
pub fn push(a: core::fmt::Arguments<'_>) {
    use core::fmt::Write;
    let mut l = Line { b: [0; 110], n: 0 };
    let _ = l.write_fmt(a);
    let (h, t) = (R.head.load(Ordering::Relaxed), R.tail.load(Ordering::Acquire));
    if N - (h.wrapping_sub(t)) < l.n + 1 {
        return;
    }
    // SAFETY: 위에서 확인한 빈 칸 안(아직 읽는 쪽이 안 보는 곳).
    let buf = unsafe { &mut *R.b.get() };
    buf[h % N] = l.n as u8;
    for i in 0..l.n {
        buf[(h + 1 + i) % N] = l.b[i];
    }
    R.head.store(h.wrapping_add(l.n + 1), Ordering::Release);
}

/// 쌓인 줄을 하나 꺼낸다
pub fn pop(f: &mut dyn FnMut(&str)) -> bool {
    let (h, t) = (R.head.load(Ordering::Acquire), R.tail.load(Ordering::Relaxed));
    if h == t {
        return false;
    }
    // SAFETY: t..h 는 쓰는 쪽이 다 쓴 칸이다.
    let buf = unsafe { &*R.b.get() };
    let n = usize::from(buf[t % N]);
    let mut tmp = [0u8; 110];
    for i in 0..n {
        tmp[i] = buf[(t + 1 + i) % N];
    }
    R.tail.store(t.wrapping_add(n + 1), Ordering::Release);
    f(core::str::from_utf8(&tmp[..n]).unwrap_or("?"));
    true
}
