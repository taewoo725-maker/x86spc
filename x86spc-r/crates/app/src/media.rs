//! 테이프·디스크 넣고 빼기, 파일 고르기 목록, 디스크에 쓴 내용 저장.

use hal::BspToken;
use crate::machine::{Kind as Sys, Machine};

use crate::bootlog::serial;
use crate::settings::Recent;
use crate::usbfs::Fs;

const TAPE_CAP: usize = 4 << 20;
const DISK_CAP: usize = 2 << 20;
/// 압축 파일·WAV 를 읽어 두는 곳 (WAV 는 크다: 44.1 kHz 16비트 모노 약 12 분)
const ZIP_CAP: usize = 64 << 20;
/// 7z 솔리드 묶음을 푸는 곳 (C 판 SZ_OUT_MAX)
const SOLID_CAP: usize = 16 << 20;
const REC_CAP: usize = 512 << 10;
const CAS_HEAD: &[u8; 16] = b"SPC-1000.CASfmt ";
/// 하드디스크 이미지 최대 크기 (처음 넣을 때 잡음)
const HD_CAP: usize = 64 << 20;
const HD_HOME: &str = "Storage Device\\HARDDISK";
/// ROM 카드 최대 크기 (C 판 `CART_MAX`, 처음 꽂을 때 잡음)
const CART_CAP: usize = 4 << 20;
const CART_HOME: &str = "Storage Device\\ROMS";
/// 기본 폴더 (마지막에 고른 폴더가 없을 때)
const TAPE_HOME: &str = "Storage Device\\CAS";
const DISK_HOME: &str = "Storage Device\\DISK";
const MAX_ENTRIES: usize = 512;
const NAMES: usize = 32 * 1024;
const PATH: usize = 256;
/// 마지막 쓰기 뒤 이만큼 조용하면 USB 에 저장 (프레임)
const SAVE_AFTER: u32 = 120;
/// USB 저장에 실패하면 이만큼 뒤에 다시 (프레임, 약 30 초 — 실패 한 번이 몇 초 멈출 수 있어 자주 하지 않음)
pub const RETRY: u32 = 1800;
/// 저장 실패 알림
pub const FAILED: &str = "저장 실패 - 나중에 다시 시도합니다";
const HELD: &str = "저장 실패! 한 번 더 하면 버립니다";
const TWIN: &str = "같은 디스크라 쓰기 보호로 넣음";
/// [`Media::keep`] 의 비트 (0·1 = 드라이브)
const K_TAPE: u8 = 4;
const K_HARD: u8 = 8;
const K_SWITCH: u8 = 16;
pub const K_QUIT: u8 = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Tape,
    Disk(usize),
    /// X1 turbo 의 하드디스크
    Hard,
    /// X1 turbo 의 ROM 카드
    Cart,
}

impl Kind {
    fn wants(self, name: &str) -> bool {
        let ext: &[&str] = match self {
            Self::Tape => &[".cas", ".tap", ".wav", ".zip", ".7z", ".lzh", ".lha"],
            Self::Disk(_) => &[".dsk", ".d88", ".2d", ".zip", ".7z", ".lzh", ".lha"],
            Self::Hard => &[".hdd", ".hdf", ".img", ".vhd", ".dat"],
            Self::Cart => &[".rom", ".bin"],
        };
        ext.iter().any(|e| ends_with(name, e))
    }
}

fn ends_with(name: &str, ext: &str) -> bool {
    name.len() > ext.len() && name.as_bytes()[name.len() - ext.len()..].eq_ignore_ascii_case(ext.as_bytes())
}

/// 안을 들여다보는 압축 파일
fn is_archive(name: &str) -> bool {
    [".zip", ".7z", ".lzh", ".lha"].iter().any(|e| ends_with(name, e))
}

#[derive(Clone, Copy)]
struct Path {
    b: [u8; PATH],
    n: usize,
}

impl Path {
    const EMPTY: Self = Self { b: [0; PATH], n: 0 };
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
    /// `dir\name` (dir 가 비면 name)
    fn join(dir: &str, name: &str) -> Option<Self> {
        let mut p = Self::EMPTY;
        let parts: [&str; 3] = if dir.is_empty() { [name, "", ""] } else { [dir, "\\", name] };
        for s in parts {
            p.b.get_mut(p.n..p.n + s.len())?.copy_from_slice(s.as_bytes());
            p.n += s.len();
        }
        Some(p)
    }
    fn name(&self) -> &str {
        let s = self.as_str();
        s.rsplit('\\').next().unwrap_or(s)
    }
    fn parent(&self) -> Self {
        let mut p = *self;
        p.n = self.as_str().rfind('\\').unwrap_or(0);
        p
    }
}

#[derive(Clone, Copy)]
struct Item {
    at: u32,
    len: u16,
    dir: bool,
    size: u64,
}

