// made in Kim.T.W. 수정일 : 2026-12-26
//! 메뉴: 트리(자료)·키 탐색(원본 `menubar.rs`)·왼쪽 세로 레일 모양(원본 `menurail.rs`).
//!
//! 조작: 메뉴를 열면 레일의 대메뉴에 초점 (↑↓ 고르기, →·Enter 열기, Esc 닫기). 펼친 칸에서는 ↑↓ 줄, →·Enter 하위 메뉴 열기 또는 고르기,
//! ←·Esc 한 단계 닫기(첫 칸에서는 레일로). 다시 열면 직전에 보던 곳(두 단계까지)과 메뉴마다 마지막 줄을 되살린다.

use crate::Key;
use crate::board::{BoardOp, BoardState};
use crate::canvas::*;
use crate::font::{Face, Fonts};

/// 고른 일 (하는 일은 부르는 쪽)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 카세트 창
    Tape,
    /// 디스크 창
    Disk,
    /// X1 turbo 하드디스크 넣기·빼기
    HardDisk,
    HardEject,
    NewDiskA,
    NewDiskB,
    /// X1: 저장용 빈 테이프
    NewTape,
    PowerOff,
    /// PC 다시 시작
    Reboot,
    Reset,
    Pause,
    VdpUnit,
    /// 음량 % (0·25·50·75·100)
    Volume(u8),
    /// 기종 (0 SPC-1000 · 1 SPC-1500 · 2 X1 · 3 X1 turbo)
    Machine(u8),
    About,
    /// 시스템 보기 (CPU·메모리·디스크)
    SysView,
    /// 빠른 저장·불러오기 (F8·F9)
    StateSave,
    StateLoad,
    /// 새 자리에 상태 저장, 저장해 둔 상태 목록
    SlotSave,
    SlotList,
    /// 도움말 창
    Help,
    KeyEdit,
    /// 조이스틱 창
    Input,
    /// 믹서 창
    Mixer,
    /// 본체 스위치·앞면 단추
    Board(BoardOp),
    /// 속도 % (100·200·400, 0 = 최대)
    Speed(u16),
    /// 테이프 빠르게 읽기 켬/끔
    TapeFast,
    /// 디스크 빠르게 읽기 켬/끔
    DiskFast,
    /// 화면 저장 (PNG)
    Screenshot,
    /// 소리 저장 시작·멈춤 (WAV)
    AudioRec,
    /// 모니터 색 (0 컬러 · 1 흑백 · 2 녹색 · 3 호박색)
    Monitor(u8),
    /// 스캔라인 세기 %
    Scanlines(u8),
    /// 화면 비율 ([`crate::VideoPrefs::aspect`])
    Aspect(u8),
    /// 화면 저장을 보이는 화면 그대로
    ShotFull,
}

/// 메뉴가 알리는 일
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    None,
    /// 항목을 골랐다 (메뉴는 그대로 — 닫으려면 [`MenuBar::close`])
    Action(Action),
    /// 메뉴가 닫혔다
    Closed,
}

/// 부르는 쪽이 알려 주는 지금 상태
#[derive(Clone, Copy, Debug)]
pub struct MenuState<'a> {
    pub paused: bool,
    pub vdp_unit: bool,
    /// 음량 % (메뉴의 값과 같으면 표시)
    pub volume: u8,
    /// 속도 % (0 = 최대), 빠르게 읽기 설정
    pub speed: u16,
    pub tape_fast: bool,
    pub disk_fast: bool,
    /// 꽂힌 테이프 파일 이름
    pub tape: Option<&'a str>,
    /// 디스크 A·B 파일 이름
    pub disk: [Option<&'a str>; 2],
    /// 읽고 쓰는 중 (레일 상태판의 불)
    pub tape_busy: bool,
    pub disk_busy: [bool; 2],
    /// 흐리게 하고 고를 수 없는 항목
    pub disabled: &'a [Action],
    /// 항목 옆의 단축키 글
    pub shortcuts: &'a [(Action, &'a str)],
    /// 화면 오른쪽 위 기종 이름판 (빈 글 = 없음)
    pub machine: &'a str,
    /// 지금 기종 번호와 고를 수 있는 기종 (비트)
    pub machine_at: u8,
    pub machines: u8,
    /// 본체 스위치 상태
    pub board: BoardState,
    /// 화면 설정
    pub video: crate::VideoPrefs,
    /// 소리 녹음 중
    pub recording: bool,
}

impl Default for MenuState<'_> {
    fn default() -> Self {
        Self {
            paused: false,
            vdp_unit: false,
            volume: 100,
            speed: 100,
            tape_fast: false,
            disk_fast: false,
            tape: None,
            disk: [None, None],
            tape_busy: false,
            disk_busy: [false, false],
            disabled: &[],
            shortcuts: &[],
            machine: "",
            machine_at: 0,
            machines: 1,
            board: BoardState::default(),
            video: crate::VideoPrefs::new(),
            recording: false,
        }
    }
}

