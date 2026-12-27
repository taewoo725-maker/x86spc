//! LHA (.lzh·.lha) 읽기: 머리글 0·1·2 단계, 방법 lh0·lh1·lh4~lh7. C 판 `kernel/arcx.c` 와 lhasa 해독기를 보고 옮김.
//! PMArc(pm1·pm2)와 LArc(lzs·lz5)는 옮기지 않음.

use crate::zipx::{ZipError, ext_match, put_base_name};

struct Ent<'a> {
    dir: &'a [u8],
    name: &'a [u8],
    method: &'a [u8],
    data: &'a [u8],
    usize: usize,
    crc: u16,
}

impl Ent<'_> {
    /// 폴더 + 이름 (폴더 안의 0xFF 는 빗금)
    fn path(&self) -> impl Iterator<Item = u8> + '_ {
        let sep = self.dir.last().is_some_and(|&c| c != 0xFF && c != b'/').then_some(b'/');
        self.dir.iter().map(|&c| if c == 0xFF || c == b'\\' { b'/' } else { c }).chain(sep).chain(self.name.iter().map(|&c| if c == b'\\' { b'/' } else { c }))
    }
}

/// LHA 머리글로 시작하는가
pub fn is_lha(d: &[u8]) -> bool {
    d.len() >= 26 && d[2] == b'-' && d[6] == b'-' && d[3] == b'l' && d[20] <= 2
}

fn le16(d: &[u8], p: usize) -> Result<usize, ZipError> {
    d.get(p..p + 2).map(|s| usize::from(u16::from_le_bytes([s[0], s[1]]))).ok_or(ZipError::Bad)
}

fn le32(d: &[u8], p: usize) -> Result<usize, ZipError> {
    Ok(le16(d, p)? | le16(d, p + 2)? << 16)
}

/// `p` 의 항목과 다음 항목 자리. 묶음 끝이면 `None`
fn entry(d: &[u8], p: usize) -> Result<Option<(Ent<'_>, usize)>, ZipError> {
    if d.get(p).is_none_or(|&b| b == 0) {
        return Ok(None);
    }
    if p + 24 > d.len() || d[p + 2] != b'-' || d[p + 6] != b'-' {
        return Err(ZipError::Bad);
    }
    let slice = |a: usize, n: usize| d.get(a..a + n).ok_or(ZipError::Bad);
    let level = d[p + 20];
    let (mut packed, usize) = (le32(d, p + 7)?, le32(d, p + 11)?);
    let (mut dir, mut name): (&[u8], &[u8]) = (&[], &[]);
    let (data, crc_at);
    // 확장 머리글 하나: 1 = 파일 이름, 2 = 폴더
    let mut ext = |q: usize, es: usize| -> Result<(), ZipError> {
        match d[q + 2] {
            1 => name = slice(q + 3, es - 3)?,
            2 => dir = slice(q + 3, es - 3)?,
            _ => {}
        }
        Ok(())
    };
    match level {
        0 | 1 => {
            let hs = usize::from(d[p]);
            let nl = usize::from(d[p + 21]);
            if hs < 20 || p + 2 + hs > d.len() || 22 + nl + 2 > hs + 2 {
                return Err(ZipError::Bad);
            }
            let base = slice(p + 22, nl)?;
            crc_at = p + 22 + nl;
            let mut at = p + 2 + hs;
            let mut long = false;
            if level == 1 {
                if 22 + nl + 5 > hs + 2 {
                    return Err(ZipError::Bad);
                }
                let (mut q, mut sum) = (p + hs, 0);
                loop {
                    let es = le16(d, q)?;
                    if es == 0 {
                        break;
                    }
                    if es < 3 || q + es + 2 > d.len() {
                        return Err(ZipError::Bad);
                    }
                    long |= d[q + 2] == 1;
                    ext(q, es)?;
                    (sum, q) = (sum + es, q + es);
                }
                at = q + 2;
                packed = packed.checked_sub(sum).ok_or(ZipError::Bad)?;
            }
            if !long {
                name = base;
            }
            data = at;
        }
        2 => {
            let hs = le16(d, p)?;
            if hs < 26 || p + hs > d.len() {
                return Err(ZipError::Bad);
            }
            crc_at = p + 21;
            data = p + hs;
            let mut q = p + 24;
            while q + 2 <= p + hs {
                let es = le16(d, q)?;
                if es == 0 {
                    break;
                }
                if es < 3 || q + es > p + hs {
                    return Err(ZipError::Bad);
                }
                ext(q, es)?;
                q += es;
            }
        }
        _ => return Err(ZipError::Bad),
    }
    if data > d.len() || packed > d.len() - data {
        return Err(ZipError::Bad);
    }
    let e = Ent { dir, name, method: &d[p + 3..p + 6], data: &d[data..data + packed], usize, crc: le16(d, crc_at)? as u16 };
    Ok(Some((e, data + packed)))
}