pub struct Media {
    /// SPC 의 SAVE 를 모으는 곳 (.cas 머리 16바이트 포함), 모은 길이, 모터가 선 뒤 지난 프레임
    rec: &'static mut [u8],
    rec_n: usize,
    rec_quiet: u32,
    /// X1: 저장 중인 새 테이프 파일 (빈 것 = 없음), 아직 안 쓴 변경
    new_tape: Path,
    new_dirty: bool,
    /// 하드디스크 이미지 영역 (처음 넣을 때 잡아 계속 씀)
    hd: Option<&'static mut [u8]>,
    /// 들어 있는 하드디스크 파일 (빈 것 = 없음)
    hd_path: Path,
    /// 저장 안 한 범위 (처음, 끝) 바이트, 마지막 쓰기 뒤 지난 프레임
    hd_span: (usize, usize),
    hd_quiet: u32,
    /// 본체 스위치 (설정에 저장)
    pub board: ui::Board,
    /// ROM 카드 영역 (처음 꽂을 때 잡아 계속 씀), 꽂혀 있음, 방금 골라 꽂음
    cart: Option<&'static mut [u8]>,
    cart_in: bool,
    cart_new: bool,
    /// 마지막에 꽂은 ROM 카드 파일 (설정에 저장, turbo 를 켤 때 다시 꽂음. 빼면 비움)
    pub cart_dir: crate::settings::Text,
    tape: &'static mut [u8],
    tape_len: usize,
    tape_name: Path,
    disk: [&'static mut [u8]; 2],
    disk_path: [Path; 2],
    disk_d88: [bool; 2],
    /// 쓰면 파일에 되쓸 수 있는 디스크
    disk_save: [bool; 2],
    /// 지금 들어 있는 것의 이름 (zip 이면 안의 파일)
    tape_label: ui::Txt<64>,
    disk_label: [ui::Txt<64>; 2],
    /// zip 안의 몇째 / 모두 몇 개 (zip 이 아니면 (0, 1))
    disk_set: [(u8, u8); 2],
    zip: &'static mut [u8],
    solid: &'static mut [u8],
    probs: &'static mut [u16],
    pub tape_recent: Recent,
    pub disk_recent: Recent,
    /// 저장 안 한 쓰기가 있음, 마지막 쓰기 뒤 지난 프레임
    pending: [bool; 2],
    quiet: [u32; 2],
    /// 저장에 실패한 뒤 다시 하기까지 남은 프레임 (드라이브·테이프·하드)
    wait: [u32; 2],
    tape_wait: u32,
    hd_wait: u32,
    /// "저장 못 해서 안 뺐다"고 이미 알린 것 (한 번 더 하면 버림)
    told: u8,
    /// 화면에 잠깐 띄울 알림 (부르는 쪽이 가져감)
    pub alert: Option<&'static str>,
    folder: Path,
    /// 테이프·디스크를 마지막에 고른 폴더 (설정에 저장)
    pub tape_dir: crate::settings::Text,
    pub disk_dir: crate::settings::Text,
    /// 마지막에 넣은 하드디스크 파일 (설정에 저장, turbo 를 켤 때 다시 넣음. 빼면 비움)
    pub hd_dir: crate::settings::Text,
    /// 메뉴에 보일 화면 설정·녹음 중 (설정에 저장하는 것은 `video`)
    pub video: ui::VideoPrefs,
    pub recording: bool,
    items: [Item; MAX_ENTRIES],
    order: [u16; MAX_ENTRIES],
    n: usize,
    names: &'static mut [u8],
}

impl Media {
    pub fn new(t: &BspToken) -> Option<&'static mut Self> {
        let buf = |n| hal::uefi::alloc_pages(t, n, false);
        let (tape, a, b, names) = (buf(TAPE_CAP)?, buf(DISK_CAP)?, buf(DISK_CAP)?, buf(NAMES)?);
        let zip = buf(ZIP_CAP)?;
        let rec = buf(REC_CAP)?;
        let solid = buf(SOLID_CAP)?;
        let probs = buf(unzip::PROBS * 2)?;
        // SAFETY: 4 KiB 정렬·PROBS*2 바이트·0 으로 채운 전용 영역 (돌려주지 않음)
        let probs = unsafe { core::slice::from_raw_parts_mut(probs.as_mut_ptr().cast::<u16>(), unzip::PROBS) };
        let mem = buf(core::mem::size_of::<Self>())?;
        let p = mem.as_mut_ptr().cast::<Self>();
        // SAFETY: 0 으로 채운 새 영역. 조각(참조) 칸은 쓰기 전에 읽지 않고 바로 채운다. 나머지 칸은 0 이 올바른 값
        unsafe {
            core::ptr::addr_of_mut!((*p).tape).write(tape);
            core::ptr::addr_of_mut!((*p).disk).write([a, b]);
            core::ptr::addr_of_mut!((*p).names).write(names);
            core::ptr::addr_of_mut!((*p).zip).write(zip);
            core::ptr::addr_of_mut!((*p).hd).write(None);
            core::ptr::addr_of_mut!((*p).cart).write(None);
            core::ptr::addr_of_mut!((*p).rec).write(rec);
            core::ptr::addr_of_mut!((*p).solid).write(solid);
            core::ptr::addr_of_mut!((*p).probs).write(probs);
            core::ptr::addr_of_mut!((*p).alert).write(None);
            Some(&mut *p)
        }
    }

    /// 시작 때: 루트의 `TAPE.CAS`(.TAP), `DISK.DSK`(.D88)
    pub fn load_default(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine) {
        // 최근 목록은 손으로 넣은 것만 남김
        let (tape, disk) = (self.tape_recent, self.disk_recent);
        for n in ["TAPE.CAS", "TAPE.TAP"] {
            if self.insert_tape(t, fs, st.as_deref_mut(), m, n) {
                break;
            }
        }
        for n in ["DISK.DSK", "DISK.D88"] {
            if self.insert_disk(t, fs, st.as_deref_mut(), m, 0, n, 0) {
                break;
            }
        }
        (self.tape_recent, self.disk_recent) = (tape, disk);
    }

    pub fn insert_tape(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine, path: &str) -> bool {
        let Some(p) = Path::join("", path) else { return false };
        // 기계가 버퍼를 보고 있으므로 먼저 뺀 뒤에 덮어씀
        if !self.eject_tape(t, fs, st.as_deref_mut(), m) {
            return false;
        }
        let mut label = ui::Txt::new();
        let n = if ends_with(p.name(), ".wav") {
            let Some(z) = fs.read(t, st, p.as_str(), self.zip) else { return false };
            // 녹음을 .tap 꼴로 (X1 은 8000 Hz 1비트, SPC 는 '0'/'1' 비트열). 파일에는 되쓰지 않음
            let n = match m.kind() {
                Sys::X1 | Sys::X1Turbo => x1_core::wav_to_tap(&self.zip[..z], self.tape),
                _ => spc_core::wav::wav_to_tap(&self.zip[..z], self.tape),
            };
            let Some(n) = n else {
                serial(format_args!("tape: WAV not readable: {}", p.name()));
                return false;
            };
            label.push(p.name());
            n
        } else if is_archive(p.name()) {
            let Some(z) = fs.read(t, st, p.as_str(), self.zip) else { return false };
            let mut name = [0u8; 64];
            let mut work = unzip::Work { buf: self.solid, probs: self.probs };
            let Ok((n, l, _)) = unzip::extract_any(&self.zip[..z], "cas|tap", 0, self.tape, &mut name, &mut work) else {
                serial(format_args!("tape: nothing usable in {}", p.name()));
                return false;
            };
            label.push(core::str::from_utf8(&name[..l]).unwrap_or(p.name()));
            n
        } else {
            let Some(n) = fs.read(t, st, p.as_str(), self.tape) else { return false };
            label.push(p.name());
            n
        };
        if n == 0 {
            return false;
        }
        self.tape_len = n;
        self.tape_name = p;
        self.tape_label = label;
        self.tape_recent.add(p.as_str());
        self.load_tape(m);
        serial(format_args!("tape: {} ({n} bytes)", label.as_str()));
        true
    }

