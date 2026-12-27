//! 조이스틱 창 — X86MSX(NEWmsx `shell/src/inputwin.rs`)의 입력 장치 창에서 조이스틱 탭만. 색은 X86SPC 것.
//! 마우스·터치패드 탭은 없음 (이 에뮬레이터의 기종에는 마우스가 없음).
//!
//! 포트 1·2 연결(없음 · 키보드 · 게임패드 1 · 게임패드 2), 키보드 조이스틱 키 6 개씩(Enter 로 고른 뒤 누르는 키로 바꿈).
//! 위쪽 시험 칸에 누른 것이 그림으로 보임([`InputWin::tick`], 그 칸만 다시 그림: [`InputWin::draw_test`]).

use crate::Key;
use crate::canvas::{ACC, BLUE, CARD, CHIP, FAINT, HEADBG, LINE, MUTED, OK, ON_ACC, RAIL, RED, SHADOW, THUMB, TEXT};
use crate::canvas::{Canvas, Rgb, Scale};
use crate::font::{Face, Fonts};
use crate::joyin::{self, Joy};
use crate::mswin::{boxed, rect, rrect, window};
use crate::uimix as um;

/// 게임패드 비트 (`usb_host::hidpad` 와 같음)
pub const PAD_UP: u8 = 0x01;
pub const PAD_DOWN: u8 = 0x02;
pub const PAD_LEFT: u8 = 0x04;
pub const PAD_RIGHT: u8 = 0x08;
pub const PAD_A: u8 = 0x10;
pub const PAD_B: u8 = 0x20;
pub const PAD_START: u8 = 0x40;
pub const PAD_SELECT: u8 = 0x80;
const FACE_A: u8 = 0x01;
const FACE_B: u8 = 0x02;
const FACE_X: u8 = 0x04;
const FACE_Y: u8 = 0x08;

/// 화면 글 (X86MSX `lang_tab.rs` 의 한국어, "MSX" 는 "기계" 로)
#[allow(non_upper_case_globals, non_snake_case)]
mod S {
    pub const InputSet: &str = "조이스틱";
    pub const InputHelp: [(&str, &str); 3] = [("↑/↓", "고르기"), ("←/→", "바꾸기"), ("Esc", "닫기")];
    pub const InTestJoy: &str = "시험 - 조이스틱의 방향과 단추를 눌러 보세요";
    pub const InPadOn: &str = "연결됨: {}";
    pub const InPadOff: &str = "게임패드가 연결되어 있지 않습니다";
    pub const InConnect: &str = "연결";
    pub const InMapDir: &str = "십자키, 왼쪽 스틱 = 방향";
    pub const InMsxRead: &str = "기계가 지금 읽는 값 (포트 {})";
    pub const JoyNone: &str = "없음";
    pub const JoyKeys: &str = "키보드";
    pub const JoyPad1: &str = "게임패드 1";
    pub const JoyPad2: &str = "게임패드 2";
    pub const PadNone: &str = "(연결 안 됨)";
    pub const JoyUp: &str = "위";
    pub const JoyDown: &str = "아래";
    pub const JoyLeft: &str = "왼쪽";
    pub const JoyRight: &str = "오른쪽";
    pub const JoyBa: &str = "버튼 A";
    pub const JoyBb: &str = "버튼 B";
    pub const JoyPress: &str = "키를 누르세요...";
    pub const Port1: &str = "포트 1";
    pub const Port2: &str = "포트 2";
    pub const JoyNote: &str = "'키보드' = 버튼마다 키 지정, '게임패드' = USB 패드 (UEFI 부팅)";
}

fn tr(s: &str) -> &str {
    s
}

/// 창이 바꾸는 설정
#[derive(Debug, Clone, Copy)]
pub struct InputState {
    pub joy: Joy,
}

impl InputState {
    /// 처음 값: 포트 1 = 게임패드 1, 포트 2 = 없음
    pub const fn new() -> Self {
        Self { joy: Joy::new() }
    }

