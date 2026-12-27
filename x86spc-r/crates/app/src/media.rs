//! 테이프·디스크 넣고 빼기, 파일 고르기 목록, 디스크에 쓴 내용 저장.

use hal::BspToken;
use crate::machine::{Kind as Sys, Machine};

use crate::bootlog::serial;
use crate::settings::Recent;
use crate::usbfs::Fs;

const TAPE_CAP: usize = 4 << 20;
const DISK_CAP: usize = 2 << 20;
const ZIP_CAP: usize = 8 << 20;
/// 기본 폴더 (마지막에 고른 폴더가 없을 때)
const TAPE_HOME: &str = "Storage Device\\CAS";
const DISK_HOME: &str = "Storage Device\\DISK";
const MAX_ENTRIES: usize = 512;
const NAMES: usize = 32 * 1024;
const PATH: usize = 256;
/// 마지막 쓰기 뒤 이만큼 조용하면 USB 에 저장 (프레임)
const SAVE_AFTER: u32 = 120;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Tape,
    Disk(usize),
}

impl Kind {
    fn wants(self, name: &str) -> bool {
        let ext: &[&str] = match self {
            Self::Tape => &[".cas", ".tap", ".zip"],
            Self::Disk(_) => &[".dsk", ".d88", ".2d", ".zip"],
        };
        ext.iter().any(|e| ends_with(name, e))
    }
}