    /// 넣은 테이프의 모터가 도는가
    pub fn tape_running(&self, m: &Machine) -> bool {
        self.tape_len > 0 && m.tape_motor()
    }

    /// 넣은 디스크의 모터가 도는가
    pub fn disk_running(&self, m: &Machine) -> bool {
        (self.disk_path[0].n > 0 || self.disk_path[1].n > 0) && m.disk_motor()
    }

    /// 처음으로 되감기. X1 은 위치만 옮김 — 다시 꽂으면 방금 SAVE 한 것이 잘리고 새 테이프에 더 못 씀
    pub fn rewind(&mut self, m: &mut Machine) {
        match m {
            Machine::X1(x) => {
                x.tape_command(1);
                x.set_tape_pos(0);
            }
            _ => self.load_tape(m),
        }
    }

    fn load_tape(&mut self, m: &mut Machine) {
        // SAFETY: 버퍼는 끝까지 살고(돌려주지 않는 영역), 덮어쓰기 전에는 늘 테이프를 뺀다(`insert_tape`)
        let buf: &'static mut [u8] = unsafe { core::slice::from_raw_parts_mut(self.tape.as_mut_ptr(), self.tape.len()) };
        m.tape_insert(buf, self.tape_len);
    }

    /// X1 새 테이프에 SAVE 한 것을 쓰고 뺌. 못 썼으면 처음 한 번은 빼지 않고 거짓
    pub fn eject_tape(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine) -> bool {
        let saved = self.save_new_tape(t, fs, st, m);
        if self.keep(K_TAPE, saved) {
            return false;
        }
        self.drop_tape(m);
        true
    }

    fn drop_tape(&mut self, m: &mut Machine) {
        self.tape_wait = 0;
        m.tape_eject();
        self.new_tape = Path::EMPTY;
        self.new_dirty = false;
        self.tape_len = 0;
        self.tape_name = Path::EMPTY;
        self.tape_label = ui::Txt::new();
    }

    pub fn insert_disk(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine, d: usize, path: &str, nth: u8) -> bool {
        let Some(p) = Path::join("", path) else { return false };
        if !m.has_disk_unit() {
            return false;
        }
        if !self.eject_disk(t, fs, st.as_deref_mut(), m, d) {
            return false;
        }
        // 같은 파일이 다른 드라이브에 되쓸 수 있게 들어 있으면 서로 덮어씀 → 이쪽은 쓰기 보호. 읽기 전에 그쪽 것을 먼저 씀
        let o = d ^ 1;
        let twin = self.disk_save[o] && self.disk_path[o].as_str().eq_ignore_ascii_case(p.as_str());
        if twin {
            self.save(t, fs, st.as_deref_mut(), m, o);
        }
        let zipped = is_archive(p.name());
        let mut label = ui::Txt::new();
        let mut set = (0, 1);
        let (d88, n) = if zipped {
            let Some(z) = fs.read(t, st, p.as_str(), self.zip) else { return false };
            let mut name = [0u8; 64];
            let mut work = unzip::Work { buf: self.solid, probs: self.probs };
            let Ok((n, l, total)) = unzip::extract_any(&self.zip[..z], "dsk|d88|2d", i32::from(nth), self.disk[d], &mut name, &mut work) else {
                serial(format_args!("disk: nothing usable in {}", p.name()));
                return false;
            };
            let inner = core::str::from_utf8(&name[..l]).unwrap_or("");
            label.push(inner);
            let total = total.min(64) as u8;
            set = (nth % total.max(1), total);
            (ends_with(inner, ".d88"), n)
        } else {
            let Some(n) = fs.read(t, st, p.as_str(), self.disk[d]) else { return false };
            label.push(p.name());
            (ends_with(p.name(), ".d88"), n)
        };
        // X1 은 D88 만 받으므로 원시 이미지는 바꿔 넣음 (되쓰지 않음)
        let (mut d88, mut n, mut converted) = (d88, n, false);
        if matches!(m.kind(), Sys::X1 | Sys::X1Turbo) && !d88 {
            if n > self.zip.len() {
                return false;
            }
            self.zip[..n].copy_from_slice(&self.disk[d][..n]);
            let Some(len) = x1_core::raw2d_to_d88(&self.zip[..n], self.disk[d]) else {
                serial(format_args!("disk image not recognised: {}", p.name()));
                return false;
            };
            (d88, n, converted) = (true, len, true);
        }
        // SAFETY: 영역은 끝까지 살고, 덮어쓰기 전에는 늘 디스크를 뺀다(`eject_disk`)
        let image: &'static mut [u8] = unsafe { core::slice::from_raw_parts_mut(self.disk[d].as_mut_ptr(), n) };
        let ok = m.disk_insert(d, image, d88);
        if ok {
            // zip 안의 것과 바꿔 넣은 것은 되쓸 수 없으므로 쓰기 보호
            if zipped || converted || twin {
                m.set_disk_wp(d, true);
            }
            let keep = !zipped && !converted && !twin;
            if twin {
                self.alert = Some(TWIN);
            }
            self.disk_save[d] = keep;
            self.disk_path[d] = p;
            self.disk_d88[d] = d88;
            self.disk_label[d] = label;
            self.disk_set[d] = set;
            self.disk_recent.add(p.as_str());
            serial(format_args!("disk {}: {} ({n} bytes)", ['A', 'B'][d], label.as_str()));
        } else {
            serial(format_args!("disk image not recognised: {}", p.name()));
        }
        ok
    }

