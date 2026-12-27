//! 7z 읽기: 머리글 압축·솔리드, 묶음(folder) 하나에 해독기 하나 — Copy · LZMA · LZMA2. C 판 `kernel/arcx.c` 를 옮김.
//! BCJ 같은 필터·여러 해독기·암호는 [`ZipError::Method`]. 묶음 ≤ 64, 파일 ≤ 512.

use crate::zipx::{ZipError, ext_match, put_base_name};
use crate::{Work, lzma};

const FOLDERS: usize = 64;
const STREAMS: usize = 512;

pub const MAGIC: &[u8] = b"7z\xBC\xAF\x27\x1C";

#[derive(Clone, Copy)]
struct Folder {
    /// 0 = Copy, 1 = LZMA, 2 = LZMA2, 3 = 모름
    method: u8,
    props: [u8; 5],
    nout: usize,
    npack: usize,
    pack_at: usize,
    pack_len: usize,
    size: usize,
    crc: Option<u32>,
}

#[derive(Clone, Copy)]
struct Stream {
    folder: u8,
    off: usize,
    size: usize,
    crc: Option<u32>,
}

struct Info {
    f: [Folder; FOLDERS],
    nf: usize,
    s: [Stream; STREAMS],
    ns: usize,
}

fn crc32(d: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        *t = (0..8).fold(i as u32, |c, _| if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 });
    }
    !d.iter().fold(!0u32, |c, &b| table[usize::from(c as u8 ^ b)] ^ (c >> 8))
}

struct Rd<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Rd<'a> {
    fn u8(&mut self) -> Result<u8, ZipError> {
        let b = *self.d.get(self.p).ok_or(ZipError::Bad)?;
        self.p += 1;
        Ok(b)
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], ZipError> {
        let s = self.d.get(self.p..self.p.checked_add(n).ok_or(ZipError::Bad)?).ok_or(ZipError::Bad)?;
        self.p += n;
        Ok(s)
    }
    /// 7z 수: 첫 바이트 앞쪽 1 의 개수 = 뒤따르는 바이트 수
    fn num(&mut self) -> Result<usize, ZipError> {
        let first = self.u8()?;
        let (mut v, mut mask) = (0u64, 0x80u8);
        for i in 0..8 {
            if first & mask == 0 {
                v |= u64::from(first & (mask - 1)) << (8 * i);
                break;
            }
            v |= u64::from(self.u8()?) << (8 * i);
            mask >>= 1;
        }
        usize::try_from(v).map_err(|_| ZipError::Bad)
    }
    /// 최대 `max` 인 수
    fn upto(&mut self, max: usize) -> Result<usize, ZipError> {
        let v = self.num()?;
        if v > max { Err(ZipError::Big) } else { Ok(v) }
    }
    /// CRC 목록: `n` 개 중 있는 것만 `set(i, crc)`
    fn digests(&mut self, n: usize, mut set: impl FnMut(usize, u32)) -> Result<(), ZipError> {
        let bits = if self.u8()? != 0 { None } else { Some(self.take(n.div_ceil(8))?) };
        for i in 0..n {
            if bits.is_none_or(|b| bit(b, i)) {
                let c = self.take(4)?;
                set(i, u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
            }
        }
        Ok(())
    }
}

fn bit(v: &[u8], i: usize) -> bool {
    v.get(i / 8).is_some_and(|b| b & (0x80 >> (i % 8)) != 0)
}

impl Info {
    fn new() -> Self {
        let f = Folder { method: 3, props: [0; 5], nout: 0, npack: 0, pack_at: 0, pack_len: 0, size: 0, crc: None };
        Self { f: [f; FOLDERS], nf: 0, s: [Stream { folder: 0, off: 0, size: 0, crc: None }; STREAMS], ns: 0 }
    }