/// 확장자가 맞는 파일을 이름순으로 `nth` 번째
pub fn extract_nth(d: &[u8], exts: &str, nth: i32, out: &mut [u8], name: &mut [u8]) -> Result<(usize, usize, usize), ZipError> {
    let mut pos = [0usize; 64];
    let (mut n, mut p) = (0, 0);
    let low = |e: &Ent<'_>, o: &Ent<'_>| e.path().map(|c| c.to_ascii_lowercase()).cmp(o.path().map(|c| c.to_ascii_lowercase()));
    while let Some((e, next)) = entry(d, p)? {
        if e.method != b"lhd" && ext_match(e.name, exts) && n < pos.len() {
            let mut k = n;
            while k > 0 {
                let Some((o, _)) = entry(d, pos[k - 1])? else { break };
                if low(&o, &e).is_le() {
                    break;
                }
                pos[k] = pos[k - 1];
                k -= 1;
            }
            pos[k] = p;
            n += 1;
        }
        p = next;
    }
    if n == 0 {
        return Err(ZipError::None);
    }
    let (e, _) = entry(d, pos[nth.rem_euclid(n as i32) as usize])?.ok_or(ZipError::Bad)?;
    let slash = e.name.iter().rposition(|&c| c == b'\\' || c == 0xFF).map_or(0, |i| i + 1);
    let nl = put_base_name(&e.name[slash..], name);
    let out = out.get_mut(..e.usize).ok_or(ZipError::Big)?;
    match e.method {
        b"lh0" => {
            if e.data.len() != out.len() {
                return Err(ZipError::Bad);
            }
            out.copy_from_slice(e.data);
        }
        b"lh1" => lh1(e.data, out),
        b"lh4" | b"lh5" => lh_new(e.data, out, 15, 4)?,
        b"lh6" => lh_new(e.data, out, 17, 5)?,
        b"lh7" => lh_new(e.data, out, 18, 5)?,
        _ => return Err(ZipError::Method),
    }
    if crc16(out) != e.crc {
        return Err(ZipError::Bad);
    }
    Ok((e.usize, nl, n))
}

fn crc16(d: &[u8]) -> u16 {
    d.iter().fold(0, |c, &b| (0..8).fold(c ^ u16::from(b), |c, _| if c & 1 != 0 { (c >> 1) ^ 0xA001 } else { c >> 1 }))
}

/// 위 비트부터 읽기 (끝을 넘으면 0)
struct Bits<'a> {
    src: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> u32 {
        let b = self.src.get(self.at / 8).map_or(0, |&b| u32::from(b >> (7 - self.at % 8)) & 1);
        self.at += 1;
        b
    }
    fn get(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |v, _| v << 1 | self.bit())
    }
}

/// 앞에서 `dist` 만큼 뒤의 것을 `n` 바이트 (파일 앞은 빈칸)
fn copy(out: &mut [u8], at: &mut usize, dist: usize, n: usize) {
    for _ in 0..n.min(out.len() - *at) {
        out[*at] = if dist <= *at { out[*at - dist] } else { b' ' };
        *at += 1;
    }
}

const NC: usize = 510;