    /// X1 turbo 에 하드디스크 0 을 넣음. 이미지는 통째로 메모리에 읽고, 쓴 부분만 파일에 되씀
    pub fn insert_hd(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine, path: &str) -> bool {
        let Some(p) = Path::join("", path) else { return false };
        let Machine::X1(x) = m else { return false };
        if x.model() != x1_core::Model::X1Turbo {
            return false;
        }
        if !self.eject_hd(t, fs, st.as_deref_mut(), m) {
            return false;
        }
        if self.hd.is_none() {
            self.hd = hal::uefi::alloc_pages(t, HD_CAP, false);
        }
        let Some(buf) = self.hd.as_deref_mut() else { return false };
        let Some(n) = fs.read(t, st, p.as_str(), buf) else {
            serial(format_args!("hard disk: cannot read {}", p.name()));
            return false;
        };
        // SAFETY: 영역은 끝까지 살고, 덮어쓰기 전에는 늘 하드를 뺀다(`eject_hd`)
        let image: &'static mut [u8] = unsafe { core::slice::from_raw_parts_mut(buf.as_mut_ptr(), n) };
        let Machine::X1(x) = m else { return false };
        let ok = x.insert_hd(0, image);
        if ok {
            self.hd_path = p;
            serial(format_args!("hard disk: {} ({n} bytes)", p.name()));
        }
        ok
    }

    /// 쓴 것을 저장하고 뺌. 못 썼으면 처음 한 번은 빼지 않고 거짓
    pub fn eject_hd(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine) -> bool {
        let saved = self.save_hd(t, fs, st, m);
        if self.keep(K_HARD, saved) {
            return false;
        }
        self.drop_hd(m);
        true
    }

    fn drop_hd(&mut self, m: &mut Machine) {
        (self.hd_span, self.hd_wait) = ((0, 0), 0);
        if let Machine::X1(x) = m {
            x.eject_hd(0);
        }
        self.hd_path = Path::EMPTY;
    }

    /// X1 turbo 에 ROM 카드를 꽂음 (C 판 `cart_insert_file`)
    pub fn insert_cart(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine, path: &str) -> bool {
        let Some(p) = Path::join("", path) else { return false };
        if m.kind() != Sys::X1Turbo {
            return false;
        }
        // 기계가 버퍼를 보고 있으므로 먼저 뺀 뒤에 덮어씀
        self.detach_cart(m);
        if self.cart.is_none() {
            self.cart = hal::uefi::alloc_pages(t, CART_CAP, false);
        }
        let Some(buf) = self.cart.as_deref_mut() else { return false };
        let Some(n) = fs.read(t, st, p.as_str(), buf).filter(|&n| n > 0) else {
            serial(format_args!("rom cart: cannot read {}", p.name()));
            return false;
        };
        // SAFETY: 영역은 끝까지 살고, 덮어쓰기 전에는 늘 카드를 뺀다(`detach_cart`)
        let image: &'static [u8] = unsafe { core::slice::from_raw_parts(buf.as_ptr(), n) };
        let Machine::X1(x) = m else { return false };
        x.insert_cart(Some(image));
        self.cart_in = true;
        serial(format_args!("rom cart: {} ({n} bytes)", p.name()));
        true
    }

    /// 떼되 기억(`cart_dir`)은 유지 (기종을 바꿀 때)
    pub fn detach_cart(&mut self, m: &mut Machine) {
        if let Machine::X1(x) = m {
            x.insert_cart(None);
        }
        self.cart_in = false;
    }

    /// 방금 골라 꽂았으면 참 (표시를 지움)
    pub fn take_cart_new(&mut self) -> bool {
        core::mem::take(&mut self.cart_new)
    }

    /// 기억해 둔 카드를 다시 꽂음
    pub fn restore_cart(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine) {
        let p = self.cart_dir;
        if !p.as_str().is_empty() {
            self.insert_cart(t, fs, st, m, p.as_str());
        }
    }

    fn take_hd_written(&mut self, m: &mut Machine) {
        let Machine::X1(x) = m else { return };
        if let Some((at, len)) = x.hd_take_written(0) {
            let (a, b) = self.hd_span;
            self.hd_span = if a == b { (at, at + len) } else { (a.min(at), b.max(at + len)) };
            self.hd_quiet = 0;
        }
    }

    /// 저장 안 한 것이 남지 않으면 참 (실패하면 범위를 남겨 다시)
    fn save_hd(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine) -> bool {
        self.take_hd_written(m);
        let (a, b) = self.hd_span;
        let Machine::X1(x) = m else { return true };
        let mut ok = true;
        if a != b
            && self.hd_path.n > 0
            && let Some(data) = x.hd_data(0).and_then(|d| d.get(a..b))
        {
            ok = fs.overwrite_at(t, st, self.hd_path.as_str(), a, data);
            serial(format_args!("hard disk save {}: {} bytes at {a}", if ok { "ok" } else { "FAILED" }, data.len()));
        }
        if ok {
            self.hd_span = (0, 0);
            self.saved(K_HARD);
        } else {
            self.alert = Some(FAILED);
        }
        ok
    }

    /// 저장에 실패한 것을 버리게 되는 일: 처음이면 알리고 참(그만둠), 한 번 더 하면 거짓(진행)
    pub fn keep(&mut self, bit: u8, saved: bool) -> bool {
        let hold = !saved && self.told & bit == 0;
        self.told &= !bit;
        if hold {
            self.told |= bit;
            self.alert = Some(HELD);
        }
        hold
    }

    /// 저장이 됐음: 다음에 실패하면 다시 먼저 알림
    fn saved(&mut self, bit: u8) {
        self.told &= !(bit | K_SWITCH | K_QUIT);
    }

    /// `Storage Device\CAS` 에 아직 없는 `SAVE_nnn.확장자`
    fn free_name(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, dir: &str, stem: &[u8; 5], ext: &str) -> Option<Path> {
        let mut used = [false; 1000];
        // 못 읽었는데 1 번부터 쓰면 있는 파일을 덮음
        let listed = fs.list_or_make(t, st, dir, &mut |name, _, _| {
            let b = name.as_bytes();
            if b.len() > 8 && b[..5].eq_ignore_ascii_case(stem) {
                if let Some(n) = name.get(5..8).and_then(|s| s.parse::<usize>().ok()) {
                    used[n] = true;
                }
            }
        });
        if !listed {
            return None;
        }
        let n = (1..1000).find(|&n| !used[n])?;
        let mut name = *b"SAVE_000.cas";
        name[..5].copy_from_slice(stem);
        name[5..8].copy_from_slice(&[b'0' + (n / 100) as u8, b'0' + (n / 10 % 10) as u8, b'0' + (n % 10) as u8]);
        name[9..12].copy_from_slice(ext.as_bytes().get(..3)?);
        Path::join(dir, core::str::from_utf8(&name).ok()?)
    }

