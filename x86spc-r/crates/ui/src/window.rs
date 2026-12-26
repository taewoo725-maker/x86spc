// made in Kim.T.W. 수정일 : 2026-12-26
//! 창 틀 (원본 `browse_ui.rs` `frame_px`·`bar`): 그림자 있는 둥근 카드, 네 색 줄 머리, 아래 키 칩 줄, 스크롤 막대

use crate::canvas::*;
use crate::font::{Face, Fonts};

pub(crate) struct Frame {
    pub x: u32,
    pub w: u32,
    /// 머리 아래 본문 윗변
    pub body_y: u32,
    /// 아래 키 줄의 윗변
    pub cmd_y: u32,
    /// 그린 곳 (그림자 포함)
    pub rect: Rect,
}

/// `wu`×`hu` = 1280×800 기준 크기의 창을 화면 가운데에. `right` = 머리 오른쪽 글, `hints` = (키, 설명)
#[allow(clippy::too_many_arguments)]
pub(crate) fn frame(
    c: &mut Canvas<'_>,
    f: &Fonts,
    k: Scale,
    wu: u32,
    hu: u32,
    title: &str,
    right: &str,
    hints: &[(&str, &str)],
) -> Frame {
    let p = |v: u32| k.p(v);
    let t = k.line();
    let (w, h) = (p(wu).min(c.width()), p(hu).min(c.height()));
    let (x, y) = ((c.width() - w) / 2, (c.height() - h) / 2);
    c.rrect(x + p(6), y + p(12), w, h, p(14), SHADOW);
    c.boxed(x, y, w, h, p(14), t, LINE, CARD);
    // 머리: 네 색 줄 · 제목 · 오른쪽 글
    let hh = p(52);
    for (i, col) in STRIPES.iter().enumerate() {
        c.rrect(
            x + p(24) + p(6 * i as u32),
            y + (hh - p(28)) / 2,
            p(4),
            p(28),
            p(2),
            *col,
        );
    }
    let (lx, lw) = (x + p(24), w.saturating_sub(p(48)));
    let tx = x + p(24 + 22 + 12);
    let rw = f.width(Face::Regular, right, p(12));
    let rx = (x + w).saturating_sub(p(24) + rw);
    f.draw(c, Face::Bold, tx, y, hh, title, p(17), TEXT, rx.saturating_sub(tx + p(12)));
    f.draw(c, Face::Regular, rx, y, hh, right, p(12), MUTED, rw + p(2));
    c.fill(lx, y + hh, lw, t, LINE);
    // 아래 키 줄
    let kh = p(28);
    let cmd_y = (y + h).saturating_sub(kh + p(18));
    c.fill(lx, cmd_y, lw, t, LINE);
    let mut kx = lx;
    let ky = cmd_y + p(9);
    for (key, desc) in hints {
        let kw = f.width(Face::Mono, key, p(11)) + p(16);
        let bh = p(20);
        c.rrect(kx, ky + (kh - bh) / 2, kw, bh, p(6), HEADBG);
        f.draw(c, Face::Mono, kx + p(8), ky + (kh - bh) / 2, bh, key, p(11), MUTED, kw);
        kx += kw + p(6);
        let room = (lx + lw).saturating_sub(kx);
        kx += f.draw(c, Face::Regular, kx, ky, kh, desc, p(12), MUTED, room) + p(16);
    }
    let (x1, y1) = (
        (x + w + p(6)).min(c.width()),
        (y + h + p(12)).min(c.height()),
    );
    Frame {
        x,
        w,
        body_y: y + hh + t,
        cmd_y,
        rect: Rect {
            x,
            y,
            w: x1 - x,
            h: y1 - y,
        },
    }
}

/// 스크롤 막대 (다 보이면 안 그림)
#[allow(clippy::too_many_arguments)]
pub(crate) fn scrollbar(
    c: &mut Canvas<'_>,
    k: Scale,
    x: u32,
    y: u32,
    h: u32,
    top: usize,
    vis: usize,
    total: usize,
) {
    if total <= vis {
        return;
    }
    let p = |v: u32| k.p(v);
    c.rrect(x, y, p(5), h, p(3), CHIP);
    let th = ((u64::from(h) * vis as u64 / total as u64) as u32)
        .max(p(24))
        .min(h);
    let ty = (u64::from(h - th) * top as u64 / (total - vis) as u64) as u32;
    c.rrect(x, y + ty, p(5), th, p(3), THUMB);
}