/// 정규 허프만 (길이순 → 기호순)
struct Huff {
    count: [u16; 17],
    sym: [u16; NC],
    single: Option<u16>,
}

impl Huff {
    fn one(c: u32) -> Self {
        Self { count: [0; 17], sym: [0; NC], single: Some(c as u16) }
    }

    fn new(len: &[u8]) -> Result<Self, ZipError> {
        let mut h = Self { count: [0; 17], sym: [0; NC], single: None };
        for &l in len {
            *h.count.get_mut(usize::from(l)).ok_or(ZipError::Bad)? += 1;
        }
        let mut k = 0;
        for l in 1..=16 {
            for (s, _) in len.iter().enumerate().filter(|x| usize::from(*x.1) == l) {
                h.sym[k] = s as u16;
                k += 1;
            }
        }
        Ok(h)
    }

    fn decode(&self, b: &mut Bits<'_>) -> Result<usize, ZipError> {
        if let Some(c) = self.single {
            return Ok(usize::from(c));
        }
        let (mut code, mut first, mut index) = (0u32, 0u32, 0u32);
        for l in 1..=16 {
            code |= b.bit();
            let n = u32::from(self.count[l]);
            if code.wrapping_sub(first) < n {
                return Ok(usize::from(self.sym[(index + code - first) as usize]));
            }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        Err(ZipError::Bad)
    }
}

fn read_pt(b: &mut Bits<'_>, nn: usize, nbit: u32, special: usize) -> Result<Huff, ZipError> {
    let n = b.get(nbit) as usize;
    if n == 0 {
        return Ok(Huff::one(b.get(nbit)));
    }
    if n > nn {
        return Err(ZipError::Bad);
    }
    let mut len = [0u8; 32];
    let mut i = 0;
    while i < n {
        let mut c = b.get(3);
        if c == 7 {
            while c <= 16 && b.bit() != 0 {
                c += 1;
            }
        }
        if c > 16 {
            return Err(ZipError::Bad);
        }
        len[i] = c as u8;
        i += 1;
        if i == special {
            i += b.get(2) as usize;
        }
    }
    Huff::new(&len[..nn])
}

fn read_c(b: &mut Bits<'_>, pt: &Huff) -> Result<Huff, ZipError> {
    let n = b.get(9) as usize;
    if n == 0 {
        return Ok(Huff::one(b.get(9)));
    }
    if n > NC {
        return Err(ZipError::Bad);
    }
    let mut len = [0u8; NC];
    let mut i = 0;
    while i < n {
        let c = pt.decode(b)?;
        match c {
            0 => i += 1,
            1 => i += b.get(4) as usize + 3,
            2 => i += b.get(9) as usize + 20,
            _ => {
                *len.get_mut(i).ok_or(ZipError::Bad)? = (c - 2) as u8;
                i += 1;
            }
        }
    }
    Huff::new(&len)
}

/// lh4~lh7: LZ77 + 묶음마다 새 허프만 표
fn lh_new(src: &[u8], out: &mut [u8], np: usize, pbit: u32) -> Result<(), ZipError> {
    let mut b = Bits { src, at: 0 };
    let (mut at, mut left) = (0, 0);
    let (mut c, mut p) = (Huff::one(0), Huff::one(0));
    while at < out.len() {
        if left == 0 {
            left = b.get(16);
            if left == 0 {
                return Err(ZipError::Bad);
            }
            let pt = read_pt(&mut b, 19, 5, 3)?;
            c = read_c(&mut b, &pt)?;
            p = read_pt(&mut b, np, pbit, usize::MAX)?;
        }
        left -= 1;
        let s = c.decode(&mut b)?;
        if s <= 255 {
            out[at] = s as u8;
            at += 1;
        } else {
            let mut d = p.decode(&mut b)?;
            if d != 0 {
                d = (1 << (d - 1)) + b.get(d as u32 - 1) as usize;
            }
            copy(out, &mut at, d + 1, s - 253);
        }
    }
    Ok(())
}

const N_CHAR: usize = 314;
const T: usize = N_CHAR * 2 - 1;
const R: usize = T - 1;

/// lh1 (LHarc, 적응 허프만 — 奥村·吉崎의 LZHUF)
struct Adaptive {
    freq: [u16; T + 1],
    prnt: [u16; T + N_CHAR],
    son: [u16; T],
}

impl Adaptive {
    fn new() -> Self {
        let mut a = Self { freq: [0; T + 1], prnt: [0; T + N_CHAR], son: [0; T] };
        for i in 0..N_CHAR {
            (a.freq[i], a.son[i], a.prnt[i + T]) = (1, (i + T) as u16, i as u16);
        }
        let (mut i, mut j) = (0, N_CHAR);
        while j <= R {
            (a.freq[j], a.son[j]) = (a.freq[i] + a.freq[i + 1], i as u16);
            (a.prnt[i], a.prnt[i + 1]) = (j as u16, j as u16);
            (i, j) = (i + 2, j + 1);
        }
        a.freq[T] = 0xFFFF;
        a
    }