    /// X1: 빈 테이프를 새 파일로 꽂음 (SAVE 하면 그 파일에 남음)
    pub fn new_tape(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine) -> bool {
        self.save_tape(t, fs, st.as_deref_mut(), m);
        let Some(p) = self.free_name(t, fs, st.as_deref_mut(), TAPE_HOME, b"SAVE_", "tap") else {
            self.alert = Some(FAILED);
            return false;
        };
        if !self.eject_tape(t, fs, st, m) {
            return false;
        }
        // SAFETY: 버퍼는 끝까지 살고, 덮어쓰기 전에는 늘 테이프를 뺀다
        let buf: &'static mut [u8] = unsafe { core::slice::from_raw_parts_mut(self.tape.as_mut_ptr(), self.tape.len()) };
        if !m.tape_new(buf) {
            return false;
        }
        self.tape_len = 0x28;
        self.tape_name = p;
        self.new_tape = p;
        self.tape_label = ui::Txt::new();
        self.tape_label.push(p.name());
        true
    }

    /// 빈 320KB 디스크를 새 파일(`DISK_nnn`)로 만들어 드라이브 `d` 에 넣음. SPC 는 0xE5 로 채운 `.dsk`(CP/M 의 빈 디렉터리), X1 은 `.d88`
    pub fn new_disk(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine, d: usize) -> bool {
        const RAW: usize = 40 * 2 * 16 * 256;
        if !m.has_disk_unit() || RAW > self.zip.len() {
            return false;
        }
        let x1 = matches!(m.kind(), Sys::X1 | Sys::X1Turbo);
        let Some(p) = self.free_name(t, fs, st.as_deref_mut(), DISK_HOME, b"DISK_", if x1 { "d88" } else { "dsk" }) else {
            self.alert = Some(FAILED);
            return false;
        };
        // 버퍼를 다시 쓰므로 먼저 뺌 (안 쓴 것이 있으면 저장)
        if !self.eject_disk(t, fs, st.as_deref_mut(), m, d) {
            return false;
        }
        self.zip[..RAW].fill(0xE5);
        let data = if x1 {
            let Some(n) = x1_core::raw2d_to_d88(&self.zip[..RAW], self.disk[d]) else { return false };
            &self.disk[d][..n]
        } else {
            &self.zip[..RAW]
        };
        let ok = fs.save(t, st.as_deref_mut(), p.as_str(), data);
        serial(format_args!("new disk {}: {}", if ok { "saved" } else { "FAILED" }, p.name()));
        if !ok {
            self.alert = Some(FAILED);
            return false;
        }
        self.insert_disk(t, fs, st, m, d, p.as_str(), 0)
    }

    /// 프레임마다: SAVE 를 모으고 멎으면 파일로
    fn record_tick(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine) {
        if self.rec_n == 0 {
            self.rec[..16].copy_from_slice(CAS_HEAD);
        }
        let at = 16 + self.rec_n;
        self.rec_n += m.take_recorded(&mut self.rec[at..]);
        if self.new_tape.n > 0 && m.tape_written().is_some() {
            self.new_dirty = true;
            self.rec_quiet = 0;
        }
        if m.tape_motor() {
            self.rec_quiet = 0;
            return;
        }
        if self.rec_n > 0 || self.new_dirty {
            self.rec_quiet += 1;
            // 머리와 본문 사이에 모터를 잠깐 끄므로 5 초 기다림
            if self.tape_wait > 0 {
                self.tape_wait -= 1;
            } else if self.rec_quiet >= 300 && !self.save_tape(t, fs, st, m) {
                self.tape_wait = RETRY;
            }
        }
    }

    /// 모아 둔 SAVE 를 파일로 씀. 못 쓴 것이 남으면 거짓 (남겨 두고 다시)
    pub fn save_tape(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine) -> bool {
        self.rec_quiet = 0;
        let rec = self.save_record(t, fs, st.as_deref_mut());
        let new = self.save_new_tape(t, fs, st, m);
        rec && new
    }

    /// SPC 의 SAVE → `SAVE_nnn.cas`
    fn save_record(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>) -> bool {
        let n = self.rec_n;
        // 몇 바이트는 잡음
        if n >= 64 {
            let Some(p) = self.free_name(t, fs, st.as_deref_mut(), TAPE_HOME, b"SAVE_", "cas") else {
                serial(format_args!("tape record: no free name"));
                self.alert = Some(FAILED);
                return false;
            };
            let ok = fs.save(t, st, p.as_str(), &self.rec[..16 + n]);
            serial(format_args!("tape record {}: {} ({n} bytes)", if ok { "saved" } else { "FAILED" }, p.name()));
            if !ok {
                self.alert = Some(FAILED);
                return false;
            }
            self.tape_recent.add(p.as_str());
            self.saved(K_TAPE);
        }
        self.rec_n = 0;
        true
    }

    /// X1: 새 테이프에 쓴 것을 그 파일에
    fn save_new_tape(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine) -> bool {
        self.new_dirty |= m.tape_written().is_some();
        if self.new_dirty && self.new_tape.n > 0 {
            let len = m.tape_image_len();
            if len > 0x28 {
                let ok = fs.save(t, st, self.new_tape.as_str(), &self.tape[..len]);
                serial(format_args!("tape record {}: {}", if ok { "saved" } else { "FAILED" }, self.new_tape.name()));
                if !ok {
                    self.alert = Some(FAILED);
                    return false;
                }
                self.tape_len = len;
                self.tape_recent.add(self.new_tape.as_str());
                self.saved(K_TAPE);
            }
        }
        self.new_dirty = false;
        true
    }