impl MenuState<'_> {
    fn enabled(&self, a: Action) -> bool {
        !self.disabled.contains(&a)
            && !matches!(a, Action::Machine(i) if self.machines & (1 << i) == 0)
            && !matches!(a, Action::Board(op) if !self.board.enabled(op, self.machine_at))
    }

    fn checked(&self, a: Action) -> bool {
        match a {
            Action::Pause => self.paused,
            Action::VdpUnit => self.vdp_unit,
            Action::Volume(v) => v == self.volume,
            Action::Speed(v) => v == self.speed,
            Action::TapeFast => self.tape_fast,
            Action::DiskFast => self.disk_fast,
            Action::Machine(i) => i == self.machine_at,
            Action::Board(op) => self.board.checked(op, self.machine_at),
            Action::AudioRec => self.recording,
            Action::Monitor(i) => i == self.video.monitor,
            Action::Scanlines(v) => v == self.video.scanlines,
            Action::Aspect(v) => v == self.video.aspect,
            Action::ShotFull => self.video.shot_full,
            _ => false,
        }
    }

    fn key_text(&self, a: Action) -> &str {
        self.shortcuts
            .iter()
            .find(|(b, _)| *b == a)
            .map_or("", |(_, s)| s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuId {
    File,
    Run,
    Options,
    Help,
    Volume,
    Machine,
    Board,
    Front,
    Speed,
    Monitor,
    Scanlines,
    Aspect,
}

const MENUS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Act(&'static str, Action),
    /// (글, 하위 메뉴, 줄 앞 색 네모)
    Sub(&'static str, MenuId, Option<Rgb>),
    Sep,
}

/// 메뉴 트리
pub(crate) fn items(m: MenuId) -> &'static [Item] {
    use Action as X;
    use Item::{Act as A, Sep, Sub};
    match m {
        MenuId::File => &[
            A("카세트...", X::Tape),
            A("새 테이프 (X1 저장용)", X::NewTape),
            A("디스크...", X::Disk),
            A("새 디스크 (A 드라이브)", X::NewDiskA),
            A("새 디스크 (B 드라이브)", X::NewDiskB),
            A("하드 디스크 넣기...", X::HardDisk),
            A("하드 디스크 빼기", X::HardEject),
            Sep,
            A("빠른 저장", X::StateSave),
            A("빠른 불러오기", X::StateLoad),
            A("상태 저장", X::SlotSave),
            A("상태 불러오기...", X::SlotList),
            Sep,
            A("화면 저장", X::Screenshot),
            A("소리 저장 (시작/멈춤)", X::AudioRec),
            Sep,
            A("SPC 리부팅", X::Reset),
            Sep,
            A("PC 리부팅", X::Reboot),
            A("전원 끄기", X::PowerOff),
        ],
        MenuId::Run => &[A("리셋", X::Reset), A("일시정지", X::Pause), Sub("X1 앞면 단추", MenuId::Front, None)],
        MenuId::Options => &[
            Sub("기종", MenuId::Machine, None),
            A("VDP-UNIT 꽂기", X::VdpUnit),
            Sub("음량", MenuId::Volume, None),
            Sub("속도", MenuId::Speed, None),
            A("테이프 빠르게 읽기", X::TapeFast),
            A("디스크 빠르게 읽기", X::DiskFast),
            Sub("모니터 색", MenuId::Monitor, None),
            Sub("스캔라인", MenuId::Scanlines, None),
            Sub("화면 비율", MenuId::Aspect, None),
            A("전체화면 스크린샷", X::ShotFull),
            A("믹서...", X::Mixer),
            A("조이스틱...", X::Input),
            A("키 편집...", X::KeyEdit),
            A("시스템 보기 (CPU)...", X::SysView),
            Sub("본체 스위치", MenuId::Board, None),
        ],
        MenuId::Board => &[
            A("SPC-1500: 80 칸 화면", X::Board(BoardOp::Col80)),
            A("SPC-1500: 한글", X::Board(BoardOp::Korean)),
            A("SPC-1500: 400 줄", X::Board(BoardOp::Vres400)),
            Sep,
            A("하드에서 자동 부팅", X::Board(BoardOp::HdBoot)),
            A("FM 음원 보드", X::Board(BoardOp::Fm)),
            A("ROM 카드 꽂기...", X::Board(BoardOp::CartInsert)),
            A("ROM 카드 빼기", X::Board(BoardOp::CartEject)),
            Sep,
            A("패드→키: 끔", X::Board(BoardOp::PadKeys(0))),
            A("패드→키: 방향키", X::Board(BoardOp::PadKeys(1))),
            A("패드→키: 숫자패드", X::Board(BoardOp::PadKeys(2))),
        ],
        MenuId::Front => &[
            A("NMI 리셋", X::Board(BoardOp::Nmi)),
            A("IPL 리셋", X::Board(BoardOp::Ipl)),
            Sep,
            A("레코더 재생", X::Board(BoardOp::Play)),
            A("레코더 정지", X::Board(BoardOp::Stop)),
            A("레코더 빨리감기", X::Board(BoardOp::Ff)),
            A("레코더 되감기", X::Board(BoardOp::Rew)),
        ],
        MenuId::Help => &[A("도움말...", X::Help), A("X86SPC 정보", X::About)],
        MenuId::Machine => &[
            A("SPC-1000", X::Machine(0)),
            A("SPC-1500", X::Machine(1)),
            A("X1", X::Machine(2)),
            A("X1 turbo", X::Machine(3)),
        ],
        MenuId::Speed => &[
            A("1배", X::Speed(100)),
            A("2배", X::Speed(200)),
            A("4배", X::Speed(400)),
            A("최대", X::Speed(0)),
        ],
        MenuId::Monitor => &[
            A("컬러", X::Monitor(0)),
            A("흑백", X::Monitor(1)),
            A("녹색", X::Monitor(2)),
            A("호박색", X::Monitor(3)),
        ],
        MenuId::Scanlines => &[
            A("끔", X::Scanlines(0)),
            A("20%", X::Scanlines(20)),
            A("40%", X::Scanlines(40)),
            A("60%", X::Scanlines(60)),
            A("80%", X::Scanlines(80)),
            A("100%", X::Scanlines(100)),
        ],
        MenuId::Aspect => &[
            A("정수배", X::Aspect(crate::ASPECT_INT)),
            A("4:3", X::Aspect(crate::ASPECT_43)),
            A("화면 가득", X::Aspect(crate::ASPECT_FULL)),
            A("테두리 없이 크게", X::Aspect(crate::ASPECT_CROP)),
        ],
        MenuId::Volume => &[
            A("0%", X::Volume(0)),
            A("25%", X::Volume(25)),
            A("50%", X::Volume(50)),
            A("75%", X::Volume(75)),
            A("100%", X::Volume(100)),
        ],
    }
}

/// 레일의 대메뉴 단추
const BAR: [(&str, MenuId); 4] = [
    ("파일", MenuId::File),
    ("실행", MenuId::Run),
    ("옵션", MenuId::Options),
    ("도움말", MenuId::Help),
];

/// 대메뉴 그림 (24 칸 선분: 종이·재생·조절 막대·물음표)
const BAR_ICONS: [&[[i32; 4]]; 4] = [
    &[
        [6, 3, 14, 3],
        [14, 3, 18, 7],
        [18, 7, 18, 21],
        [18, 21, 6, 21],
        [6, 21, 6, 3],
        [14, 3, 14, 7],
        [14, 7, 18, 7],
    ],
    &[[7, 4, 20, 12], [20, 12, 7, 20], [7, 20, 7, 4]],
    &[
        [4, 7, 14, 7],
        [18, 7, 20, 7],
        [4, 17, 6, 17],
        [10, 17, 20, 17],
        [14, 4, 14, 10],
        [6, 14, 6, 20],
    ],
    &[
        [8, 3, 16, 3],
        [16, 3, 21, 8],
        [21, 8, 21, 16],
        [21, 16, 16, 21],
        [16, 21, 8, 21],
        [8, 21, 3, 16],
        [3, 16, 3, 8],
        [3, 8, 8, 3],
        [10, 9, 12, 8],
        [12, 8, 14, 10],
        [14, 10, 12, 13],
        [12, 13, 12, 14],
        [12, 17, 12, 17],
    ],
];

/// 상태판 줄 그림: 디스크·테이프·소리
const ICON_DISK: &[[i32; 4]] = &[
    [4, 4, 17, 4],
    [17, 4, 20, 7],
    [20, 7, 20, 20],
    [20, 20, 4, 20],
    [4, 20, 4, 4],
    [8, 4, 8, 9],
    [8, 9, 15, 9],
    [15, 9, 15, 4],
];
const ICON_TAPE: &[[i32; 4]] = &[
    [3, 6, 21, 6],
    [21, 6, 21, 18],
    [21, 18, 3, 18],
    [3, 18, 3, 6],
    [8, 10, 8, 14],
    [16, 10, 16, 14],
    [8, 12, 16, 12],
];
const ICON_SOUND: &[[i32; 4]] = &[
    [9, 18, 9, 5],
    [9, 5, 19, 3],
    [19, 3, 19, 15],
    [5, 18, 9, 18],
    [15, 15, 19, 15],
];

/// 상태판 색: 빈 칸 글·작은 글, 꺼진 불, 초록 불, 읽고 쓰는 줄 바탕
const DIM: Rgb = [0x5c, 0x64, 0x99];
const DIM2: Rgb = [0x4c, 0x54, 0x88];
const OFF: Rgb = [0x3a, 0x40, 0x70];
const GREEN: Rgb = [0x3f, 0xd3, 0x9a];
const HOT: Rgb = [0x2c, 0x32, 0x66];

/// 열린 단계 한도 (파일 ▶ 카세트)
const MAX_DEPTH: usize = 2;
const NO_ROW: usize = usize::MAX;

/// 메뉴 상태
#[derive(Clone, Copy, Debug)]
pub struct MenuBar {
    open: bool,
    bar: usize,
    depth: usize,
    path: [MenuId; MAX_DEPTH],
    sel: [usize; MAX_DEPTH],
    /// 칸이 펼쳐졌나 (아니면 레일에만 초점)
    dropped: bool,
    mem_bar: usize,
    mem_depth: usize,
    mem_path: [MenuId; MAX_DEPTH],
    mem_sel: [usize; MAX_DEPTH],
    /// 메뉴마다 마지막에 고른 줄
    recall: [usize; MENUS],
}

impl Default for MenuBar {
    fn default() -> Self {
        Self::new()
    }
}

fn selectable(it: &Item, st: &MenuState<'_>) -> bool {
    match it {
        Item::Act(_, a) => st.enabled(*a),
        Item::Sub(..) => true,
        Item::Sep => false,
    }
}

impl MenuBar {
    pub const fn new() -> Self {
        Self {
            open: false,
            bar: 0,
            depth: 0,
            path: [MenuId::File; MAX_DEPTH],
            sel: [0; MAX_DEPTH],
            dropped: false,
            mem_bar: 0,
            mem_depth: 0,
            mem_path: [MenuId::File; MAX_DEPTH],
            mem_sel: [0; MAX_DEPTH],
            recall: [NO_ROW; MENUS],
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 메뉴 열기(F10): 직전에 보던 곳을 되살린다 (처음엔 "파일", 레일만)
    pub fn show(&mut self, st: &MenuState<'_>) {
        self.open = true;
        self.bar = self.mem_bar;
        self.depth = 0;
        self.dropped = false;
        for k in 0..self.mem_depth {
            self.open_level(self.mem_path[k], st);
            if self.mem_sel[k] < items(self.mem_path[k]).len() {
                self.sel[self.depth] = self.mem_sel[k];
            }
        }
    }

    /// 메뉴 닫기 (다음에 열 때를 위해 지금 자리를 기억)
    pub fn close(&mut self) {
        if self.open {
            // 레일만 보다가 닫으면 대메뉴 칸만 기억이 옛 것 그대로 (원본과 같음)
            self.remember();
            self.open = false;
        }
    }

    fn remember(&mut self) {
        if !self.dropped {
            return;
        }
        self.mem_bar = self.bar;
        self.mem_depth = self.depth + 1;
        for k in 0..=self.depth {
            self.mem_path[k] = self.path[k];
            self.mem_sel[k] = self.sel[k];
            self.recall[self.path[k] as usize] = self.sel[k];
        }
    }

    /// 메뉴 `m` 을 한 단계 더 펼치고, 고를 수 있는 첫 줄(또는 이 메뉴에서 마지막에 고른 줄)에 초점
    fn open_level(&mut self, m: MenuId, st: &MenuState<'_>) {
        let lv = if self.dropped { self.depth + 1 } else { 0 };
        if lv >= MAX_DEPTH {
            return;
        }
        self.path[lv] = m;
        self.depth = lv;
        self.dropped = true;
        let it = items(m);
        self.sel[lv] = it.iter().position(|i| selectable(i, st)).unwrap_or(0);
        let r = self.recall[m as usize];
        if r < it.len() && selectable(&it[r], st) {
            self.sel[lv] = r;
        }
    }

    fn open_bar_menu(&mut self, st: &MenuState<'_>) {
        self.depth = 0;
        self.dropped = false;
        self.open_level(BAR[self.bar].1, st);
    }

    fn step(&mut self, down: bool, st: &MenuState<'_>) {
        let it = items(self.path[self.depth]);
        let n = it.len();
        let mut s = self.sel[self.depth];
        for _ in 0..n {
            s = (s + if down { 1 } else { n - 1 }) % n;
            if selectable(&it[s], st) {
                self.sel[self.depth] = s;
                return;
            }
        }
    }

    fn selected(&self) -> Option<&'static Item> {
        items(self.path[self.depth]).get(self.sel[self.depth])
    }

    fn enter(&mut self, st: &MenuState<'_>) -> MenuEvent {
        match self.selected() {
            Some(&Item::Act(_, a)) if st.enabled(a) => return MenuEvent::Action(a),
            Some(&Item::Sub(_, m, _)) => self.open_level(m, st),
            _ => {}
        }
        MenuEvent::None
    }

    /// 키 하나
    pub fn key(&mut self, k: Key, st: &MenuState<'_>) -> MenuEvent {
        if !self.open {
            return MenuEvent::None;
        }
        let ev = self.key_at(k, st);
        match ev {
            MenuEvent::Closed => self.close(),
            _ => self.remember(),
        }
        ev
    }

    fn key_at(&mut self, k: Key, st: &MenuState<'_>) -> MenuEvent {
        if !self.dropped {
            match k {
                Key::Up => self.bar = (self.bar + BAR.len() - 1) % BAR.len(),
                Key::Down => self.bar = (self.bar + 1) % BAR.len(),
                Key::Right | Key::Enter => self.open_bar_menu(st),
                Key::Esc => return MenuEvent::Closed,
                _ => {}
            }
            return MenuEvent::None;
        }
        match k {
            Key::Up => self.step(false, st),
            Key::Down => self.step(true, st),
            Key::Enter => return self.enter(st),
            Key::Right => {
                if matches!(self.selected(), Some(Item::Sub(..))) {
                    return self.enter(st);
                }
            }
            Key::Left | Key::Esc => {
                if self.depth > 0 {
                    self.depth -= 1;
                } else {
                    self.dropped = false;
                }
            }
            _ => {}
        }
        MenuEvent::None
    }

    fn row_h(it: &Item, k: Scale) -> u32 {
        if matches!(it, Item::Sep) {
            k.p(9)
        } else {
            k.p(31)
        }
    }

    /// 줄 하나에 드는 폭
    fn row_w(it: &Item, k: Scale, f: &Fonts, st: &MenuState<'_>) -> u32 {
        let (label, extra) = match *it {
            Item::Act(lb, a) => {
                let keys = st.key_text(a);
                let kw = if keys.is_empty() {
                    0
                } else {
                    f.width(Face::Regular, keys, k.p(12)) + k.p(30)
                };
                (lb, kw)
            }
            Item::Sub(lb, ..) => (lb, k.p(20)),
            Item::Sep => return 0,
        };
        f.width(Face::Semi, label, k.p(14)) + extra + k.p(24 + 24 + 12)
    }

    /// 레일, 대메뉴 단추, 열린 칸의 자리
    fn layout(
        &self,
        f: &Fonts,
        st: &MenuState<'_>,
        cw: u32,
        ch: u32,
    ) -> (Rect, [Rect; 4], [Rect; MAX_DEPTH]) {
        let k = Scale::of(cw, ch);
        let p = |v: u32| k.p(v);
        let rail = Rect {
            x: p(7),
            y: p(10),
            w: p(140),
            h: ch.saturating_sub(p(20)),
        };
        let mut slots = [Rect::default(); 4];
        for (i, s) in slots.iter_mut().enumerate() {
            *s = Rect {
                x: rail.x + p(6),
                y: rail.y + p(66) + i as u32 * p(40),
                w: rail.w - p(12),
                h: p(37),
            };
        }
        let mut lv = [Rect::default(); MAX_DEPTH];
        if !self.dropped {
            return (rail, slots, lv);
        }
        let mut off = 0;
        for l in 0..=self.depth {
            let it = items(self.path[l]);
            let w = it
                .iter()
                .map(|x| Self::row_w(x, k, f, st))
                .max()
                .unwrap_or(0)
                .max(p(236))
                .min(cw / 2);
            let h = 2 * p(6) + it.iter().map(|x| Self::row_h(x, k)).sum::<u32>();
            // 첫 칸은 레일에서 10, 고른 단추 높이에서. 하위 칸은 8 띄우고 부모의 고른 줄 높이에서
            let (mut px, mut py) = if l == 0 {
                (rail.x + rail.w + p(10), slots[self.bar].y)
            } else {
                (lv[l - 1].x + lv[l - 1].w + p(8), lv[l - 1].y + off)
            };
            py = py.min(ch.saturating_sub(p(10) + h));
            px = px.min(cw.saturating_sub(w));
            off = it[..self.sel[l].min(it.len())]
                .iter()
                .map(|x| Self::row_h(x, k))
                .sum();
            lv[l] = Rect { x: px, y: py, w, h };
        }
        (rail, slots, lv)
    }

    /// 그린다 (닫혀 있으면 아무 것도 안 그림). 뒤 화면은 부르는 쪽이 먼저 그려 둔다. 돌려줌 = 그린 곳(그림자 포함)을 덮는 사각형
    pub fn draw(&self, c: &mut Canvas<'_>, f: &Fonts, st: &MenuState<'_>) -> Rect {
        if !self.open {
            return Rect::default();
        }
        let (cw, ch) = (c.width(), c.height());
        let k = Scale::of(cw, ch);
        let p = |v: u32| k.p(v);
        let (rail, slots, lv) = self.layout(f, st, cw, ch);
        self.draw_rail(c, f, st, k, rail, &slots);
        let mut cover = Rect {
            x: rail.x,
            y: rail.y,
            w: rail.w + p(3),
            h: rail.h + p(8),
        };
        cover = cover.union(draw_machine(c, f, k, st.machine));
        if self.dropped {
            for (l, &r) in lv.iter().enumerate().take(self.depth + 1) {
                self.draw_box(c, f, st, k, l, r);
                cover = cover.union(Rect {
                    x: r.x,
                    y: r.y,
                    w: r.w + p(3),
                    h: r.h + p(10),
                });
            }
        }
        cover
    }

    fn draw_box(
        &self,
        c: &mut Canvas<'_>,
        f: &Fonts,
        st: &MenuState<'_>,
        k: Scale,
        l: usize,
        r: Rect,
    ) {
        let p = |v: u32| k.p(v);
        let t = k.line();
        c.rrect(r.x + p(3), r.y + p(10), r.w, r.h, p(14), SHADOW);
        c.boxed(r.x, r.y, r.w, r.h, p(14), t, LINE, CARD);
        let mut y = r.y + p(6);
        for (i, item) in items(self.path[l]).iter().enumerate() {
            let h = Self::row_h(item, k);
            if matches!(item, Item::Sep) {
                c.fill(r.x + p(12), y + h / 2, r.w.saturating_sub(p(24)), t, LINE);
                y += h;
                continue;
            }
            let sel = i == self.sel[l] && selectable(item, st);
            let fg = if sel {
                ON_ACC
            } else if matches!(item, Item::Act(_, a) if !st.enabled(*a)) {
                FAINT
            } else {
                TEXT
            };
            let (rx, rw) = (r.x + p(6), r.w.saturating_sub(2 * p(6)));
            if sel {
                c.rrect(rx, y, rw, h, p(9), ACC);
            }
            let mut tx = rx + p(12);
            if matches!(item, Item::Act(_, a) if st.checked(*a)) {
                c.rrect(
                    tx,
                    y + (h - p(8)) / 2,
                    p(8),
                    p(8),
                    p(4),
                    if sel { ON_ACC } else { OK },
                );
                tx += p(18);
            } else if let Some(col) = match *item {
                Item::Sub(_, _, col) => col,
                Item::Act(_, Action::Tape) => Some(RED),
                Item::Act(_, Action::Disk) => Some(BLUE),
                _ => None,
            } {
                c.rrect(
                    tx,
                    y + (h - p(14)) / 2,
                    p(14),
                    p(14),
                    p(4),
                    if sel { ON_ACC } else { col },
                );
                tx += p(24);
            }
            let face = if sel { Face::Semi } else { Face::Regular };
            let right = rx + rw - p(12);
            let max = right.saturating_sub(tx);
            match *item {
                Item::Act(lb, a) => {
                    let keys = st.key_text(a);
                    let kw = f.width(Face::Regular, keys, p(12));
                    let room = max.saturating_sub(if keys.is_empty() { 0 } else { kw + p(20) });
                    f.draw(c, face, tx, y, h, lb, p(14), fg, room);
                    if !keys.is_empty() {
                        let cx = right.saturating_sub(kw + p(8));
                        if !sel {
                            c.rrect(cx, y + p(5), kw + p(12), h - p(10), p(6), HEADBG);
                        }
                        let col = if sel { ON_ACC } else { MUTED };
                        f.draw(c, Face::Regular, cx + p(6), y, h, keys, p(12), col, kw + p(4));
                    }
                }
                Item::Sub(lb, ..) => {
                    f.draw(c, face, tx, y, h, lb, p(14), fg, max.saturating_sub(p(16)));
                    c.icon(
                        right.saturating_sub(p(10)),
                        y + (h - p(12)) / 2,
                        p(12),
                        &[[8, 4, 17, 12], [17, 12, 8, 20]],
                        fg,
                    );
                }
                Item::Sep => {}
            }
            y += h;
        }
    }

    fn draw_rail(
        &self,
        c: &mut Canvas<'_>,
        f: &Fonts,
        st: &MenuState<'_>,
        k: Scale,
        r: Rect,
        slots: &[Rect; 4],
    ) {
        let p = |v: u32| k.p(v);
        let t = k.line();
        c.rrect(r.x + p(3), r.y + p(8), r.w, r.h, p(22), SHADOW);
        c.boxed(r.x, r.y, r.w, r.h, p(22), t, LINE, RAIL);
        // 머리: 둥근 판 안에 네 색 줄 + "X86SPC" + 기종 판
        let (hx, hy, hw, hh) = (r.x + p(7), r.y + p(8), r.w - p(14), p(50));
        c.boxed(hx, hy, hw, hh, p(12), t, LINE, HEADBG);
        let (bw, bh) = (4 * p(4) + 3 * p(2), p(30));
        let (aw, bw2) = (
            f.width(Face::Bold, "X86", p(14)),
            f.width(Face::Bold, "SPC", p(14)),
        );
        let chip = ["SPC-1000", "SPC-1500", "X1", "X1 turbo"][usize::from(st.machine_at) % 4];
        let gw = f.width(Face::Bold, chip, p(9)) + p(10);
        let tw = (aw + bw2).max(gw);
        let gx = hx + hw.saturating_sub(bw + p(8) + tw) / 2;
        for (i, &col) in STRIPES.iter().enumerate() {
            c.rrect(
                gx + i as u32 * p(6),
                hy + (hh - bh) / 2,
                p(4),
                bh,
                p(2),
                col,
            );
        }
        let tx = gx + bw + p(8);
        let ty = hy + (hh - p(33)) / 2;
        f.draw(c, Face::Bold, tx, ty, p(16), "X86", p(14), TEXT, aw + p(2));
        f.draw(c, Face::Bold, tx + aw, ty, p(16), "SPC", p(14), ACC, bw2 + p(2));
        c.rrect(tx, ty + p(19), gw, p(14), p(4), ACC);
        f.draw(c, Face::Bold, tx + p(5), ty + p(19), p(14), chip, p(9), ON_ACC, gw);
        // 대메뉴 단추: 그림 옆에 글자
        for (i, s) in slots.iter().enumerate() {
            let sel = i == self.bar;
            let fg = if sel { ON_ACC } else { TEXT };
            if sel {
                c.rrect(s.x, s.y, s.w, s.h, p(9), ACC);
            }
            c.icon(s.x + p(10), s.y + (s.h - p(18)) / 2, p(18), BAR_ICONS[i], fg);
            f.draw(
                c,
                if sel { Face::Bold } else { Face::Regular },
                s.x + p(37),
                s.y,
                s.h,
                BAR[i].0,
                p(13),
                fg,
                s.w.saturating_sub(p(41)),
            );
        }
        // 아래: 상태판 — 꽂힌 것과 소리 막대
        let (ix, iw) = (r.x + p(8), r.w - p(16));
        let mut y = slots[3].y + slots[3].h + p(12);
        let bottom = r.y + r.h.saturating_sub(p(10));
        c.fill(ix, y, iw, t, LINE);
        y += p(6);
        let media = [
            ("디스크 A", ICON_DISK, st.disk[0], st.disk_busy[0]),
            ("디스크 B", ICON_DISK, st.disk[1], st.disk_busy[1]),
            ("테이프", ICON_TAPE, st.tape, st.tape_busy),
        ];
        for (title, ic, name, busy) in media {
            let h = p(36);
            if y + h > bottom {
                return; // 낮은 화면: 들어가는 줄까지만
            }
            let on = name.is_some();
            let busy = on && busy;
            if busy {
                c.rrect(ix - p(2), y, iw + p(4), h, p(5), HOT);
            }
            let (fg, sfg) = if on { (TEXT, MUTED) } else { (DIM, DIM2) };
            c.icon(ix + p(1), y + (h - p(14)) / 2, p(14), ic, fg);
            let x0 = ix + p(21);
            let maxw = iw.saturating_sub(p(21) + p(14));
            f.draw(c, Face::Regular, x0, y + p(3), p(15), title, p(11), fg, maxw);
            let sub = name.unwrap_or("비어 있음");
            f.draw(c, Face::Regular, x0, y + p(19), p(14), sub, p(10), sfg, maxw);
            let d = p(6);
            let (dx, dy) = (ix + iw - d - p(1), y + (h - d) / 2);
            let col = if busy {
                ACC
            } else if on {
                GREEN
            } else {
                OFF
            };
            c.rrect(dx, dy, d, d, d / 2, col);
            y += h;
        }
        if y + p(19) + p(25) > bottom {
            return;
        }
        f.draw(c, Face::Regular, ix + p(2), y + p(5), p(13), "소리", p(9), FAINT, iw);
        y += p(19);
        let h = p(25);
        c.icon(ix + p(1), y + (h - p(14)) / 2, p(14), ICON_SOUND, TEXT);
        f.draw(
            c,
            Face::Regular,
            ix + p(21),
            y,
            h,
            "음량",
            p(11),
            TEXT,
            iw.saturating_sub(p(21) + 6 * p(5) + p(4)),
        );
        let lvl = (u32::from(st.volume.min(100)) * 6).div_ceil(100);
        let mx = ix + iw - 6 * p(5);
        for s in 0..6u32 {
            let col = if s >= lvl {
                OFF
            } else if s >= 5 {
                ACC
            } else {
                GREEN
            };
            c.fill(mx + s * p(5), y + (h - p(9)) / 2, p(4), p(9), col);
        }
    }
}

/// 오른쪽 위 기종 이름판: 네 색 줄 + 기종 이름. 그린 사각형
fn draw_machine(c: &mut Canvas<'_>, f: &Fonts, k: Scale, s: &str) -> Rect {
    let p = |v: u32| k.p(v);
    if s.is_empty() {
        return Rect::default();
    }
    let tw = f.width(Face::Bold, s, p(14)).min(c.width() / 3);
    let bw = 4 * p(3) + 3 * p(2);
    let (w, h) = (p(12) + bw + p(9) + tw + p(14), p(36));
    let Some(x) = c.width().checked_sub(w + p(10)) else {
        return Rect::default();
    };
    let y = p(6);
    c.rrect(x + p(3), y + p(4), w, h, p(12), SHADOW);
    c.boxed(x, y, w, h, p(12), k.line(), LINE, HEADBG);
    for (i, &col) in STRIPES.iter().enumerate() {
        c.rrect(
            x + p(12) + i as u32 * p(5),
            y + (h - p(20)) / 2,
            p(3),
            p(20),
            p(1),
            col,
        );
    }
    f.draw(c, Face::Bold, x + p(12) + bw + p(9), y, h, s, p(14), TEXT, tw + p(2));
    Rect {
        x,
        y,
        w: w + p(3),
        h: h + p(4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Key::*;

    fn run(mb: &mut MenuBar, st: &MenuState<'_>, keys: &[Key]) -> MenuEvent {
        let mut last = MenuEvent::None;
        for &k in keys {
            last = mb.key(k, st);
        }
        last
    }

    #[test]
    fn tree_covers_the_specified_entries() {
        let labels = |m| {
            items(m)
                .iter()
                .filter_map(|i| match i {
                    Item::Act(l, _) | Item::Sub(l, ..) => Some(*l),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(MenuId::File), ["카세트...", "새 테이프 (X1 저장용)", "디스크...", "새 디스크 (A 드라이브)", "새 디스크 (B 드라이브)", "하드 디스크 넣기...", "하드 디스크 빼기", "빠른 저장", "빠른 불러오기", "상태 저장", "상태 불러오기...", "화면 저장", "소리 저장 (시작/멈춤)", "SPC 리부팅", "PC 리부팅", "전원 끄기"]);
        assert_eq!(labels(MenuId::Run), ["리셋", "일시정지", "X1 앞면 단추"]);
        assert_eq!(labels(MenuId::Options), ["기종", "VDP-UNIT 꽂기", "음량", "속도", "테이프 빠르게 읽기", "디스크 빠르게 읽기", "모니터 색", "스캔라인", "화면 비율", "전체화면 스크린샷", "믹서...", "조이스틱...", "키 편집...", "시스템 보기 (CPU)...", "본체 스위치"]);
        assert_eq!(labels(MenuId::Help), ["도움말...", "X86SPC 정보"]);
        assert_eq!(labels(MenuId::Volume).len(), 5);
        assert_eq!(labels(MenuId::Speed), ["1배", "2배", "4배", "최대"]);
    }

    #[test]
    fn closed_menu_ignores_keys_and_first_open_is_rail_only() {
        let st = MenuState::default();
        let mut mb = MenuBar::new();
        assert_eq!(mb.key(Enter, &st), MenuEvent::None);
        mb.show(&st);
        assert!(mb.is_open() && !mb.dropped && mb.bar == 0);
        assert_eq!(mb.key(Left, &st), MenuEvent::None);
        assert_eq!(mb.key(Esc, &st), MenuEvent::Closed);
        assert!(!mb.is_open());
    }

    #[test]
    fn navigate_and_choose() {
        let st = MenuState::default();
        let mut mb = MenuBar::new();
        mb.show(&st);
        // 파일 ▶ 디스크
        assert_eq!(run(&mut mb, &st, &[Enter, Down, Down, Enter]), MenuEvent::Action(Action::Disk));
        assert_eq!(mb.depth, 0);
        // ← 는 레일로, ↑ 는 앞 대메뉴(돌아감)
        run(&mut mb, &st, &[Left, Up]);
        assert!(!mb.dropped);
        assert_eq!(mb.bar, 3);
        assert_eq!(run(&mut mb, &st, &[Enter, Enter]), MenuEvent::Action(Action::Help));
        // Esc 는 한 단계씩, 끝에서 닫힘
        assert_eq!(run(&mut mb, &st, &[Esc]), MenuEvent::None);
        assert_eq!(run(&mut mb, &st, &[Esc]), MenuEvent::Closed);
    }

    #[test]
    fn right_on_plain_item_does_nothing_and_separators_are_skipped() {
        let st = MenuState::default();
        let mut mb = MenuBar::new();
        mb.show(&st);
        run(&mut mb, &st, &[Down, Enter]);
        assert_eq!(run(&mut mb, &st, &[Right]), MenuEvent::None);
        assert_eq!((mb.bar, mb.depth, mb.sel[0]), (1, 0, 0));
        // 파일의 맨 위에서 ↑ → 마지막 줄(전원 끄기)
        run(&mut mb, &st, &[Left, Up, Enter, Up]);
        assert_eq!(mb.sel[0], 20 - 1);
    }

    #[test]
    fn disabled_rows_are_skipped() {
        let dis = [Action::NewTape, Action::Disk, Action::NewDiskA, Action::NewDiskB, Action::HardDisk, Action::HardEject];
        let st = MenuState {
            disabled: &dis,
            ..MenuState::default()
        };
        let mut mb = MenuBar::new();
        mb.show(&st);
        assert_eq!(run(&mut mb, &st, &[Enter, Down, Enter]), MenuEvent::Action(Action::StateSave));
    }

    #[test]
    fn reopen_restores_two_levels_and_rows() {
        let st = MenuState::default();
        let mut mb = MenuBar::new();
        mb.show(&st);
        run(&mut mb, &st, &[Down, Down, Enter, Down, Down, Enter, Down, Down]);
        mb.close();
        mb.show(&st);
        assert_eq!((mb.bar, mb.depth, mb.dropped), (2, 1, true));
        assert_eq!(mb.path[1], MenuId::Volume);
        assert_eq!(mb.sel[1], 2);
        assert_eq!(mb.key(Enter, &st), MenuEvent::Action(Action::Volume(50)));
    }

    #[test]
    fn checks_follow_state() {
        let st = MenuState {
            paused: true,
            volume: 75,
            ..MenuState::default()
        };
        assert!(st.checked(Action::Pause) && st.checked(Action::Volume(75)));
        assert!(!st.checked(Action::VdpUnit) && !st.checked(Action::Volume(100)));
    }
}
