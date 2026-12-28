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

/// 도움말 본문 (C 판 `help.h` 를 이 판의 키·메뉴에 맞춤)
pub const HELP_TEXT: &str = "\
# 바로 가기 키
F7 일시정지 · F8 빠른 저장 · F9 빠른 불러오기
F10 메뉴 열기·닫기 · F11 리셋 · F12 전원 끄기
PrtSc 화면 저장 · 왼 Shift+F7 소리 저장 시작·멈춤

# 메뉴와 창
↑↓ 고르기 · → Enter 열기 · ← Esc 한 단계 닫기
목록에서는 글자 키로 그 글자로 시작하는 줄에 가고, PgUp·PgDn·Home·End 로 넘깁니다. Backspace 는 위 폴더.
메뉴와 창이 열려 있으면 기계는 멈춥니다 (믹서·시스템 보기는 계속 돎).

# 파일 메뉴
카세트, 새 테이프(X1), 디스크, 하드 디스크 넣기·빼기(X1 turbo), 빠른 저장·불러오기, 상태 저장(새 자리)·불러오기(목록), 화면 저장, 소리 저장, SPC 리부팅, PC 리부팅, 전원 끄기.

# 실행·옵션·도움말 메뉴
리셋, 일시정지, X1 앞면 단추, 기종(SPC-1000 · 1500 · X1 · X1 turbo), VDP-UNIT(SPC-1000), 음량, 속도, 테이프·디스크 빠르게 읽기, 모니터 색, 스캔라인, 화면 비율, 전체화면 스크린샷, 믹서, 조이스틱, 키 편집, 시스템 보기, 본체 스위치, 도움말, 정보.

# 화면·소리 저장
화면은 \\Screenshots 폴더에 PNG, 소리는 \\Audio 폴더에 WAV 로 남습니다. '전체화면 스크린샷'을 켜면 보이는 화면 그대로 저장합니다.

# 설정과 저장
바꾼 설정은 메뉴와 창을 모두 닫으면 저장됩니다. USB 에 쓰지 못하면 알림이 뜨고 나중에 다시 씁니다.

# 상태 저장
빠른 저장은 기종마다 한 자리, 상태 저장은 누를 때마다 \\States 폴더에 새 자리를 만듭니다. 다른 기종의 상태를 고르면 그 기종으로 바꾸고, 저장할 때 넣었던 테이프·디스크도 다시 넣습니다.
디스크·테이프의 내용은 상태에 담지 않습니다.

# 카세트 창
Enter 고르기 · F3 되감기 · F4 꺼내기 · Esc 돌아가기

# 디스크 창
Enter 디스크 넣기 · F1 최근 파일 · F2 쓰기 보호 · F3 zip 안의 다음 디스크 · F4 꺼내기 · F5 리셋하고 실행

# SPC-1000 키보드
Shift = SHIFT, Ctrl = CTRL, 왼 Alt = GRAPH, ScrollLock = BREAK, End = IPL, PC 의 = 키는 ^. 켤 때 B 를 누르고 있으면 BASIC.

# SPC-1500 · X1 키보드
Tab, CapsLock, Home, Delete, 방향키를 그대로 씁니다. 왼 Alt = GRAPH, 오른 Alt = 한글, ScrollLock = BREAK. X1 은 숫자패드도 씁니다.

# 키 편집
옵션 → 키 편집: SPC 키를 고르고 Enter, 그다음 PC 키를 누릅니다. Del 은 그 키만 처음대로, 맨 윗줄은 모두 처음대로. 바꾼 키는 기종마다 따로 저장됩니다.

# 게임패드
Start = 메뉴, Select = 일시정지. 배치는 옵션 → 조이스틱.";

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
    /// 도움말 창: 머리 띠 없이 본문([`HELP_TEXT`])만
    pub fn draw_help(&mut self, c: &mut Canvas<'_>, f: &Fonts) -> Rect {
        let k = Scale::of(c.width(), c.height());
        let p = |v: u32| k.p(v);
        let fr = frame(c, f, k, 800, 560, "X86SPC 도움말", "", &[("↑↓", "넘기기"), ("Esc", "닫기")]);
        let (x, w) = (fr.x + p(25), fr.w.saturating_sub(p(50)));
        self.body(c, f, k, (x, w, fr.body_y + p(14), fr.cmd_y.saturating_sub(p(10))), fr.x + fr.w, HELP_TEXT);
        fr.rect
    }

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
        self.body(c, f, k, (x, w, y + h + p(16), fr.cmd_y.saturating_sub(p(10))), fr.x + fr.w, text);
        fr.rect
    }

    /// 스크롤 본문. `at` = (왼쪽, 폭, 위, 아래), `right` = 창의 오른쪽 끝
    fn body(&mut self, c: &mut Canvas<'_>, f: &Fonts, k: Scale, at: (u32, u32, u32, u32), right: u32, text: &str) {
        let p = |v: u32| k.p(v);
        let t = k.line();
        let (x, w, by, bottom) = at;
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
        let bx = right.saturating_sub(p(14));
        scrollbar(c, k, bx, by, bottom.saturating_sub(by), top, vis, total);
    }
}
