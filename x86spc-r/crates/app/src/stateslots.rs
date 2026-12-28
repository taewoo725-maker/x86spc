//! 상태 여러 자리: `\States\SNNNN_kk.STA` (NNNN = 번호, kk = 기종) 를 골라 불러오는 창. F8/F9 의 빠른 저장 파일도 함께 보임.
//! 번호가 클수록 새것 (파일에 시각을 찍지 않으므로 번호로 차례를 둠). C 판 `fe_state.inc` 의 `stateNNNN.sta` 목록에 해당.

use core::fmt::Write;

use hal::BspToken;

use crate::machine::Kind;
use crate::usbfs::Fs;

const DIR: &str = "States";
/// 파일 이름 속 기종 표시 (`Kind` 차례)
const CODE: [&str; 4] = ["10", "15", "X1", "XT"];
/// 목록에 보이는 자리 수 (C 판과 같음, 넘치면 새것만)
const SLOTS: usize = 64;
const N: usize = SLOTS + Kind::ALL.len();
const ROW: usize = 64;
const MAX_NUM: u16 = 9999;

#[derive(Clone, Copy)]
pub struct Slot {
    pub kind: Kind,
    /// 0 = 빠른 저장
    num: u16,
}

/// 파일 경로
pub struct Path {
    b: [u8; 32],
    n: usize,
}

impl Path {
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

struct Line<'a>(&'a mut [u8], usize);
impl Write for Line<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let e = self.1 + s.len();
        self.0.get_mut(self.1..e).ok_or(core::fmt::Error)?.copy_from_slice(s.as_bytes());
        self.1 = e;
        Ok(())
    }
}

impl Slot {
    pub fn path(self) -> Path {
        let mut p = Path { b: [0; 32], n: 0 };
        let mut l = Line(&mut p.b, 0);
        let _ = if self.num == 0 { l.write_str(self.kind.state_path()) } else { write!(l, "{DIR}\\S{:04}_{}.STA", self.num, CODE[self.kind.index()]) };
        p.n = l.1;
        p
    }
}

/// `SNNNN_kk.STA` → 자리
fn parse(name: &str) -> Option<Slot> {
    let b = name.as_bytes();
    if b.len() != 12 || !b[0].eq_ignore_ascii_case(&b'S') || b[5] != b'_' || !b[8..].eq_ignore_ascii_case(b".STA") || !b[1..5].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let num = b[1..5].iter().fold(0u16, |a, &d| a * 10 + u16::from(d - b'0'));
    let kind = CODE.iter().position(|c| b[6..8].eq_ignore_ascii_case(c.as_bytes()))?;
    (num > 0).then(|| Slot { kind: Kind::from_index(kind), num })
}

/// 새 자리 (가장 큰 번호 다음). 폴더를 못 읽었거나 번호를 다 썼으면 `None`
pub fn next(t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>, kind: Kind) -> Option<Slot> {
    let mut top = 0;
    // 폴더가 없으면(처음) 만들고 1 번. 못 읽은 채 1 번을 쓰면 있는 것을 덮음
    let listed = fs.list_or_make(t, st, DIR, &mut |name, dir, _| {
        if let Some(s) = parse(name).filter(|_| !dir) {
            top = top.max(s.num);
        }
    });
    (listed && top < MAX_NUM).then(|| Slot { kind, num: top + 1 })
}

pub enum Event {
    None,
    Close,
    Load(Slot),
}

pub struct Slots {
    slot: [Slot; N],
    text: [[u8; ROW]; N],
    len: [usize; N],
    order: [u16; N],
    n: usize,
    picker: ui::Picker,
}

impl Slots {
    pub fn new(t: &BspToken) -> Option<&'static mut Self> {
        let mem = hal::uefi::alloc_pages(t, core::mem::size_of::<Self>(), false)?;
        let p = mem.as_mut_ptr().cast::<Self>();
        // SAFETY: 0 으로 채운 새 영역. 고르기 상태와 자리(열거형)만 다시 쓰고 나머지는 0 이 올바른 값
        unsafe {
            core::ptr::addr_of_mut!((*p).picker).write(ui::Picker::new());
            core::ptr::addr_of_mut!((*p).slot).write([Slot { kind: Kind::Spc1000, num: 0 }; N]);
            Some(&mut *p)
        }
    }

    /// 창을 열 때: 폴더를 읽음. 빠른 저장이 위, 그 아래 새것부터
    pub fn open(&mut self, t: &BspToken, fs: &mut Fs, st: Option<&mut io_boot::Storage>) {
        let mut quick = [false; 4];
        let mut found = [Slot { kind: Kind::Spc1000, num: 0 }; SLOTS];
        let mut count = 0;
        fs.list(t, st, DIR, &mut |name, dir, _| {
            if dir {
                return;
            }
            if let Some(k) = Kind::ALL.iter().find(|k| k.state_path().rsplit('\\').next().is_some_and(|q| q.eq_ignore_ascii_case(name))) {
                quick[k.index()] = true;
            } else if let Some(s) = parse(name) {
                if count < SLOTS {
                    found[count] = s;
                    count += 1;
                } else if let Some(old) = found.iter_mut().min_by_key(|x| x.num).filter(|x| x.num < s.num) {
                    *old = s;
                }
            }
        });
        found[..count].sort_unstable_by(|a, b| b.num.cmp(&a.num));
        self.n = 0;
        for k in Kind::ALL {
            if quick[k.index()] {
                self.add(Slot { kind: k, num: 0 });
            }
        }
        for &s in &found[..count] {
            self.add(s);
        }
        self.picker = ui::Picker::new();
    }

    fn add(&mut self, s: Slot) {
        let i = self.n;
        let mut l = Line(&mut self.text[i], 0);
        let _ = if s.num == 0 { write!(l, "빠른 저장   {}", s.kind.name()) } else { write!(l, "{:04}        {}", s.num, s.kind.name()) };
        self.len[i] = l.1;
        self.slot[i] = s;
        self.order[i] = i as u16;
        self.n += 1;
    }

    fn entries(&self) -> [ui::Entry<'_>; N] {
        core::array::from_fn(|i| ui::Entry { name: core::str::from_utf8(&self.text[i][..self.len[i]]).unwrap_or("?"), is_dir: false, size: u64::MAX })
    }

    pub fn key(&mut self, k: ui::Key) -> Event {
        let mut picker = self.picker;
        let event = {
            let entries = self.entries();
            picker.key(k, &view(&entries[..self.n], &self.order[..self.n]))
        };
        self.picker = picker;
        match event {
            ui::PickEvent::Choose(i) => Event::Load(self.slot[i]),
            ui::PickEvent::Cancel => Event::Close,
            _ => Event::None,
        }
    }

    pub fn draw(&mut self, c: &mut ui::Canvas, f: &ui::Fonts) {
        let mut picker = self.picker;
        {
            let entries = self.entries();
            picker.draw(c, f, &view(&entries[..self.n], &self.order[..self.n]));
        }
        self.picker = picker;
    }
}

fn view<'a>(entries: &'a [ui::Entry<'a>], order: &'a [u16]) -> ui::PickerView<'a> {
    ui::PickerView { title: "상태 불러오기", path: "Enter 불러오기 · Esc 닫기", entries, order, has_parent: false, empty: "저장해 둔 상태가 없습니다" }
}