    /// zip 안의 다음 디스크
    pub fn next_disk(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine, d: usize) {
        let (at, total) = self.disk_set[d];
        if total > 1 {
            let p = self.disk_path[d];
            // 최근 목록의 차례는 그대로: 떠 있는 디스크 창이 보이는 글과 고르는 번호가 어긋나지 않게
            let recent = self.disk_recent;
            self.insert_disk(t, fs, st, m, d, p.as_str(), (at + 1) % total);
            self.disk_recent = recent;
        }
    }

    /// 쓰기 보호 바꾸기 (zip 안의 디스크는 늘 보호)
    pub fn toggle_wp(&mut self, m: &mut Machine, d: usize) {
        if self.disk_save[d] && self.disk_path[d].n > 0 {
            let wp = m.disk_wp(d);
            m.set_disk_wp(d, !wp);
        }
    }

    /// 디스크 창이 보여 줄 드라이브 상태
    pub fn drive(&self, m: &mut Machine, d: usize) -> ui::Drive {
        let mut v = ui::Drive { n: d as u8, set: (1, 1), ..ui::Drive::default() };
        if self.disk_path[d].n > 0 {
            v.present = true;
            v.name.push(self.disk_label[d].as_str());
            v.set = (self.disk_set[d].0 + 1, self.disk_set[d].1);
        }
        v.wp = m.disk_wp(d);
        v.busy = u8::from(m.disk_motor() && v.present);
        v
    }

