// made in Kim.T.W. 수정일 : 2026-12-26
//! 파일 고르기 창 (원본 `browse.rs` 의 키·`browse_ui.rs` 의 모양). 목록은 부르는 쪽이 읽어 [`Entry`] 조각과 정렬 색인([`sort_entries`])으로 준다.
//!
//! 키: ↑↓ 이동 · ←→/PgUp/PgDn 쪽 넘김 · Home/End · Enter 열기·고르기 · Backspace 위 폴더 · Esc 취소 · 글자 = 그 글자로 시작하는 다음 이름

use crate::Key;
use crate::canvas::*;
use crate::font::{Face, Fonts};
use crate::window::{frame, scrollbar};
use core::fmt::Write;

/// 목록의 한 항목
#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    pub name: &'a str,
    pub is_dir: bool,
    pub size: u64,
}

/// 고르기 창이 알리는 일 (색인은 `entries` 의 것)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickEvent {
    None,
    /// 이 폴더로 들어간다 (새 목록을 읽고 [`Picker::reset`])
    Enter(usize),
    /// 위 폴더로
    Up,
    /// 이 파일을 골랐다
    Choose(usize),
    Cancel,
}

/// 창에 쓸 글과 목록
#[derive(Clone, Copy)]
pub struct PickerView<'a> {
    /// 창 제목 ("테이프 넣기" 등)
    pub title: &'a str,
    /// 지금 경로 (`\` 나 `/` 로 나눔, 빈 글 = 뿌리)
    pub path: &'a str,
    pub entries: &'a [Entry<'a>],
    /// [`sort_entries`] 가 채운 앞부분
    pub order: &'a [u16],
    /// 위 폴더가 있으면 맨 위에 ".." 줄
    pub has_parent: bool,
    /// 항목이 없을 때의 글
    pub empty: &'a str,
}

fn lower(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().flat_map(char::to_lowercase)
}

