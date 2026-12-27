// made in Kim.T.W. 수정일 : 2026-12-26
//! "X86SPC 정보" 창 (원본 `browse_ui.rs` `draw_about`): 네 색 줄 머리 띠 + 스크롤 본문. 본문에서 `# ` 로 시작하는 줄은 소제목.

use crate::Key;
use crate::canvas::*;
use crate::font::{Face, Fonts};
use crate::window::{frame, scrollbar};

/// 기본 본문
pub const ABOUT_TEXT: &str = "\
# 에뮬레이션
삼성 SPC-1000 (Z80A, MC6847, AY-3-8910, 카세트), SD-725 디스크, VDP-UNIT(TMS9918A)
삼성 SPC-1500, Sharp X1 · X1 turbo (YM2151: Nuked OPM, LGPL)

# 라이선스
X86SPC 는 GNU GPL v3 또는 그 이후 판으로 배포합니다. 아무 보증도 없습니다.
화면 글꼴: Inter, Noto Sans KR, JetBrains Mono (SIL Open Font License 1.1) - fonts 폴더의 라이선스 파일 참조.

made in Kim.T.W.";

/// 정보 창의 상태
#[derive(Clone, Copy, Debug, Default)]
pub struct About {
    scroll: usize,
}

/// 낱말 단위로 줄을 바꿔 `line(글, 소제목인가)` 에 넘긴다
fn wrap(f: &Fonts, text: &str, px: u32, width: u32, mut line: impl FnMut(&str, bool)) {
    for para in text.split('\n') {
        if let Some(h) = para.strip_prefix("# ") {
            line(h, true);
            continue;
        }
        let mut rest = para;
        loop {
            // 들어가는 데까지의 끝, 마지막 빈칸
            let (mut fit, mut space) = (rest.len(), None);
            for (i, ch) in rest.char_indices() {
                let end = i + ch.len_utf8();
                if i > 0 && f.width(Face::Regular, &rest[..end], px) > width {
                    fit = i;
                    break;
                }
                if ch == ' ' {
                    space = Some(i);
                }
            }
            if fit == rest.len() {
                line(rest, false);
                break;
            }
            let cut = space.filter(|&s| s > 0).unwrap_or(fit);
            line(&rest[..cut], false);
            rest = rest[cut..].trim_start_matches(' ');
            if rest.is_empty() {
                break;
            }
        }
    }
}

impl About {
    pub const fn new() -> Self {
        Self { scroll: 0 }
    }

    /// 돌려줌 = 창을 닫아야 하나 (Esc·Enter)
    pub fn key(&mut self, k: Key) -> bool {
        match k {
            Key::Esc | Key::Enter => return true,
            Key::Up => self.scroll = self.scroll.saturating_sub(1),
            Key::Down => self.scroll += 1,
            Key::PageUp => self.scroll = self.scroll.saturating_sub(8),
            Key::PageDown => self.scroll += 8,
            Key::Home => self.scroll = 0,
            Key::End => self.scroll = usize::MAX / 2,
            _ => {}
        }
        false
    }

    /// `version` 은 머리 띠의 판 번호 글, `text` 는 본문([`ABOUT_TEXT`]). 돌려줌 = 그린 사각형
    pub fn draw(&mut self, c: &mut Canvas<'_>, f: &Fonts, version: &str, text: &str) -> Rect {
        let k = Scale::of(c.width(), c.height());
        let p = |v: u32| k.p(v);
        let t = k.line();
        let fr = frame(c, f, k, 800, 520, "X86SPC 정보", "", &[("Esc", "닫기")]);
        let (x, w) = (fr.x + p(25), fr.w.saturating_sub(p(50)));
        let (y, h) = (fr.body_y + p(18), p(100));
        c.boxed(x, y, w, h, p(14), t, LINE, HEADBG);
        for (i, col) in STRIPES.iter().enumerate() {
            c.rrect(
                x + p(23) + p(13 * i as u32),
                y + (h - p(62)) / 2,
                p(9),
                p(62),
                p(4),
                *col,
            );
        }
        let tx = x + p(23 + 48 + 20);
        let tmax = (x + w).saturating_sub(tx + p(16));
        let mut nx = tx + f.draw(c, Face::Bold, tx, y + p(16), p(44), "X86", p(36), TEXT, tmax);
        nx += f.draw(c, Face::Bold, nx, y + p(16), p(44), "SPC", p(36), ACC, tmax);
        let vmax = (x + w).saturating_sub(nx + p(24));
        f.draw(c, Face::Regular, nx + p(12), y + p(27), p(28), version, p(12), MUTED, vmax);
        let sub = "x86 PC 에서 바로 켜지는 SPC-1000 · 1500 · X1";
        f.draw(c, Face::Regular, tx, y + p(62), p(24), sub, p(14), TEXT, tmax);
        // 본문
        let (by, bottom) = (y + h + p(16), fr.cmd_y.saturating_sub(p(10)));
        let (px, lh) = (p(14), p(25).max(1));
        let tw = w.saturating_sub(p(12));
        let vis = (bottom.saturating_sub(by) / lh).max(1) as usize;
        let mut total = 0usize;
        wrap(f, text, px, tw, |_, _| total += 1);
        self.scroll = self.scroll.min(total.saturating_sub(vis));
        let (mut n, top) = (0usize, self.scroll);
        wrap(f, text, px, tw, |s, head| {
            if n >= top && n < top + vis {
                let ly = by + (n - top) as u32 * lh;
                if head {
                    let hw = f.draw(c, Face::Bold, x, ly, lh, s, px, BLUE, tw);
                    c.fill(x + hw + p(12), ly + lh / 2, tw.saturating_sub(hw + p(12)), t, LINE);
                } else {
                    f.draw(c, Face::Regular, x, ly, lh, s, px, TEXT, tw);
                }
            }
            n += 1;
        });
        let bx = (fr.x + fr.w).saturating_sub(p(14));
        scrollbar(c, k, bx, by, bottom.saturating_sub(by), top, vis, total);
        fr.rect
    }
}