    /// 드라이브에 든 것이 바뀌었는지 가리는 수
    pub fn disk_sig(&self, d: usize) -> u32 {
        self.disk_path[d].as_str().bytes().chain(self.disk_label[d].as_str().bytes()).fold(0x811C_9DC5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
    }

    pub fn disk_window(&self, m: &mut Machine) -> ui::DiskWin {
        let mut w = ui::DiskWin::new(&[self.drive(m, 0), self.drive(m, 1)]);
        for t in &self.disk_recent.list[..self.disk_recent.n] {
            w.add_recent(file_name(t.as_str()));
        }
        w
    }

    pub fn tape_state(&self, m: &Machine) -> ui::TapeState {
        let (pos, total) = m.tape_at();
        let at = (self.tape_len as u64 * pos).checked_div(total).unwrap_or(0);
        let mut s = ui::TapeState {
            present: self.tape_len > 0,
            size_kb: self.tape_len.div_ceil(1024) as u32,
            pos_kb: at.div_ceil(1024) as u32,
            motor: m.tape_motor(),
            recent_n: self.tape_recent.n,
            ..ui::TapeState::default()
        };
        s.name.push(self.tape_label.as_str());
        for (o, t) in s.recent.iter_mut().zip(&self.tape_recent.list[..self.tape_recent.n]) {
            o.push(file_name(t.as_str()));
        }
        s
    }

    /// 쓴 것을 저장하고 뺌. 못 썼으면 처음 한 번은 빼지 않고 거짓
    pub fn eject_disk(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine, d: usize) -> bool {
        let saved = self.save(t, fs, st, m, d);
        if self.keep(1 << d, saved) {
            return false;
        }
        self.drop_disk(m, d);
        true
    }

    fn drop_disk(&mut self, m: &mut Machine, d: usize) {
        m.disk_eject(d);
        self.disk_path[d] = Path::EMPTY;
        self.disk_label[d] = ui::Txt::new();
        self.disk_set[d] = (0, 1);
        self.pending[d] = false;
        self.wait[d] = 0;
    }

    /// 저장 안 한 것이 남지 않으면 참 (실패하면 `pending` 을 남겨 다시)
    fn save(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine, d: usize) -> bool {
        self.pending[d] |= m.disk_take_dirty(d);
        if self.pending[d]
            && self.disk_save[d]
            && self.disk_path[d].n > 0
            && let Some(data) = m.disk_data(d)
        {
            let ok = fs.overwrite(t, st, self.disk_path[d].as_str(), data);
            serial(format_args!("disk {} save {}: {}", ['A', 'B'][d], if ok { "ok" } else { "FAILED" }, self.disk_path[d].name()));
            if !ok {
                self.alert = Some(FAILED);
                return false;
            }
            self.saved(1 << d);
        }
        self.pending[d] = false;
        true
    }

    /// 프레임마다: 쓰기가 멎고 모터가 꺼진 뒤 2 초 지나면 저장
    pub fn save_tick(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine) {
        self.record_tick(t, fs, st.as_deref_mut(), m);
        self.take_hd_written(m);
        if self.hd_span.0 != self.hd_span.1 {
            self.hd_quiet += 1;
            if self.hd_wait > 0 {
                self.hd_wait -= 1;
            } else if self.hd_quiet >= SAVE_AFTER && !self.save_hd(t, fs, st.as_deref_mut(), m) {
                self.hd_wait = RETRY;
            }
        }
        for d in 0..2 {
            if m.disk_take_dirty(d) {
                self.pending[d] = true;
                self.quiet[d] = 0;
            }
            if !self.pending[d] {
                continue;
            }
            self.quiet[d] += 1;
            if self.wait[d] > 0 {
                self.wait[d] -= 1;
                continue;
            }
            // 모터를 끄지 않는 프로그램도 있어, 쓰기 없이 10 초가 지나면 모터가 돌아도 저장
            if ((self.quiet[d] >= SAVE_AFTER && !m.disk_motor()) || self.quiet[d] >= 600) && !self.save(t, fs, st.as_deref_mut(), m, d) {
                self.wait[d] = RETRY;
            }
        }
    }

    /// 저장 안 한 것을 모두 씀. 못 쓴 것이 남으면 거짓
    pub fn flush(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine) -> bool {
        let mut ok = true;
        for d in 0..2 {
            ok &= self.save(t, fs, st.as_deref_mut(), m, d);
        }
        ok &= self.save_tape(t, fs, st.as_deref_mut(), m);
        ok &= self.save_hd(t, fs, st, m);
        ok
    }

    /// 기종을 바꾸기 전: 넣은 것을 저장하고 모두 뺌. 못 쓴 것이 있으면 처음 한 번은 그만두고 거짓
    pub fn eject_all(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine) -> bool {
        let saved = self.flush(t, fs, st, m);
        if self.keep(K_SWITCH, saved) {
            return false;
        }
        self.drop_disk(m, 0);
        self.drop_disk(m, 1);
        self.drop_tape(m);
        self.drop_hd(m);
        self.detach_cart(m);
        true
    }

    // ------------------------------------------------ 상태 자리에 함께 적는 매체

    /// 상태 파일 뒤에 붙일 꼬리: [테이프 경로] [드라이브마다 zip 속 차례·쓰기 보호·경로] [꼬리 길이] "X86SPCMD". 쓴 바이트 수
    pub fn state_tail(&self, m: &mut Machine, out: &mut [u8]) -> Option<usize> {
        let mut at = 0;
        let mut put = |b: &[u8]| {
            out.get_mut(at..at + b.len())?.copy_from_slice(b);
            at += b.len();
            Some(())
        };
        let mut len = 0;
        let tape = self.tape_name.as_str();
        put(&(tape.len() as u16).to_le_bytes())?;
        put(tape.as_bytes())?;
        len += 2 + tape.len();
        for d in 0..2 {
            let path = self.disk_path[d].as_str();
            put(&[self.disk_set[d].0, u8::from(m.disk_wp(d))])?;
            put(&(path.len() as u16).to_le_bytes())?;
            put(path.as_bytes())?;
            len += 4 + path.len();
        }
        put(&(len as u32).to_le_bytes())?;
        put(TAIL_MAGIC)?;
        Some(at)
    }

    /// 저장할 때의 매체로 맞춤. 같은 것이 들어 있으면 그대로 둠. 넣지 못한 것이 있으면 거짓
    pub fn restore_tail(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine, tail: &[u8]) -> bool {
        fn text<'a>(b: &mut &'a [u8]) -> Option<&'a str> {
            let (n, rest) = b.split_first_chunk::<2>()?;
            let (s, rest) = rest.split_at_checked(usize::from(u16::from_le_bytes(*n)))?;
            *b = rest;
            core::str::from_utf8(s).ok()
        }
        let mut b = tail;
        let Some(tape) = text(&mut b) else { return false };
        let mut want = [(0, 0, ""); 2];
        for w in &mut want {
            let Some((&[nth, wp], rest)) = b.split_first_chunk::<2>() else { return false };
            b = rest;
            let Some(path) = text(&mut b) else { return false };
            *w = (nth, wp, path);
        }
        let mut ok = true;
        if tape.is_empty() {
            ok &= self.eject_tape(t, fs, st.as_deref_mut(), m);
        } else if tape != self.tape_name.as_str() {
            ok &= self.insert_tape(t, fs, st.as_deref_mut(), m, tape);
        }
        let differs = |s: &Self, d: usize| want[d].2 != s.disk_path[d].as_str() || (!want[d].2.is_empty() && want[d].0 != s.disk_set[d].0);
        // 바꿀 드라이브는 먼저 모두 뺌 (A·B 를 맞바꿀 때 같은 디스크로 보지 않게)
        let mut held = [false; 2];
        for d in 0..2 {
            if self.disk_path[d].n > 0 && differs(self, d) {
                held[d] = !self.eject_disk(t, fs, st.as_deref_mut(), m, d);
                ok &= !held[d];
            }
        }
        for d in 0..2 {
            let (nth, wp, path) = want[d];
            if held[d] || path.is_empty() {
                continue;
            }
            if differs(self, d) {
                ok &= self.insert_disk(t, fs, st.as_deref_mut(), m, d, path, nth);
            }
            // zip 안의 것 등 되쓸 수 없는 것은 늘 보호
            if self.disk_save[d] {
                m.set_disk_wp(d, wp != 0);
            }
        }
        ok
    }

    pub fn menu_state<'a>(&'a self, m: &Machine, paused: bool, volume: u8) -> ui::MenuState<'a> {
        let disk = |d: usize| (self.disk_path[d].n > 0).then(|| self.disk_label[d].as_str());
        let mut st = ui::MenuState::default();
        st.paused = paused;
        st.vdp_unit = matches!(m, Machine::S1000(s) if s.hw.vdp.is_some());
        st.volume = volume;
        st.tape = (self.tape_len > 0).then(|| self.tape_label.as_str());
        st.disk = [disk(0), disk(1)];
        st.tape_busy = m.tape_motor();
        st.disk_busy = [m.disk_motor(); 2];
        st.shortcuts = &[(ui::Action::StateSave, "F8"), (ui::Action::StateLoad, "F9"), (ui::Action::Reset, "F11"), (ui::Action::PowerOff, "F12"), (ui::Action::Screenshot, "PrtSc"), (ui::Action::AudioRec, "LShift+F7")];
        st.disabled = match (m.kind(), m.has_disk_unit()) {
            (Sys::Spc1000, true) => &[ui::Action::HardDisk, ui::Action::HardEject, ui::Action::NewTape],
            (Sys::Spc1000, false) => &[ui::Action::Disk, ui::Action::NewDiskA, ui::Action::NewDiskB, ui::Action::HardDisk, ui::Action::HardEject, ui::Action::NewTape],
            // VDP-UNIT 은 SPC-1000 만
            (Sys::X1Turbo, _) if self.hd_path.n > 0 => &[ui::Action::VdpUnit],
            (Sys::X1Turbo, _) => &[ui::Action::VdpUnit, ui::Action::HardEject],
            (Sys::Spc1500, true) => &[ui::Action::VdpUnit, ui::Action::HardDisk, ui::Action::HardEject, ui::Action::NewTape],
            (Sys::Spc1500, false) => &[ui::Action::VdpUnit, ui::Action::Disk, ui::Action::NewDiskA, ui::Action::NewDiskB, ui::Action::HardDisk, ui::Action::HardEject, ui::Action::NewTape],
            (_, true) => &[ui::Action::VdpUnit, ui::Action::HardDisk, ui::Action::HardEject],
            (_, false) => &[ui::Action::VdpUnit, ui::Action::Disk, ui::Action::NewDiskA, ui::Action::NewDiskB, ui::Action::HardDisk, ui::Action::HardEject],
        };
        st.board = ui::BoardState { set: self.board, cart: self.cart_in, tape_cmd: m.tape_cmd() };
        st.video = self.video;
        st.recording = self.recording;
        st.machine = m.kind().name();
        st.machine_at = m.kind().index() as u8;
        st
    }

    // ------------------------------------------------ 파일 고르기

    /// 파일 고르기를 열 때: 마지막 폴더(없어졌으면 루트)를 읽음
    pub fn open_folder(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, kind: Kind) {
        let (last, home) = match kind {
            Kind::Tape => (self.tape_dir, TAPE_HOME),
            Kind::Disk(_) => (self.disk_dir, DISK_HOME),
            Kind::Hard => (crate::settings::Text::EMPTY, HD_HOME),
            Kind::Cart => (crate::settings::Text::EMPTY, CART_HOME),
        };
        // 마지막 폴더 → 기본 폴더 → 루트
        for dir in [last.as_str(), home] {
            if dir.is_empty() {
                continue;
            }
            self.folder = Path::join("", dir).unwrap_or(Path::EMPTY);
            if self.read_folder(t, fs, st.as_deref_mut(), kind) {
                return;
            }
        }
        self.folder = Path::EMPTY;
        self.read_folder(t, fs, st, kind);
    }

    fn read_folder(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, kind: Kind) -> bool {
        let (mut n, mut used) = (0, 0);
        let (items, names) = (&mut self.items, &mut *self.names);
        let ok = fs.list(t, st, self.folder.as_str(), &mut |name, dir, size| {
            if name == "." || name == ".." || (!dir && !kind.wants(name)) || n >= MAX_ENTRIES || used + name.len() > names.len() {
                return;
            }
            names[used..used + name.len()].copy_from_slice(name.as_bytes());
            items[n] = Item { at: used as u32, len: name.len() as u16, dir, size };
            used += name.len();
            n += 1;
        });
        self.n = n;
        let entries = entries(&self.items[..n], self.names);
        ui::sort_entries(&entries[..n], &mut self.order);
        ok
    }

    pub fn draw_picker(&self, c: &mut ui::Canvas, f: &ui::Fonts, picker: &mut ui::Picker, kind: Kind) {
        let entries = entries(&self.items[..self.n], self.names);
        picker.draw(c, f, &view(&entries[..self.n], &self.order[..self.n], self.folder.as_str(), kind));
    }

    /// 키 하나. 창을 닫아야 하면 참
    #[allow(clippy::too_many_arguments)]
    pub fn pick_key(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine, picker: &mut ui::Picker, kind: Kind, key: ui::Key) -> bool {
        let event = {
            let entries = entries(&self.items[..self.n], self.names);
            picker.key(key, &view(&entries[..self.n], &self.order[..self.n], self.folder.as_str(), kind))
        };
        let child = |s: &Self, i: usize| {
            let it = s.items[i];
            let name = core::str::from_utf8(&s.names[it.at as usize..][..usize::from(it.len)]).unwrap_or("");
            Path::join(s.folder.as_str(), name)
        };
        match event {
            ui::PickEvent::Enter(i) => {
                if let Some(p) = child(self, i) {
                    self.folder = p;
                    picker.reset();
                    self.read_folder(t, fs, st, kind);
                }
            }
            ui::PickEvent::Up => {
                self.folder = self.folder.parent();
                picker.reset();
                self.read_folder(t, fs, st, kind);
            }
            ui::PickEvent::Choose(i) => {
                let dir = crate::settings::Text::from_str(self.folder.as_str());
                match kind {
                    Kind::Tape => self.tape_dir = dir,
                    Kind::Disk(_) => self.disk_dir = dir,
                    Kind::Hard | Kind::Cart => {}
                }
                if let Some(p) = child(self, i) {
                    match kind {
                        Kind::Tape => {
                            self.insert_tape(t, fs, st.as_deref_mut(), m, p.as_str());
                        }
                        Kind::Disk(d) => {
                            self.insert_disk(t, fs, st, m, d, p.as_str(), 0);
                        }
                        Kind::Hard => {
                            if self.insert_hd(t, fs, st, m, p.as_str()) {
                                self.hd_dir = crate::settings::Text::from_str(p.as_str());
                            }
                        }
                        Kind::Cart => {
                            if self.insert_cart(t, fs, st, m, p.as_str()) {
                                self.cart_dir = crate::settings::Text::from_str(p.as_str());
                                self.cart_new = true;
                            }
                        }
                    }
                }
                return true;
            }
            ui::PickEvent::Cancel => return true,
            ui::PickEvent::None => {}
        }
        false
    }
}