/// 폴더 먼저, 그 다음 이름 (대소문자 구분 없음). `order` 를 채우고 채운 수를 돌려준다 (`order` 가 짧으면 앞의 그 수만 대상)
pub fn sort_entries(entries: &[Entry<'_>], order: &mut [u16]) -> usize {
    let n = entries.len().min(order.len()).min(u16::MAX as usize);
    for (i, o) in order[..n].iter_mut().enumerate() {
        *o = i as u16;
    }
    order[..n].sort_unstable_by(|&a, &b| {
        let (x, y) = (&entries[usize::from(a)], &entries[usize::from(b)]);
        y.is_dir
            .cmp(&x.is_dir)
            .then_with(|| lower(x.name).cmp(lower(y.name)))
            .then_with(|| x.name.cmp(y.name))
            .then(a.cmp(&b))
    });
    n
}

/// 고른 줄이 보이게 맨 윗줄을 정한다
fn scroll(sel: usize, top: usize, vis: usize, n: usize) -> usize {
    let mut t = top.min(n.saturating_sub(vis));
    if sel < t {
        t = sel;
    }
    if sel >= t + vis {
        t = sel + 1 - vis;
    }
    t
}

/// 고르기 창의 상태 (줄 번호는 ".." 줄을 포함)
#[derive(Clone, Copy, Debug)]
pub struct Picker {
    sel: usize,
    top: usize,
    /// 마지막으로 그렸을 때 보인 줄 수 (쪽 넘김)
    vis: usize,
}

impl Default for Picker {
    fn default() -> Self {
        Self::new()
    }
}

impl Picker {
    pub const fn new() -> Self {
        Self {
            sel: 0,
            top: 0,
            vis: 10,
        }
    }

    /// 새 폴더를 열었을 때
    pub fn reset(&mut self) {
        self.sel = 0;
        self.top = 0;
    }

    /// 이름이 `name` 인 줄을 고른다 (위 폴더로 나온 뒤 있던 자리로)
    pub fn select(&mut self, v: &PickerView<'_>, name: &str) {
        let up = usize::from(v.has_parent);
        if let Some(i) = v
            .order
            .iter()
            .position(|&i| v.entries[usize::from(i)].name == name)
        {
            self.sel = i + up;
        }
    }

    /// 고른 항목의 색인 (".." 줄이거나 비었으면 `None`)
    pub fn selected(&self, v: &PickerView<'_>) -> Option<usize> {
        let i = self.sel.checked_sub(usize::from(v.has_parent))?;
        v.order.get(i).map(|&i| usize::from(i))
    }

    pub fn key(&mut self, k: Key, v: &PickerView<'_>) -> PickEvent {
        let up = usize::from(v.has_parent);
        let n = v.order.len() + up;
        let last = n.saturating_sub(1);
        self.sel = self.sel.min(last);
        let page = self.vis.max(1);
        match k {
            Key::Esc => return PickEvent::Cancel,
            Key::Backspace if v.has_parent => return PickEvent::Up,
            Key::Up => self.sel = self.sel.saturating_sub(1),
            Key::Down => self.sel = (self.sel + 1).min(last),
            Key::Left | Key::PageUp => self.sel = self.sel.saturating_sub(page),
            Key::Right | Key::PageDown => self.sel = (self.sel + page).min(last),
            Key::Home => self.sel = 0,
            Key::End => self.sel = last,
            Key::Enter if n > 0 => {
                return match self.selected(v) {
                    None => PickEvent::Up,
                    Some(i) if v.entries[i].is_dir => PickEvent::Enter(i),
                    Some(i) => PickEvent::Choose(i),
                };
            }
            Key::Char(ch) => {
                let want = ch.to_ascii_lowercase();
                let starts = |row: usize| {
                    row >= up
                        && v.entries[usize::from(v.order[row - up])]
                            .name
                            .bytes()
                            .next()
                            .is_some_and(|b| b.to_ascii_lowercase() == want)
                };
                if let Some(row) = (1..=n).map(|d| (self.sel + d) % n).find(|&r| starts(r)) {
                    self.sel = row;
                }
            }
            _ => {}
        }
        self.top = scroll(self.sel, self.top, page, n);
        PickEvent::None
    }

    /// 창을 화면 가운데에 그린다. 돌려줌 = 그린 사각형
    pub fn draw(&mut self, c: &mut Canvas<'_>, f: &Fonts, v: &PickerView<'_>) -> Rect {
        let k = Scale::of(c.width(), c.height());
        let p = |v: u32| k.p(v);
        let t = k.line();
        let mut count = Text::new();
        let _ = write!(count, "{}개 항목", v.order.len());
        let hints: &[(&str, &str)] = &[("A-Z", "이름 찾기"), ("Esc", "취소")];
        let fr = frame(c, f, k, 800, 520, v.title, count.as_str(), hints);
        let (lx, lw) = (fr.x + p(24), fr.w.saturating_sub(p(48)));
        // 경로 줄: 마지막 조각만 호박색 굵게
        let (py, ph) = (fr.body_y, p(34));
        let end = lx + lw;
        let mut rx = lx + p(4);
        rx += f.draw(c, Face::Regular, rx, py, ph, "드라이브", p(13), MUTED, lw);
        let parts = || v.path.split(['\\', '/']).filter(|s| !s.is_empty());
        let total = parts().count();
        // 다 안 들어가면 앞 조각부터 빼고 "…"
        let need = |from: usize| {
            parts()
                .enumerate()
                .skip(from)
                .map(|(i, s)| {
                    let face = if i + 1 == total { Face::Semi } else { Face::Regular };
                    f.width(face, s, p(13)) + p(16) + f.width(Face::Regular, "›", p(13))
                })
                .sum::<u32>()
        };
        let mut from = 0;
        while from + 1 < total && rx + need(from) + p(40) > end {
            from += 1;
        }
        let dots = (from > 0).then_some("…");
        let shown = dots.into_iter().chain(parts().skip(from));
        let n_shown = total - from + usize::from(from > 0);
        for (i, part) in shown.enumerate() {
            if rx + p(40) >= end {
                break;
            }
            rx += p(8);
            rx += f.draw(c, Face::Regular, rx, py, ph, "›", p(13), FAINT, p(20));
            rx += p(8);
            let last = i + 1 == n_shown;
            rx += f.draw(
                c,
                if last { Face::Semi } else { Face::Regular },
                rx,
                py,
                ph,
                part,
                p(13),
                if last { ACC } else { TEXT },
                end.saturating_sub(rx),
            );
        }
        c.fill(lx, py + ph, lw, t, LINE);
        // 목록: 줄 31, 고른 줄 호박색, 앞에 색 네모
        let area_y = py + ph + t + p(6);
        let rh = p(31).max(1);
        let up = usize::from(v.has_parent);
        let n = v.order.len() + up;
        let vis = (fr.cmd_y.saturating_sub(area_y + p(6)) / rh).max(1) as usize;
        self.vis = vis;
        self.sel = self.sel.min(n.saturating_sub(1));
        self.top = scroll(self.sel, self.top, vis, n);
        let (bx, bw) = (fr.x + p(12), fr.w.saturating_sub(p(24)));
        let colr = (fr.x + fr.w).saturating_sub(p(36));
        let size_w = f.width(Face::Mono, "00000 KB", p(12));
        for row in self.top..n.min(self.top + vis) {
            let ry = area_y + (row - self.top) as u32 * rh;
            let e = match row.checked_sub(up) {
                None => Entry {
                    name: "..",
                    is_dir: true,
                    size: 0,
                },
                Some(i) => v.entries[usize::from(v.order[i])],
            };
            let sel = row == self.sel;
            if sel {
                c.rrect(bx, ry, bw, rh, p(9), ACC);
            }
            let (fg, sub) = if sel { (ON_ACC, ON_ACC) } else { (TEXT, MUTED) };
            let sq = p(14);
            let mark = if sel {
                ON_ACC
            } else if e.is_dir {
                FOLDER
            } else {
                FILE
            };
            c.rrect(bx + p(12), ry + (rh - sq) / 2, sq, sq, p(4), mark);
            let nx = bx + p(12) + sq + p(10);
            let face = if sel { Face::Semi } else { Face::Regular };
            let name_end = if e.is_dir {
                colr.saturating_sub(p(20))
            } else {
                colr.saturating_sub(size_w + p(10))
            };
            f.draw(c, face, nx, ry, rh, e.name, p(14), fg, name_end.saturating_sub(nx));
            if e.is_dir {
                f.draw(c, face, colr.saturating_sub(p(8)), ry, rh, "›", p(14), sub, p(12));
            } else if e.size != u64::MAX {
                // u64::MAX = 크기 없는 줄 (키 편집 목록)
                let mut s = Text::new();
                let _ = if e.size < 1024 {
                    write!(s, "{} B", e.size)
                } else {
                    write!(s, "{} KB", e.size.div_ceil(1024))
                };
                let sw = f.width(Face::Mono, s.as_str(), p(12));
                let sx = colr.saturating_sub(sw);
                f.draw(c, Face::Mono, sx, ry, rh, s.as_str(), p(12), sub, sw + p(2));
            }
        }
        if v.order.is_empty() {
            let ey = area_y + up as u32 * rh;
            f.draw(c, Face::Regular, lx, ey, rh, v.empty, p(14), MUTED, lw);
        }
        scrollbar(
            c,
            k,
            (fr.x + fr.w).saturating_sub(p(10)),
            area_y,
            vis as u32 * rh,
            self.top,
            vis,
            n,
        );
        fr.rect
    }
}

/// 짧은 글 만들기 (힙 없이)
struct Text {
    b: [u8; 40],
    n: usize,
}

impl Text {
    fn new() -> Self {
        Self { b: [0; 40], n: 0 }
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

impl Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.n + s.len();
        self.b
            .get_mut(self.n..end)
            .ok_or(core::fmt::Error)?
            .copy_from_slice(s.as_bytes());
        self.n = end;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn e(name: &str, is_dir: bool) -> Entry<'_> {
        Entry {
            name,
            is_dir,
            size: 10,
        }
    }

    const LIST: [Entry<'static>; 6] = [
        e("b.tap", false),
        e("zdir", true),
        e("Alpha.tap", false),
        e("Adir", true),
        e("alien.tap", false),
        e("게임.tap", false),
    ];

    fn view<'a>(order: &'a [u16], has_parent: bool) -> PickerView<'a> {
        PickerView {
            title: "t",
            path: "",
            entries: &LIST,
            order,
            has_parent,
            empty: "",
        }
    }

    #[test]
    fn sort_dirs_first_ignoring_case() {
        let mut o = [0u16; 8];
        let n = sort_entries(&LIST, &mut o);
        let names: Vec<_> = o[..n].iter().map(|&i| LIST[usize::from(i)].name).collect();
        assert_eq!(names, ["Adir", "zdir", "alien.tap", "Alpha.tap", "b.tap", "게임.tap"]);
        let mut short = [0u16; 2];
        assert_eq!(sort_entries(&LIST, &mut short), 2);
    }

    #[test]
    fn move_enter_up_choose_cancel() {
        let mut o = [0u16; 8];
        let n = sort_entries(&LIST, &mut o);
        let v = view(&o[..n], true);
        let mut p = Picker::new();
        assert_eq!(p.key(Key::Enter, &v), PickEvent::Up); // ".."
        p.key(Key::Down, &v);
        assert_eq!(p.key(Key::Enter, &v), PickEvent::Enter(3));
        p.key(Key::End, &v);
        assert_eq!(p.key(Key::Enter, &v), PickEvent::Choose(5));
        p.key(Key::Down, &v);
        assert_eq!(p.selected(&v), Some(5));
        p.key(Key::Home, &v);
        assert_eq!(p.selected(&v), None);
        assert_eq!(p.key(Key::Backspace, &v), PickEvent::Up);
        assert_eq!(p.key(Key::Esc, &v), PickEvent::Cancel);
        let root = view(&o[..n], false);
        assert_eq!(p.key(Key::Backspace, &root), PickEvent::None);
        p.select(&root, "b.tap");
        assert_eq!(p.selected(&root), Some(0));
    }

    #[test]
    fn letter_jumps_to_next_match_and_wraps() {
        let mut o = [0u16; 8];
        let n = sort_entries(&LIST, &mut o);
        let v = view(&o[..n], true);
        let mut p = Picker::new();
        let at = |p: &Picker| LIST[p.selected(&v).unwrap()].name;
        for want in ["Adir", "alien.tap", "Alpha.tap", "Adir"] {
            p.key(Key::Char(b'a'), &v);
            assert_eq!(at(&p), want);
        }
        p.key(Key::Char(b'q'), &v);
        assert_eq!(at(&p), "Adir");
    }

    #[test]
    fn paging_keeps_selection_visible_and_empty_list_is_safe() {
        let mut o = [0u16; 8];
        let n = sort_entries(&LIST, &mut o);
        let v = view(&o[..n], false);
        let mut p = Picker::new();
        p.vis = 3;
        p.key(Key::PageDown, &v);
        assert_eq!((p.sel, p.top), (3, 1));
        p.key(Key::Right, &v);
        assert_eq!((p.sel, p.top), (5, 3));
        p.key(Key::PageUp, &v);
        assert_eq!((p.sel, p.top), (2, 2));
        let empty = view(&[], false);
        let mut p = Picker::new();
        for k in [Key::Enter, Key::Down, Key::Char(b'a'), Key::End] {
            assert_eq!(p.key(k, &empty), PickEvent::None);
        }
    }
}