    /// 설정 파일 줄 (X86MSX 와 같은 이름). 이 모음의 키였으면 참
    pub fn parse(&mut self, k: &str, v: &str) -> bool {
        match k {
            "Joy1" | "Joy2" => self.joy.mode[usize::from(k == "Joy2")] = v.parse().ok().filter(|&n| n <= 3).unwrap_or(0),
            "Joy1Keys" | "Joy2Keys" => {
                self.joy.load_keys(usize::from(k == "Joy2Keys"), v);
            }
            _ => return false,
        }
        true
    }

    pub fn write(&self, w: &mut dyn core::fmt::Write) -> core::fmt::Result {
        for p in 0..2 {
            let keys = self.joy.keys_text(p);
            write!(w, "Joy{0}={1}\r\nJoy{0}Keys={2}\r\n", p + 1, self.joy.mode[p], core::str::from_utf8(&keys).unwrap_or(""))?;
        }
        Ok(())
    }
}

/// 창을 그릴 때 바깥에서 알려 주는 것
#[derive(Debug, Clone, Copy, Default)]
pub struct Env {
    /// 게임패드 1·2 가 연결돼 있으면 그 이름
    pub pad: [Option<&'static str>; 2],
}

/// 시험 칸에 보일 지금 입력 (프레임마다 바깥에서 알려 줌)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Probe {
    /// 보여 주는 패드의 지금 `PAD_*` 비트 (`None` = 패드 없음)
    pub pad: Option<u8>,
    /// 그 패드의 앞 단추 넷 (`hidpad::FACE_*`, 0 = 안 누름 또는 모름)
    pub face: u8,
    /// 보여 주는 MSX 조이스틱 포트(0·1)와 MSX 가 읽을 값
    pub port: u8,
    pub value: u8,
}

/// 키 하나의 결과
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InEvent {
    None,
    /// 값이 바뀌었다
    Changed,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Head,
    Port(usize),
    Key(usize, usize),
}

const MAX_ROWS: usize = 24;
/// X86SPC 색
const PANEL: Rgb = SHADOW;
const EDGE: Rgb = LINE;
const OFF: Rgb = CHIP;
const LIT: Rgb = ACC;
const DARK: Rgb = ON_ACC;
const GREEN: Rgb = OK;
/// 시험 칸을 다시 그리는 가장 짧은 간격 (ms)
const DRAW_MS: u32 = 33;

/// 시험 칸에 지금 그려야 할 것
#[derive(Clone, Copy)]
struct Vis {
    drawn_at: u32,
    pending: bool,
    p: Probe,
}

impl Vis {
    const fn new() -> Self {
        Self { drawn_at: 0, pending: false, p: Probe { pad: None, face: 0, port: 0, value: 0 } }
    }
}

pub struct InputWin {
    pub sel: usize,
    top: usize,
    /// 키를 잡는 중인 (포트, 키 번호) — 다음에 누르는 PC 키가 그 자리의 키가 된다 (9.0.23 `joy_cap`)
    pub cap: Option<(usize, usize)>,
    vis: Vis,
    /// 마지막으로 그린 시험 칸 자리 `(x, y, w, h)` (화면 점)
    test_at: (u32, u32, u32, u32),
}

impl Default for InputWin {
    fn default() -> Self {
        Self::new()
    }
}

impl InputWin {
    pub const fn new() -> Self {
        Self { sel: 0, top: 0, cap: None, vis: Vis::new(), test_at: (0, 0, 0, 0) }
    }

    /// 시험 칸이 보여 줄 포트: 고른 줄이 포트 2 쪽이면 포트 2, 아니면 포트 1
    pub fn shown_port(&self, st: &InputState) -> usize {
        let (rows, n) = self.rows(st);
        match rows.get(self.sel.min(n.saturating_sub(1))) {
            Some(Row::Port(p) | Row::Key(p, _)) => *p,
            _ => 0,
        }
    }

    /// 프레임마다: 새 입력을 시험 칸에 반영한다. 그림이 바뀌어 다시 그릴 때가 됐으면 `true`
    pub fn tick(&mut self, p: Probe, now_ms: u32) -> bool {
        let v = &mut self.vis;
        v.pending |= p != v.p;
        v.p = p;
        if !v.pending || now_ms.wrapping_sub(v.drawn_at) < DRAW_MS {
            return false;
        }
        (v.drawn_at, v.pending) = (now_ms, false);
        true
    }