const TAIL_MAGIC: &[u8; 8] = b"X86SPCMD";

/// 상태 파일을 (기계 상태, 매체 꼬리)로 나눔. 꼬리가 없으면(빠른 저장·옛 파일) 통째로 상태
pub fn split_tail(data: &[u8]) -> (&[u8], Option<&[u8]>) {
    let split = || {
        let rest = data.strip_suffix(TAIL_MAGIC)?;
        let (rest, len) = rest.split_last_chunk::<4>()?;
        let at = rest.len().checked_sub(u32::from_le_bytes(*len) as usize)?;
        Some((&rest[..at], &rest[at..]))
    };
    split().map_or((data, None), |(a, b)| (a, Some(b)))
}

fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn entries<'a>(items: &[Item], names: &'a [u8]) -> [ui::Entry<'a>; MAX_ENTRIES] {
    core::array::from_fn(|i| match items.get(i) {
        Some(it) => ui::Entry { name: core::str::from_utf8(&names[it.at as usize..][..usize::from(it.len)]).unwrap_or("?"), is_dir: it.dir, size: it.size },
        None => ui::Entry { name: "", is_dir: false, size: 0 },
    })
}

fn view<'a>(entries: &'a [ui::Entry<'a>], order: &'a [u16], path: &'a str, kind: Kind) -> ui::PickerView<'a> {
    ui::PickerView {
        title: match kind {
            Kind::Tape => "테이프 넣기",
            Kind::Disk(0) => "디스크 A 넣기",
            Kind::Disk(_) => "디스크 B 넣기",
            Kind::Hard => "하드 디스크 넣기",
            Kind::Cart => "ROM 카드 고르기",
        },
        path: if path.is_empty() { "\\" } else { path },
        entries,
        order,
        has_parent: !path.is_empty(),
        empty: "넣을 수 있는 파일이 없습니다",
    }
}