fn ends_with(name: &str, ext: &str) -> bool {
    name.len() > ext.len() && name.as_bytes()[name.len() - ext.len()..].eq_ignore_ascii_case(ext.as_bytes())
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
    pub tape_recent: Recent,
    pub disk_recent: Recent,
    /// 저장 안 한 쓰기가 있음, 마지막 쓰기 뒤 지난 프레임
    pending: [bool; 2],
    quiet: [u32; 2],
    folder: Path,
    /// 테이프·디스크를 마지막에 고른 폴더 (설정에 저장)
    pub tape_dir: crate::settings::Text,
    pub disk_dir: crate::settings::Text,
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
        let mem = buf(core::mem::size_of::<Self>())?;
        let p = mem.as_mut_ptr().cast::<Self>();
        // SAFETY: 0 으로 채운 새 영역. 조각(참조) 칸은 쓰기 전에 읽지 않고 바로 채운다. 나머지 칸은 0 이 올바른 값
        unsafe {
            core::ptr::addr_of_mut!((*p).tape).write(tape);
            core::ptr::addr_of_mut!((*p).disk).write([a, b]);
            core::ptr::addr_of_mut!((*p).names).write(names);
            core::ptr::addr_of_mut!((*p).zip).write(zip);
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

    pub fn insert_tape(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine, path: &str) -> bool {
        let Some(p) = Path::join("", path) else { return false };
        // 기계가 버퍼를 보고 있으므로 먼저 뺀 뒤에 덮어씀
        self.eject_tape(m);
        let mut label = ui::Txt::new();
        let n = if ends_with(p.name(), ".zip") {
            let Some(z) = fs.read(t, st, p.as_str(), self.zip) else { return false };
            let mut name = [0u8; 64];
            let Ok((n, l, _)) = unzip::extract_nth(&self.zip[..z], "cas|tap", 0, self.tape, &mut name) else {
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
        self.rewind(m);
        serial(format_args!("tape: {} ({n} bytes)", label.as_str()));
        true
    }

    pub fn rewind(&mut self, m: &mut Machine) {
        // SAFETY: 버퍼는 끝까지 살고(돌려주지 않는 영역), 덮어쓰기 전에는 늘 테이프를 뺀다(`insert_tape`)
        let buf: &'static mut [u8] = unsafe { core::slice::from_raw_parts_mut(self.tape.as_mut_ptr(), self.tape.len()) };
        m.tape_insert(buf, self.tape_len);
    }

    pub fn eject_tape(&mut self, m: &mut Machine) {
        m.tape_eject();
        self.tape_len = 0;
        self.tape_name = Path::EMPTY;
        self.tape_label = ui::Txt::new();
    }

    pub fn insert_disk(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine, d: usize, path: &str, nth: u8) -> bool {
        let Some(p) = Path::join("", path) else { return false };
        if !m.has_disk_unit() {
            return false;
        }
        self.eject_disk(t, fs, st.as_deref_mut(), m, d);
        let zipped = ends_with(p.name(), ".zip");
        let mut label = ui::Txt::new();
        let mut set = (0, 1);
        let (d88, n) = if zipped {
            let Some(z) = fs.read(t, st, p.as_str(), self.zip) else { return false };
            let mut name = [0u8; 64];
            let Ok((n, l, total)) = unzip::extract_nth(&self.zip[..z], "dsk|d88|2d", i32::from(nth), self.disk[d], &mut name) else {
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
            if zipped || converted {
                m.set_disk_wp(d, true);
            }
            // SPC 의 D88 은 읽기만
            let keep = !zipped && !converted && (!d88 || matches!(m.kind(), Sys::X1 | Sys::X1Turbo));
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

    /// zip 안의 다음 디스크
    pub fn next_disk(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine, d: usize) {
        let (at, total) = self.disk_set[d];
        if total > 1 {
            let p = self.disk_path[d];
            self.insert_disk(t, fs, st, m, d, p.as_str(), (at + 1) % total);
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

    pub fn eject_disk(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine, d: usize) {
        self.save(t, fs, st, m, d);
        m.disk_eject(d);
        self.disk_path[d] = Path::EMPTY;
        self.disk_label[d] = ui::Txt::new();
        self.disk_set[d] = (0, 1);
        self.pending[d] = false;
    }

    fn save(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, m: &mut Machine, d: usize) {
        let written = m.disk_take_dirty(d) || self.pending[d];
        self.pending[d] = false;
        if !written || !self.disk_save[d] || self.disk_path[d].n == 0 {
            return;
        }
        if let Some(data) = m.disk_data(d) {
            let ok = fs.overwrite(t, st, self.disk_path[d].as_str(), data);
            serial(format_args!("disk {} save {}: {}", ['A', 'B'][d], if ok { "ok" } else { "FAILED" }, self.disk_path[d].name()));
        }
    }

    /// 프레임마다: 쓰기가 멎고 모터가 꺼진 뒤 2 초 지나면 저장
    pub fn save_tick(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine) {
        for d in 0..2 {
            if m.disk_take_dirty(d) {
                self.pending[d] = true;
                self.quiet[d] = 0;
            }
            if !self.pending[d] {
                continue;
            }
            self.quiet[d] += 1;
            // 모터를 끄지 않는 프로그램도 있어, 쓰기 없이 10 초가 지나면 모터가 돌아도 저장
            if (self.quiet[d] >= SAVE_AFTER && !m.disk_motor()) || self.quiet[d] >= 600 {
                self.save(t, fs, st.as_deref_mut(), m, d);
            }
        }
    }

    pub fn flush(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, m: &mut Machine) {
        for d in 0..2 {
            self.save(t, fs, st.as_deref_mut(), m, d);
        }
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
        let mut ok = true;
        if tape.is_empty() {
            self.eject_tape(m);
        } else if tape != self.tape_name.as_str() {
            ok &= self.insert_tape(t, fs, st.as_deref_mut(), m, tape);
        }
        for d in 0..2 {
            let Some((&[nth, wp], rest)) = b.split_first_chunk::<2>() else { return false };
            b = rest;
            let Some(path) = text(&mut b) else { return false };
            if path.is_empty() {
                if self.disk_path[d].n > 0 {
                    self.eject_disk(t, fs, st.as_deref_mut(), m, d);
                }
                continue;
            }
            if path != self.disk_path[d].as_str() || nth != self.disk_set[d].0 {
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
        st.shortcuts = &[(ui::Action::StateSave, "F8"), (ui::Action::StateLoad, "F9"), (ui::Action::Reset, "F11"), (ui::Action::PowerOff, "F12")];
        st.disabled = match (m.kind(), m.has_disk_unit()) {
            (Sys::Spc1000, true) => &[],
            (Sys::Spc1000, false) => &[ui::Action::Disk],
            // VDP-UNIT 은 SPC-1000 만
            (_, true) => &[ui::Action::VdpUnit],
            (_, false) => &[ui::Action::VdpUnit, ui::Action::Disk],
        };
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
                }
                if let Some(p) = child(self, i) {
                    match kind {
                        Kind::Tape => {
                            self.insert_tape(t, fs, st.as_deref_mut(), m, p.as_str());
                        }
                        Kind::Disk(d) => {
                            self.insert_disk(t, fs, st, m, d, p.as_str(), 0);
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
        },
        path: if path.is_empty() { "\\" } else { path },
        entries,
        order,
        has_parent: !path.is_empty(),
        empty: "넣을 수 있는 파일이 없습니다",
    }
}