    fn rows(&self, st: &InputState) -> ([Row; MAX_ROWS], usize) {
        let mut r = [Row::Head; MAX_ROWS];
        let mut n = 0;
        let mut put = |x: Row| {
            if n < MAX_ROWS {
                r[n] = x;
                n += 1;
            }
        };
        put(Row::Head);
        for (p, &mode) in st.joy.mode.iter().enumerate() {
            put(Row::Port(p));
            if mode == joyin::MODE_KEYS {
                for k in 0..6 {
                    put(Row::Key(p, k));
                }
            }
        }
        (r, n)
    }

    fn selectable(r: Row) -> bool {
        !matches!(r, Row::Head)
    }

    /// 고른 줄이 머리·빈 줄이면 다음 고를 수 있는 줄로
    fn settle(&mut self, st: &InputState) {
        let (rows, n) = self.rows(st);
        self.sel = self.sel.min(n.saturating_sub(1));
        if !Self::selectable(rows[self.sel]) {
            self.step_sel(st, true);
        }
    }

    fn step_sel(&mut self, st: &InputState, down: bool) {
        let (rows, n) = self.rows(st);
        let mut i = self.sel.min(n.saturating_sub(1));
        for _ in 0..n {
            i = if down { (i + 1) % n } else { (i + n - 1) % n };
            if Self::selectable(rows[i]) {
                break;
            }
        }
        self.sel = i;
    }

    /// 키를 잡는 중일 때 PC 키(스캔 코드) 하나를 받는다. Esc(0x01)는 취소. 바뀌었으면 `Changed`.
    pub fn capture(&mut self, st: &mut InputState, scan: u8) -> InEvent {
        let Some((p, k)) = self.cap.take() else {
            return InEvent::None;
        };
        if scan == 0x01 {
            return InEvent::None;
        }
        st.joy.keys[p][k] = scan;
        InEvent::Changed
    }

    /// 키 하나를 처리한다 (키를 잡는 중이면 [`InputWin::capture`] 를 쓴다).
    pub fn key(&mut self, k: Key, st: &mut InputState) -> InEvent {
        self.settle(st);
        let (rows, _) = self.rows(st);
        let row = rows[self.sel];
        match k {
            Key::Up => {
                self.step_sel(st, false);
                return InEvent::None;
            }
            Key::Down => {
                self.step_sel(st, true);
                return InEvent::None;
            }
            Key::Esc => return InEvent::Close,
            _ => {}
        }
        let dir: i32 = match k {
            Key::Left => -1,
            Key::Right => 1,
            Key::Enter => 0,
            _ => return InEvent::None,
        };
        match row {
            Row::Port(p) => {
                let m = i32::from(st.joy.mode[p]);
                let nm = (m + if dir == 0 { 1 } else { dir }).rem_euclid(4);
                st.joy.mode[p] = nm as u8;
                InEvent::Changed
            }
            Row::Key(p, i) => {
                if dir == 0 {
                    self.cap = Some((p, i));
                }
                InEvent::None
            }
            Row::Head => InEvent::None,
        }
    }

    /// 그린다
    pub fn draw(&mut self, c: &mut Canvas<'_>, f: &Fonts, st: &InputState, env: &Env) {
        self.settle(st);
        self.draw_new(c, f, st, env);
    }

    /// 시험 칸만 다시 그림 (창을 그린 뒤에만)
    pub fn draw_test(&mut self, c: &mut Canvas<'_>, f: &Fonts, st: &InputState, env: &Env) {
        let (x, y, w, h) = self.test_at;
        if w == 0 || x + w > c.width() || y + h > c.height() {
            return;
        }
        let k = Scale::of(c.width(), c.height());
        rect(c, x, y, w, h, CARD);
        self.test(c, f, k, st, env);
    }

    fn test(&self, c: &mut Canvas<'_>, f: &Fonts, k: Scale, st: &InputState, env: &Env) {
        self.joy_test(c, f, k, st, env);
    }