    /// 빈도를 반으로 줄이고 나무를 다시 만듦
    fn rebuild(&mut self) {
        let mut j = 0;
        for i in 0..T {
            if usize::from(self.son[i]) >= T {
                (self.freq[j], self.son[j]) = (self.freq[i].div_ceil(2), self.son[i]);
                j += 1;
            }
        }
        let (mut i, mut j) = (0, N_CHAR);
        while j < T {
            let f = self.freq[i] + self.freq[i + 1];
            let mut k = j;
            while f < self.freq[k - 1] {
                k -= 1;
            }
            self.freq.copy_within(k..j, k + 1);
            self.freq[k] = f;
            self.son.copy_within(k..j, k + 1);
            self.son[k] = i as u16;
            (i, j) = (i + 2, j + 1);
        }
        for i in 0..T {
            let k = usize::from(self.son[i]);
            self.prnt[k] = i as u16;
            if k < T {
                self.prnt[k + 1] = i as u16;
            }
        }
    }

    fn update(&mut self, c: usize) {
        if self.freq[R] == 0x8000 {
            self.rebuild();
        }
        let mut c = usize::from(self.prnt[c + T]);
        loop {
            self.freq[c] += 1;
            let k = self.freq[c];
            let mut l = c + 1;
            if k > self.freq[l] {
                while k > self.freq[l + 1] {
                    l += 1;
                }
                self.freq[c] = self.freq[l];
                self.freq[l] = k;
                let i = usize::from(self.son[c]);
                self.prnt[i] = l as u16;
                if i < T {
                    self.prnt[i + 1] = l as u16;
                }
                let j = usize::from(self.son[l]);
                self.son[l] = i as u16;
                self.prnt[j] = c as u16;
                if j < T {
                    self.prnt[j + 1] = c as u16;
                }
                self.son[c] = j as u16;
                c = l;
            }
            c = usize::from(self.prnt[c]);
            if c == 0 {
                break;
            }
        }
    }
}

fn lh1(src: &[u8], out: &mut [u8]) {
    let mut b = Bits { src, at: 0 };
    let mut a = Adaptive::new();
    let mut at = 0;
    while at < out.len() {
        let mut c = usize::from(a.son[R]);
        while c < T {
            c = usize::from(a.son[c + b.bit() as usize]);
        }
        let c = c - T;
        a.update(c);
        if c < 256 {
            out[at] = c as u8;
            at += 1;
            continue;
        }
        // 거리 위 6비트는 고정 허프만 (길이 3~8)
        let i = b.get(8) as usize;
        let (code, len) = match i {
            0..32 => (0, 3),
            32..80 => (1 + (i - 32) / 16, 4),
            80..144 => (4 + (i - 80) / 8, 5),
            144..192 => (12 + (i - 144) / 4, 6),
            192..240 => (24 + (i - 192) / 2, 7),
            _ => (48 + i - 240, 8),
        };
        let low = (i << (len - 2)) | b.get(len - 2) as usize;
        copy(out, &mut at, ((code << 6) | (low & 0x3F)) + 1, c - 253);
    }
}
