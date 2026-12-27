//! 키 편집기: SPC 키 목록에서 고르고, 다음에 누른 PC 키를 건다.

use core::fmt::Write;

use hal::BspToken;

use crate::keys::{Keymap, keys_of, pc_name, set1_of_hid};

const ROW: usize = 64;
/// 줄 수 한도: 맨 위 줄(모두 처음대로) + 가장 긴 키 목록(X1)
const N: usize = 112;
const _: () = assert!(crate::keys::KEYS_X1.len() < N);

pub enum Event {
    None,
    Close,
    /// 이 SPC 키에 걸 PC 키를 기다림
    Wait(usize),
}

pub struct KeyEditor {
    text: [[u8; ROW]; N],
    len: [usize; N],
    order: [u16; N],
    /// 지금 기종의 줄 수
    n: usize,
    picker: ui::Picker,
}

struct Line<'a>(&'a mut [u8; ROW], usize);
impl Write for Line<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let e = self.1 + s.len();
        self.0.get_mut(self.1..e).ok_or(core::fmt::Error)?.copy_from_slice(s.as_bytes());
        self.1 = e;
        Ok(())
    }
}

impl KeyEditor {
    pub fn new(t: &BspToken) -> Option<&'static mut Self> {
        let mem = hal::uefi::alloc_pages(t, core::mem::size_of::<Self>(), false)?;
        let p = mem.as_mut_ptr().cast::<Self>();
        // SAFETY: 0 으로 채운 새 영역. 고르기 상태만 다시 쓰고 나머지는 0 이 올바른 값
        unsafe {
            core::ptr::addr_of_mut!((*p).picker).write(ui::Picker::new());
            Some(&mut *p)
        }
    }

    fn refresh(&mut self, map: &Keymap) {
        let mut l = Line(&mut self.text[0], 0);
        let _ = l.write_str("(모두 처음 배열로)");
        self.len[0] = l.1;
        let keys = keys_of(map.kind);
        self.n = keys.len() + 1;
        for (i, &(name, row, bit)) in keys.iter().enumerate() {
            let mut l = Line(&mut self.text[i + 1], 0);
            let _ = write!(l, "{name:<8} ←  ");
            let mut first = true;
            for c in map.codes(row, bit) {
                let _ = write!(l, "{}{}", if first { "" } else { ", " }, pc_name(c));
                first = false;
            }
            if first {
                let _ = l.write_str("(없음)");
            }
            if map.changed(row, bit) {
                let _ = l.write_str("  *");
            }
            self.len[i + 1] = l.1;
        }
        for (i, o) in self.order.iter_mut().enumerate() {
            *o = i as u16;
        }
    }

    pub fn open(&mut self, map: &Keymap) {
        self.picker = ui::Picker::new();
        self.refresh(map);
    }

    fn entries(&self) -> [ui::Entry<'_>; N] {
        core::array::from_fn(|i| ui::Entry { name: core::str::from_utf8(&self.text[i][..self.len[i]]).unwrap_or("?"), is_dir: false, size: u64::MAX })
    }

    pub fn key(&mut self, map: &mut Keymap, k: ui::Key) -> Event {
        let mut picker = self.picker;
        let event = {
            let entries = self.entries();
            picker.key(k, &view(&entries[..self.n], &self.order[..self.n]))
        };
        self.picker = picker;
        match event {
            ui::PickEvent::Choose(0) => {
                map.reset_current();
                self.refresh(map);
                Event::None
            }
            ui::PickEvent::Choose(i) => Event::Wait(i - 1),
            ui::PickEvent::Cancel => Event::Close,
            _ => Event::None,
        }
    }

    /// 기다리던 중 눌린 키 (HID)
    pub fn pressed(&mut self, map: &mut Keymap, key: usize, hid: u8) {
        let (_, row, bit) = keys_of(map.kind)[key];
        match hid {
            0x29 => {}                       // Esc: 취소
            0x4C => map.restore(row, bit),   // Del: 처음대로
            0x41..=0x45 => {}                // F8~F12 는 메뉴가 씀
            _ => {
                let c = set1_of_hid(hid);
                if c != 0 {
                    map.assign(row, bit, &[c]);
                }
            }
        }
        self.refresh(map);
    }

    pub fn draw(&mut self, c: &mut ui::Canvas, f: &ui::Fonts) {
        let mut picker = self.picker;
        {
            let entries = self.entries();
            picker.draw(c, f, &view(&entries[..self.n], &self.order[..self.n]));
        }
        self.picker = picker;
    }

    pub fn draw_wait(&mut self, c: &mut ui::Canvas, f: &ui::Fonts, kind: usize, key: usize) {
        self.draw(c, f);
        let mut b = [0u8; 256];
        let mut at = 0;
        for s in ["# 키 바꾸기: ", keys_of(kind)[key].0, "\n새 PC 키를 누르세요.\nEsc 취소 · Del 처음대로"] {
            b[at..at + s.len()].copy_from_slice(s.as_bytes());
            at += s.len();
        }
        let mut about = ui::About::new();
        about.draw(c, f, env!("CARGO_PKG_VERSION"), core::str::from_utf8(&b[..at]).unwrap_or(""));
    }
}

fn view<'a>(entries: &'a [ui::Entry<'a>], order: &'a [u16]) -> ui::PickerView<'a> {
    ui::PickerView { title: "키 편집  (SPC 키 ← PC 키)", path: "Enter 바꾸기 · Esc 닫기", entries, order, has_parent: false, empty: "" }
}