    fn folder(r: &mut Rd<'_>) -> Result<Folder, ZipError> {
        let mut f = Info::new().f[0];
        let nc = r.upto(8)?;
        let (mut tin, mut tout) = (0, 0);
        let (mut id0, mut complex, mut props): (u64, bool, &[u8]) = (0, false, &[]);
        for c in 0..nc {
            let flags = r.u8()?;
            let id = r.take(usize::from(flags & 15))?.iter().fold(0u64, |v, &b| v << 8 | u64::from(b));
            let (nin, nout) = if flags & 0x10 != 0 { (r.upto(64)?, r.upto(64)?) } else { (1, 1) };
            let pr = if flags & 0x20 != 0 {
                let n = r.num()?;
                r.take(n)?
            } else {
                &[]
            };
            if c == 0 {
                (id0, complex, props) = (id, flags & 0x10 != 0, pr);
            }
            (tin, tout) = (tin + nin, tout + nout);
        }
        if nc == 0 || tout == 0 || tout > 64 || tin > 64 || tin < tout - 1 {
            return Err(ZipError::Bad);
        }
        for _ in 0..(tout - 1) * 2 {
            r.num()?;
        }
        f.npack = tin - (tout - 1);
        if f.npack > 1 {
            for _ in 0..f.npack {
                r.num()?;
            }
        }
        f.nout = tout;
        if nc == 1 && !complex {
            f.method = match (id0, props.len()) {
                (0, _) => 0,
                (0x03_0101, 5) => 1,
                (0x21, 1) => 2,
                _ => 3,
            };
            f.props[..props.len().min(5)].copy_from_slice(&props[..props.len().min(5)]);
        }
        Ok(f)
    }

    fn read(&mut self, r: &mut Rd<'_>) -> Result<(), ZipError> {
        let (mut packpos, mut npack, mut have_sub) = (0, 0, false);
        let mut packs = [0usize; FOLDERS];
        loop {
            match r.u8()? {
                0 => break,
                0x06 => {
                    packpos = r.num()?;
                    npack = r.upto(FOLDERS)?;
                    loop {
                        match r.u8()? {
                            0 => break,
                            0x09 => {
                                for p in &mut packs[..npack] {
                                    *p = r.num()?;
                                }
                            }
                            0x0A => r.digests(npack, |_, _| {})?,
                            _ => return Err(ZipError::Bad),
                        }
                    }
                }
                0x07 => {
                    if r.u8()? != 0x0B {
                        return Err(ZipError::Bad);
                    }
                    self.nf = r.upto(FOLDERS)?;
                    if r.u8()? != 0 {
                        return Err(ZipError::Method);
                    }
                    for f in &mut self.f[..self.nf] {
                        *f = Self::folder(r)?;
                    }
                    loop {
                        match r.u8()? {
                            0 => break,
                            0x0C => {
                                for f in &mut self.f[..self.nf] {
                                    for _ in 0..f.nout {
                                        f.size = r.num()?;
                                    }
                                }
                            }
                            0x0A => {
                                let f = &mut self.f;
                                r.digests(self.nf, |i, c| f[i].crc = Some(c))?;
                            }
                            _ => return Err(ZipError::Bad),
                        }
                    }
                }
                0x08 => {
                    have_sub = true;
                    self.substreams(r)?;
                }
                _ => return Err(ZipError::Bad),
            }
        }
        if !have_sub {
            self.ns = self.nf;
            for (i, (s, f)) in self.s.iter_mut().zip(&self.f[..self.nf]).enumerate() {
                *s = Stream { folder: i as u8, off: 0, size: f.size, crc: f.crc };
            }
        }
        // 묶음마다 압축 조각의 자리
        let (mut at, mut pi) = (32usize.saturating_add(packpos), 0);
        for f in &mut self.f[..self.nf] {
            if f.npack != 1 || pi >= npack {
                f.method = 3;
                pi += f.npack;
                continue;
            }
            (f.pack_at, f.pack_len) = (at, packs[pi]);
            at = at.saturating_add(packs[pi]);
            pi += 1;
        }
        Ok(())
    }