    /// 시험 칸, 그 아래 설정 줄
    fn draw_new(&mut self, c: &mut Canvas<'_>, f: &Fonts, st: &InputState, env: &Env) {
        let (rows, n) = self.rows(st);
        let k = Scale::of(c.width(), c.height());
        let p = |v: u32| k.p(v);
        let w_ = window(c, f, k, (720, 716), (0, 0), tr(S::InputSet), &S::InputHelp);
        let (x, w) = (w_.x + p(15), w_.w.saturating_sub(p(30)));
        let body_y = w_.y + p(54);
        let cmd_y = (w_.y + w_.h).saturating_sub(p(46));
        // 시험 칸
        let test_y = body_y + p(6);
        let test_h = p(342);
        self.test_at = (x, test_y, w, test_h);
        self.test(c, f, k, st, env);
        // 설정 줄: 높이 36 (구역 머리도). 고른 줄이 보이게 첫 줄을 맞춘다
        let top = test_y + test_h + p(4);
        let mut bottom = cmd_y.saturating_sub(p(6));
        {
            // 아래 안내 글 상자
            let note_h = p(30);
            bottom = bottom.saturating_sub(note_h + p(4));
            um::note_box(c, k, x, bottom + p(4), w, note_h);
            f.draw(c, Face::Regular, x + p(14), bottom + p(4), note_h, tr(S::JoyNote), p(12), MUTED, w.saturating_sub(p(28)));
        }
        let rh = p(36).max(1);
        let avail = bottom.saturating_sub(top);
        let vis = ((avail / rh) as usize).max(1);
        let mut first = self.top.min(n.saturating_sub(vis));
        if self.sel <= first {
            first = self.sel.saturating_sub(usize::from(
                self.sel > 0 && matches!(rows[self.sel - 1], Row::Head),
            ));
        }
        if self.sel >= first + vis {
            first = self.sel + 1 - vis;
        }
        self.top = first;
        let rw = if n > vis { w.saturating_sub(p(12)) } else { w };
        um::bar(
            c,
            k,
            x + w - p(6),
            top + p(4),
            avail.saturating_sub(p(8)),
            first,
            vis,
            n,
        );
        for (i, &row) in rows[..n].iter().enumerate().skip(first).take(vis) {
            let y = top + (i - first) as u32 * rh;
            let mut nb = [0u8; 64];
            let mut ib = [0u8; 64];
            let mut nw = Fill { b: &mut nb, n: 0 };
            let mut iw = Fill { b: &mut ib, n: 0 };
            fill_row(row, st, env, &mut nw, &mut iw, self.cap);
            let (nl, il) = (nw.n, iw.n);
            let name = core::str::from_utf8(&nb[..nl]).unwrap_or("");
            let info = core::str::from_utf8(&ib[..il]).unwrap_or("");
            if row == Row::Head {
                um::section(c, f, k, x, y, rw, name);
                continue;
            }
            let sel = i == self.sel;
            um::row_bg(c, k, x, y, rw, rh, sel);
            let indent = if matches!(row, Row::Key(..)) {
                p(36)
            } else {
                p(16)
            };
            let color = if sel { ACC } else { TEXT };
            let face = if sel { Face::Semi } else { Face::Regular };
            let right = x + rw - p(12);
            let mut used = 0;
            if let Row::Key(port, key) = row {
                used = um::chip_right(c, f, k, right, y, rh, info, self.cap == Some((port, key)));
            } else if !info.is_empty() {
                used = f.width(Face::Mono, info, p(13)).min(rw * 3 / 5);
                f.draw(c, Face::Mono, right - used, y, rh, info, p(13), LIT, used);
            }
            f.draw(c,
                face,
                x + indent,
                y,
                rh,
                name.trim_start(),
                p(14),
                color,
                rw.saturating_sub(indent + used + p(24)),
            );
        }
    }

