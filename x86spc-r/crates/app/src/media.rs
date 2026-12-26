//! 테이프·디스크 넣고 빼기, 파일 고르기 목록, 디스크에 쓴 내용 저장.

use hal::BspToken;
use spc_core::Spc1000;

use crate::bootlog::serial;
use crate::usbfs::Fs;

const TAPE_CAP: usize = 4 << 20;
const DISK_CAP: usize = 2 << 20;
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
            Self::Tape => &[".cas", ".tap"],
            Self::Disk(_) => &[".dsk", ".d88"],
        };
        ext.iter().any(|e| name.len() > e.len() && name.as_bytes()[name.len() - e.len()..].eq_ignore_ascii_case(e.as_bytes()))
    }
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
        let mem = buf(core::mem::size_of::<Self>())?;
        let p = mem.as_mut_ptr().cast::<Self>();
        // SAFETY: 0 으로 채운 새 영역. 조각(참조) 칸은 쓰기 전에 읽지 않고 바로 채운다. 나머지 칸은 0 이 올바른 값
        unsafe {
            core::ptr::addr_of_mut!((*p).tape).write(tape);
            core::ptr::addr_of_mut!((*p).disk).write([a, b]);
            core::ptr::addr_of_mut!((*p).names).write(names);
            Some(&mut *p)
        }
    }

    /// 시작 때: 루트의 `TAPE.CAS`(.TAP), `DISK.DSK`(.D88)
    pub fn load_default(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, spc: &mut Spc1000) {
        for n in ["TAPE.CAS", "TAPE.TAP"] {
            if let Some(p) = Path::join("", n)
                && self.insert_tape(t, fs, st.as_deref_mut(), spc, p)
            {
                break;
            }
        }
        for n in ["DISK.DSK", "DISK.D88"] {
            if let Some(p) = Path::join("", n)
                && self.insert_disk(t, fs, st.as_deref_mut(), spc, 0, p)
            {
                break;
            }
        }
    }

    fn insert_tape(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, spc: &mut Spc1000, p: Path) -> bool {
        // 기계가 버퍼를 보고 있으므로 먼저 뺀 뒤에 덮어씀
        spc.hw.tape.insert(&[]);
        self.tape_len = 0;
        self.tape_name = Path::EMPTY;
        let Some(n) = fs.read(t, st, p.as_str(), self.tape) else { return false };
        self.tape_len = n;
        self.tape_name = p;
        self.rewind(spc);
        serial(format_args!("tape: {} ({n} bytes)", p.name()));
        true
    }

    pub fn rewind(&mut self, spc: &mut Spc1000) {
        // SAFETY: 버퍼는 끝까지 살고(돌려주지 않는 영역), 덮어쓰기 전에는 늘 테이프를 뺀다(`insert_tape`)
        let image: &'static [u8] = unsafe { core::slice::from_raw_parts(self.tape.as_ptr(), self.tape_len) };
        spc.hw.tape.insert(image);
    }

    pub fn eject_tape(&mut self, spc: &mut Spc1000) {
        spc.hw.tape.insert(&[]);
        self.tape_len = 0;
        self.tape_name = Path::EMPTY;
    }

    fn insert_disk(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, spc: &mut Spc1000, d: usize, p: Path) -> bool {
        if spc.hw.fdd.is_none() {
            return false;
        }
        self.eject_disk(t, fs, st.as_deref_mut(), spc, d);
        let Some(n) = fs.read(t, st, p.as_str(), self.disk[d]) else { return false };
        let d88 = p.name().len() > 4 && p.name().as_bytes()[p.name().len() - 4..].eq_ignore_ascii_case(b".d88");
        // SAFETY: 영역은 끝까지 살고, 덮어쓰기 전에는 늘 디스크를 뺀다(`eject_disk`)
        let image: &'static mut [u8] = unsafe { core::slice::from_raw_parts_mut(self.disk[d].as_mut_ptr(), n) };
        let Some(fdd) = spc.hw.fdd.as_deref_mut() else { return false };
        let ok = if d88 { fdd.insert_d88(d, image) } else { fdd.insert(d, Some(image), false) };
        if ok {
            self.disk_path[d] = p;
            self.disk_d88[d] = d88;
            serial(format_args!("disk {}: {} ({n} bytes)", ['A', 'B'][d], p.name()));
        } else {
            serial(format_args!("disk image not recognised: {}", p.name()));
        }
        ok
    }

    pub fn eject_disk(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, spc: &mut Spc1000, d: usize) {
        self.save(t, fs, st, spc, d);
        if let Some(fdd) = spc.hw.fdd.as_deref_mut() {
            fdd.insert(d, None, false);
        }
        self.disk_path[d] = Path::EMPTY;
        self.pending[d] = false;
    }

    fn save(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, spc: &mut Spc1000, d: usize) {
        let Some(fdd) = spc.hw.fdd.as_deref_mut() else { return };
        let drive = &mut fdd.card.drive[d];
        let written = self.pending[d] || drive.dirty;
        drive.dirty = false;
        self.pending[d] = false;
        if !written || self.disk_d88[d] || self.disk_path[d].n == 0 {
            return;
        }
        if let Some(data) = drive.data.as_deref() {
            let ok = fs.overwrite(t, st, self.disk_path[d].as_str(), data);
            serial(format_args!("disk {} save {}: {}", ['A', 'B'][d], if ok { "ok" } else { "FAILED" }, self.disk_path[d].name()));
        }
    }

    /// 프레임마다: 쓰기가 멎고 모터가 꺼진 뒤 2 초 지나면 저장
    pub fn save_tick(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, spc: &mut Spc1000) {
        for d in 0..2 {
            let Some(fdd) = spc.hw.fdd.as_deref_mut() else { return };
            if fdd.card.drive[d].dirty {
                fdd.card.drive[d].dirty = false;
                self.pending[d] = true;
                self.quiet[d] = 0;
            }
            if !self.pending[d] {
                continue;
            }
            self.quiet[d] += 1;
            // 모터를 끄지 않는 프로그램도 있어, 쓰기 없이 10 초가 지나면 모터가 돌아도 저장
            if (self.quiet[d] >= SAVE_AFTER && !fdd.card.motor) || self.quiet[d] >= 600 {
                self.save(t, fs, st.as_deref_mut(), spc, d);
            }
        }
    }

    pub fn flush(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, spc: &mut Spc1000) {
        for d in 0..2 {
            self.save(t, fs, st.as_deref_mut(), spc, d);
        }
    }

    pub fn menu_state<'a>(&'a self, spc: &Spc1000, paused: bool, volume: u8) -> ui::MenuState<'a> {
        let fdd = spc.hw.fdd.is_some();
        let disk = |d: usize| (self.disk_path[d].n > 0).then(|| self.disk_path[d].name());
        let mut st = ui::MenuState::default();
        st.paused = paused;
        st.vdp_unit = spc.hw.vdp.is_some();
        st.volume = volume;
        st.tape = (self.tape_len > 0).then(|| self.tape_name.name());
        st.disk = [disk(0), disk(1)];
        st.tape_busy = spc.hw.tape.motor;
        let motor = spc.hw.fdd.as_deref().is_some_and(|f| f.card.motor);
        st.disk_busy = [motor, motor];
        st.shortcuts = &[(ui::Action::StateSave, "F8"), (ui::Action::StateLoad, "F9"), (ui::Action::Reset, "F11"), (ui::Action::PowerOff, "F12")];
        st.disabled = match (fdd, self.tape_len > 0, disk(0).is_some(), disk(1).is_some()) {
            (false, _, _, _) => &[ui::Action::DiskInsert(0), ui::Action::DiskInsert(1), ui::Action::DiskEject(0), ui::Action::DiskEject(1)],
            (true, false, false, false) => &[ui::Action::TapeRewind, ui::Action::TapeEject, ui::Action::DiskEject(0), ui::Action::DiskEject(1)],
            (true, false, true, false) => &[ui::Action::TapeRewind, ui::Action::TapeEject, ui::Action::DiskEject(1)],
            (true, false, false, true) => &[ui::Action::TapeRewind, ui::Action::TapeEject, ui::Action::DiskEject(0)],
            (true, false, true, true) => &[ui::Action::TapeRewind, ui::Action::TapeEject],
            (true, true, false, false) => &[ui::Action::DiskEject(0), ui::Action::DiskEject(1)],
            (true, true, true, false) => &[ui::Action::DiskEject(1)],
            (true, true, false, true) => &[ui::Action::DiskEject(0)],
            (true, true, true, true) => &[],
        };
        st.machine = "삼성 SPC-1000";
        st
    }

    // ------------------------------------------------ 파일 고르기

    /// 파일 고르기를 열 때: 마지막 폴더(없어졌으면 루트)를 읽음
    pub fn open_folder(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, kind: Kind) {
        let last = match kind {
            Kind::Tape => self.tape_dir,
            Kind::Disk(_) => self.disk_dir,
        };
        self.folder = Path::join("", last.as_str()).unwrap_or(Path::EMPTY);
        if !self.read_folder(t, fs, st.as_deref_mut(), kind) {
            self.folder = Path::EMPTY;
            self.read_folder(t, fs, st, kind);
        }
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
    pub fn pick_key(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, spc: &mut Spc1000, picker: &mut ui::Picker, kind: Kind, key: ui::Key) -> bool {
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
                            self.insert_tape(t, fs, st.as_deref_mut(), spc, p);
                        }
                        Kind::Disk(d) => {
                            self.insert_disk(t, fs, st, spc, d, p);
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