    fn substreams(&mut self, r: &mut Rd<'_>) -> Result<(), ZipError> {
        let mut count = [1usize; FOLDERS];
        let mut t = r.u8()?;
        if t == 0x0D {
            for c in &mut count[..self.nf] {
                *c = r.upto(STREAMS)?;
            }
            t = r.u8()?;
        }
        self.ns = 0;
        for (i, &n) in count[..self.nf].iter().enumerate() {
            let total = self.f[i].size;
            let mut off = 0usize;
            for j in 0..n {
                let size = if j + 1 < n {
                    if t != 0x09 {
                        return Err(ZipError::Bad);
                    }
                    r.num()?
                } else {
                    total.checked_sub(off).ok_or(ZipError::Bad)?
                };
                let crc = if n == 1 { self.f[i].crc } else { None };
                *self.s.get_mut(self.ns).ok_or(ZipError::Big)? = Stream { folder: i as u8, off, size, crc };
                off = off.checked_add(size).filter(|&v| v <= total).ok_or(ZipError::Bad)?;
                self.ns += 1;
            }
        }
        if t == 0x09 {
            t = r.u8()?;
        }
        if t == 0x0A {
            // 아직 모르는 CRC 만 순서대로 적혀 있음
            let need = self.s[..self.ns].iter().filter(|s| s.crc.is_none()).count();
            let mut got = [None; STREAMS];
            r.digests(need, |i, c| got[i] = Some(c))?;
            for (s, c) in self.s[..self.ns].iter_mut().filter(|s| s.crc.is_none()).zip(got) {
                s.crc = c;
            }
            t = r.u8()?;
        }
        if t != 0 { Err(ZipError::Bad) } else { Ok(()) }
    }

    /// 묶음 `i` 를 `w.buf` 앞에 풂
    fn unpack(&self, i: usize, a: &[u8], w: &mut Work<'_>) -> Result<usize, ZipError> {
        let f = self.f[..self.nf].get(i).ok_or(ZipError::Bad)?;
        if f.method == 3 {
            return Err(ZipError::Method);
        }
        let out = w.buf.get_mut(..f.size).ok_or(ZipError::Big)?;
        let src = a.get(f.pack_at..f.pack_at.saturating_add(f.pack_len)).ok_or(ZipError::Bad)?;
        match f.method {
            0 => {
                if src.len() != out.len() {
                    return Err(ZipError::Bad);
                }
                out.copy_from_slice(src);
            }
            1 => lzma::lzma(src, &f.props, out, w.probs).ok_or(ZipError::Bad)?,
            _ => lzma::lzma2(src, out, w.probs).ok_or(ZipError::Bad)?,
        }
        if f.crc.is_some_and(|c| crc32(out) != c) {
            return Err(ZipError::Bad);
        }
        Ok(f.size)
    }
}

/// 고른 파일: 이름(UTF-16LE)의 자리와 내용의 자리
#[derive(Clone, Copy, Default)]
struct Cand {
    name_at: usize,
    name_len: usize,
    stream: usize,
}

fn units(d: &[u8], c: Cand) -> impl Iterator<Item = u16> + '_ {
    d[c.name_at..c.name_at + c.name_len].as_chunks::<2>().0.iter().map(|u| u16::from_le_bytes(*u))
}

/// UTF-16 → UTF-8. `out` 에 들어가는 만큼
fn utf8(u: impl Iterator<Item = u16>, out: &mut [u8]) -> usize {
    let mut n = 0;
    for c in char::decode_utf16(u).map(|c| c.unwrap_or('?')) {
        if n + c.len_utf8() > out.len() {
            break;
        }
        n += c.encode_utf8(&mut out[n..]).len();
    }
    n
}