    /// 조이스틱 시험 칸: 패드 그림과 MSX 가 읽는 값
    fn joy_test(&self, c: &mut Canvas<'_>, f: &Fonts, k: Scale, st: &InputState, env: &Env) {
        let (x, y, w, _) = self.test_at;
        let p = |v: u32| k.p(v);
        let v = &self.vis;
        let bits = v.p.pad.unwrap_or(0);
        let head = tr(S::InTestJoy);
        f.draw(c, Face::Semi, x + p(4), y, p(24), head, p(12), BLUE, w * 3 / 5);
        // 보여 주는 패드: 그 포트가 고른 패드, 아니면 첫째
        let port = usize::from(v.p.port).min(1);
        let idx = st.joy.pad_of(port).unwrap_or(0).min(1);
        let mut b = [0u8; 96];
        let t = match v.p.pad {
            Some(_) => filled(
                &mut b,
                tr(S::InPadOn),
                format_args!("{}", env.pad[idx].unwrap_or("USB gamepad")),
            ),
            None => tr(S::InPadOff),
        };
        let col = if v.p.pad.is_some() { GREEN } else { MUTED };
        right_text(c, f, x + w - p(4), y, p(24), t, p(12), col);
        let (px, py) = (x, y + p(26));
        boxed(c, px, py, w, p(240), p(10), k.line(), EDGE, PANEL);
        gamepad(c, f, k, px + w / 2, py + p(8), bits, v.p.face);
        // 어느 단추가 MSX 의 무엇인지 (패드 양옆)
        let side = w.saturating_sub(p(356)) / 2;
        um::center(c, f, Face::Regular, px, py + p(196), side, p(18), tr(S::InMapDir), p(11), MUTED);
        let right = px + w - side;
        um::center(c, f, Face::Regular, right, py + p(188), side, p(18), "A · X = MSX A", p(11), MUTED);
        um::center(c, f, Face::Regular, right, py + p(206), side, p(18), "B · Y = MSX B", p(11), MUTED);
        // MSX 가 읽는 값
        let sy = y + p(272);
        let mut b = [0u8; 96];
        let t = filled(&mut b, tr(S::InMsxRead), format_args!("{}", port + 1));
        um::section(c, f, k, x, sy, w, t);
        let cw = w.saturating_sub(p(40)) / 6;
        let names = [
            S::JoyUp,
            S::JoyDown,
            S::JoyLeft,
            S::JoyRight,
            S::JoyBa,
            S::JoyBb,
        ];
        for (i, name) in names.into_iter().enumerate() {
            let (tx, ty) = (x + i as u32 * (cw + p(8)), sy + p(36));
            let lit = v.p.value & (1 << i) != 0;
            if lit {
                rrect(c, tx, ty, cw, p(30), p(7), LIT);
            } else {
                boxed(c, tx, ty, cw, p(30), p(7), k.line(), EDGE, OFF);
            }
            let col = if lit { DARK } else { FAINT };
            um::center(c, f, Face::Semi, tx, ty, cw, p(30), tr(name), p(13), col);
        }
    }
}

const BODY: Rgb = HEADBG;
const RIM: Rgb = THUMB;
const CARBON: Rgb = RAIL;
const CAP: Rgb = SHADOW;
const LED: Rgb = RED;