/// 파일 목록(`h` = 머리글)에서 확장자가 맞는 것을 이름순으로 골라 `nth` 번째. (후보, 개수, 이름 길이)
fn pick(h: &[u8], at: usize, info: &mut Info, exts: &str, nth: i32, name: &mut [u8]) -> Result<(Stream, usize, usize), ZipError> {
    let mut r = Rd { d: h, p: at };
    let mut cand = [Cand::default(); 64];
    let mut n = 0;
    loop {
        match r.u8()? {
            0 => break,
            0x02 => {
                while r.u8()? != 0 {
                    let k = r.num()?;
                    r.take(k)?;
                }
            }
            0x04 => info.read(&mut r)?,
            0x05 => {
                let nfiles = r.upto(STREAMS * 2)?;
                let mut empty: &[u8] = &[];
                let mut names = 0..0;
                loop {
                    let t = r.u8()?;
                    if t == 0 {
                        break;
                    }
                    let len = r.num()?;
                    let start = r.p;
                    let body = r.take(len)?;
                    match t {
                        0x0E => empty = body,
                        0x11 => {
                            if body.first() != Some(&0) {
                                return Err(ZipError::Method);
                            }
                            names = start + 1..start + len;
                        }
                        _ => {}
                    }
                }
                let (mut p, mut stream) = (names.start, 0);
                for i in 0..nfiles {
                    let begin = p;
                    loop {
                        if p + 2 > names.end {
                            return Err(ZipError::Bad);
                        }
                        p += 2;
                        if h[p - 2..p] == [0, 0] {
                            break;
                        }
                    }
                    // 내용이 없는 것(폴더·빈 파일)은 건너뜀
                    if bit(empty, i) {
                        continue;
                    }
                    let c = Cand { name_at: begin, name_len: p - 2 - begin, stream };
                    stream += 1;
                    let mut tail = [0u8; 256];
                    let skip = units(h, c).count().saturating_sub(64);
                    let tl = utf8(units(h, c).skip(skip), &mut tail);
                    if !ext_match(&tail[..tl], exts) || n >= cand.len() {
                        continue;
                    }
                    let low = |c: Cand| units(h, c).map(|u| if u < 128 { u16::from((u as u8).to_ascii_lowercase()) } else { u });
                    let mut k = n;
                    while k > 0 && low(cand[k - 1]).gt(low(c)) {
                        cand[k] = cand[k - 1];
                        k -= 1;
                    }
                    cand[k] = c;
                    n += 1;
                }
            }
            _ => return Err(ZipError::Bad),
        }
    }
    if n == 0 {
        return Err(ZipError::None);
    }
    let c = cand[nth.rem_euclid(n as i32) as usize];
    let s = *info.s[..info.ns].get(c.stream).ok_or(ZipError::Bad)?;
    // 폴더를 뺀 끝 이름
    let slash = units(h, c).enumerate().filter(|(_, u)| *u == u16::from(b'/') || *u == u16::from(b'\\')).last().map_or(0, |(i, _)| i + 1);
    let mut full = [0u8; 256];
    let fl = utf8(units(h, c).skip(slash), &mut full);
    Ok((s, n, put_base_name(&full[..fl], name)))
}

pub fn extract_nth(a: &[u8], exts: &str, nth: i32, out: &mut [u8], name: &mut [u8], w: &mut Work<'_>) -> Result<(usize, usize, usize), ZipError> {
    if a.len() < 32 || !a.starts_with(MAGIC) {
        return Err(ZipError::Bad);
    }
    let le64 = |p: usize| usize::try_from(u64::from_le_bytes(core::array::from_fn(|i| a[p + i]))).map_err(|_| ZipError::Bad);
    let le32 = |p: usize| u32::from_le_bytes(core::array::from_fn(|i| a[p + i]));
    if crc32(&a[12..32]) != le32(8) {
        return Err(ZipError::Bad);
    }
    let (off, len) = (le64(12)?.saturating_add(32), le64(20)?);
    if len == 0 {
        return Err(ZipError::None);
    }
    let head = a.get(off..off.saturating_add(len)).ok_or(ZipError::Bad)?;
    if crc32(head) != le32(28) {
        return Err(ZipError::Bad);
    }
    let mut info = Info::new();
    let (s, n, nl) = match head.first() {
        Some(0x01) => pick(head, 1, &mut info, exts, nth, name)?,
        // 머리글이 압축되어 있음: 작업 자리에 풀어서 읽음
        Some(0x17) => {
            info.read(&mut Rd { d: head, p: 1 })?;
            let hl = info.unpack(0, a, w)?;
            let h = &w.buf[..hl];
            if h.first() != Some(&0x01) {
                return Err(ZipError::Bad);
            }
            info = Info::new();
            pick(h, 1, &mut info, exts, nth, name)?
        }
        _ => return Err(ZipError::Bad),
    };
    let dst = out.get_mut(..s.size).ok_or(ZipError::Big)?;
    let total = info.unpack(usize::from(s.folder), a, w)?;
    let src = w.buf[..total].get(s.off..s.off + s.size).ok_or(ZipError::Bad)?;
    if s.crc.is_some_and(|c| crc32(src) != c) {
        return Err(ZipError::Bad);
    }
    dst.copy_from_slice(src);
    Ok((s.size, nl, n))
}