/// 게임패드 그림 (넥시우스 무선 패드 모양: 위 왼쪽 스틱, 아래 왼쪽 십자키, 가운데 아래 오른쪽 스틱, 위 오른쪽 Y X B A).
/// 좌표는 패드 사진의 점(가로 가운데 488, 맨 위 90)을 1280×800 기준 0.39 배. `cx` = 가운데, `top` = 맨 위 (화면 점)
fn gamepad(c: &mut Canvas<'_>, f: &Fonts, k: Scale, cx: u32, top: u32, bits: u8, face: u8) {
    let len = |v: i32| k.p(v.unsigned_abs() * 39 / 100);
    let sx = |x: i32| {
        if x < 488 { cx.saturating_sub(len(x - 488)) } else { cx + len(x - 488) }
    };
    let sy = |y: i32| top + len(y - 90);
    let on = |b: u8| bits & b != 0;
    // 몸: 테두리를 먼저 모두 그리고 속을 칠하면 겹친 곳에 선이 남지 않는다
    for (grow, col) in [(k.p(2).max(1), RIM), (0, BODY)] {
        let part = |c: &mut Canvas<'_>, x: i32, y: i32, w: i32, h: i32, r: i32| {
            rrect(c, sx(x) - grow, sy(y) - grow, len(w) + 2 * grow, len(h) + 2 * grow, len(r) + grow, col);
        };
        part(c, 165, 92, 140, 60, 20); // LB
        part(c, 671, 92, 140, 60, 20); // RB
        part(c, 150, 108, 676, 200, 80);
        part(c, 215, 220, 546, 230, 60);
        for (x0, x1) in [(215, 128), (761, 848)] {
            // 손잡이: 위에서 아래로 작아지는 원을 이어 그림
            for i in 0..=12 {
                let (x, y, r) = (x0 + (x1 - x0) * i / 12, 245 + 340 * i / 12, 135 - 55 * i / 12);
                dot(c, sx(x), sy(y), len(r) + grow, col);
            }
        }
    }
    // 가운데 탄소 무늬 판, 글자, 빨간 등
    rrect(c, sx(290), sy(145), len(396), len(160), len(36), CARBON);
    um::center(c, f, Face::Bold, sx(390), sy(188), len(196), len(48), "NEXiUS", len(34), TEXT);
    for i in 0..4 {
        rrect(c, sx(437 + 27 * i), sy(250), len(22), len(10), len(4), LED);
    }
    // 작은 단추 넷과 글자 (패드에 적힌 대로: 위 SELECT · START, 아래 TURBO · CLEAR — 아래 둘은 패드 안에서만 쓰는 단추)
    for (x, y, bit, name) in [
        (310, 166, PAD_SELECT, "SELECT"),
        (600, 166, PAD_START, "START"),
        (366, 237, 0, "TURBO"),
        (546, 237, 0, "CLEAR"),
    ] {
        let (rim, fill) = if on(bit) { (LIT, LIT) } else { (RIM, CAP) };
        boxed(c, sx(x), sy(y), len(66), len(32), len(14), k.line(), rim, fill);
        let col = if on(bit) { LIT } else { MUTED };
        um::center(c, f, Face::Semi, sx(x - 20), sy(y + 33), len(106), len(28), name, len(23), col);
    }
    // 스틱 둘
    for (x, y) in [(212, 245), (626, 372)] {
        dot(c, sx(x), sy(y), len(68), RIM);
        dot(c, sx(x), sy(y), len(64), CAP);
        dot(c, sx(x), sy(y), len(46), OFF);
        dot(c, sx(x), sy(y), len(38), CARBON);
    }
    // 십자키
    dot(c, sx(325), sy(378), len(88), CARBON);
    rrect(c, sx(298), sy(303), len(54), len(150), len(8), RIM);
    rrect(c, sx(250), sy(351), len(150), len(54), len(8), RIM);
    rrect(c, sx(302), sy(307), len(46), len(142), len(6), CAP);
    rrect(c, sx(254), sy(355), len(142), len(46), len(6), CAP);
    for (bit, x, y, mark) in [
        (PAD_UP, 302, 307, "▲"),
        (PAD_DOWN, 302, 403, "▼"),
        (PAD_LEFT, 254, 355, "◀"),
        (PAD_RIGHT, 350, 355, "▶"),
    ] {
        if on(bit) {
            rrect(c, sx(x), sy(y), len(46), len(46), len(8), LIT);
        }
        let col = if on(bit) { DARK } else { MUTED };
        um::center(c, f, Face::Semi, sx(x), sy(y), len(46), len(46), mark, len(26), col);
    }
    // 집 단추
    dot(c, sx(488), sy(334), len(34), RIM);
    dot(c, sx(488), sy(334), len(30), CAP);
    // Y · X · B · A: 앞 단추 넷을 따로 알면 누른 것만, 모르면(MSX 값만 있음) 같은 MSX 단추 둘을 함께
    let known = face != 0 || bits & (PAD_A | PAD_B) == 0;
    for (x, y, bit, fbit, name) in [
        (748, 185, PAD_B, FACE_Y, "Y"),
        (687, 247, PAD_A, FACE_X, "X"),
        (809, 247, PAD_B, FACE_B, "B"),
        (748, 309, PAD_A, FACE_A, "A"),
    ] {
        let lit = if known { face & fbit != 0 } else { on(bit) };
        dot(c, sx(x), sy(y), len(34), if lit { TEXT } else { RIM });
        dot(c, sx(x), sy(y), len(29), if lit { LIT } else { CAP });
        let col = if lit { DARK } else { TEXT };
        um::center(c, f, Face::Bold, sx(x - 29), sy(y - 29), len(58), len(58), name, len(32), col);
    }
}

fn dot(c: &mut Canvas<'_>, cx: u32, cy: u32, r: u32, col: Rgb) {
    rrect(c, cx.saturating_sub(r), cy.saturating_sub(r), 2 * r, 2 * r, r, col);
}

fn right_text(c: &mut Canvas<'_>, f: &Fonts, right: u32, y: u32, h: u32, s: &str, px: u32, col: Rgb) {
    let w = f.width(Face::Regular, s, px);
    f.draw(c, Face::Regular, right.saturating_sub(w), y, h, s, px, col, w);
}

struct Fill<'a> {
    b: &'a mut [u8],
    n: usize,
}

impl core::fmt::Write for Fill<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for ch in s.chars() {
            let mut t = [0u8; 4];
            let e = ch.encode_utf8(&mut t).as_bytes();
            if self.n + e.len() > self.b.len() {
                break;
            }
            self.b[self.n..self.n + e.len()].copy_from_slice(e);
            self.n += e.len();
        }
        Ok(())
    }
}

/// 문구의 `{}` 자리에 `a` 를 끼워 `b` 에 씀
fn filled<'a>(b: &'a mut [u8], pattern: &str, a: core::fmt::Arguments<'_>) -> &'a str {
    let mut w = Fill { b, n: 0 };
    let _ = fill(&mut w, pattern, a);
    let n = w.n;
    core::str::from_utf8(&b[..n]).unwrap_or("")
}

/// `{}` 자리에 `a`
fn fill(w: &mut dyn core::fmt::Write, pattern: &str, a: core::fmt::Arguments<'_>) -> core::fmt::Result {
    let (head, tail) = pattern.split_once("{}").unwrap_or((pattern, ""));
    w.write_str(head)?;
    w.write_fmt(a)?;
    w.write_str(tail)
}

fn fill_row(
    r: Row,
    st: &InputState,
    env: &Env,
    name: &mut Fill<'_>,
    info: &mut Fill<'_>,
    cap: Option<(usize, usize)>,
) {
    use core::fmt::Write;
    match r {
        Row::Head => {
            let _ = name.write_str(tr(S::InConnect));
        }
        Row::Port(p) => {
            let _ = name.write_str(tr(if p == 0 { S::Port1 } else { S::Port2 }));
            match st.joy.mode[p] {
                joyin::MODE_NONE => {
                    let _ = info.write_str(tr(S::JoyNone));
                }
                joyin::MODE_KEYS => {
                    let _ = info.write_str(tr(S::JoyKeys));
                }
                m => {
                    let idx = usize::from(m - joyin::MODE_PAD1);
                    let _ = write!(
                        info,
                        "{} {}",
                        tr(if idx == 0 { S::JoyPad1 } else { S::JoyPad2 }),
                        env.pad[idx.min(1)].unwrap_or_else(|| tr(S::PadNone))
                    );
                }
            }
        }
        Row::Key(p, k) => {
            let dirs = [
                S::JoyUp,
                S::JoyDown,
                S::JoyLeft,
                S::JoyRight,
                S::JoyBa,
                S::JoyBb,
            ];
            let _ = write!(name, "    {}", tr(dirs[k]));
            if cap == Some((p, k)) {
                let _ = info.write_str(tr(S::JoyPress));
            } else {
                let mut b = [0u8; 12];
                let n = joyin::scan_name(st.joy.keys[p][k], &mut b);
                let _ = info.write_str(core::str::from_utf8(&b[..n]).unwrap_or(""));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> InputState {
        InputState::new()
    }

    #[test]
    fn port_cycle_and_key_capture() {
        let mut st = state();
        let mut w = InputWin::new();
        assert_eq!(st.joy.mode, [joyin::MODE_PAD1, joyin::MODE_NONE]);
        assert_eq!(w.key(Key::Left, &mut st), InEvent::Changed);
        assert_eq!(st.joy.mode[0], joyin::MODE_KEYS);
        w.key(Key::Down, &mut st);
        assert_eq!(w.key(Key::Enter, &mut st), InEvent::None);
        assert_eq!(w.cap, Some((0, 0)));
        assert_eq!(w.capture(&mut st, 0x21), InEvent::Changed);
        assert_eq!(st.joy.keys[0][0], 0x21);
        w.key(Key::Enter, &mut st);
        assert_eq!(w.capture(&mut st, 0x01), InEvent::None);
        assert_eq!(st.joy.keys[0][0], 0x21);
    }
}
