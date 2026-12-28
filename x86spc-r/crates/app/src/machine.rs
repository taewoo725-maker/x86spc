//! 기종 공통 층: SPC-1000 · SPC-1500 · X1 · X1 turbo 를 앱이 같은 모양으로 다룸.

use chips::mc6847::{self, Font};
use chips::tms9918::{self, Tms9918};
use hal::BspToken;
use spc_core::{Fdd, Spc1000};
use spc1500_core::Spc1500;
use x1_core::{Model, Rom, X1};

use crate::keys::Matrix;

/// 그림의 가장 큰 크기
pub const FB_MAX: usize = 640 * 400;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Spc1000,
    Spc1500,
    X1,
    X1Turbo,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Spc1000, Self::Spc1500, Self::X1, Self::X1Turbo];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL[i % 4]
    }

    pub fn name(self) -> &'static str {
        ["삼성 SPC-1000", "삼성 SPC-1500", "Sharp X1", "Sharp X1 turbo"][self.index()]
    }

    /// 설정 파일에 적는 이름
    pub fn key(self) -> &'static str {
        ["SPC-1000", "SPC-1500", "X1", "X1turbo"][self.index()]
    }

    pub fn state_path(self) -> &'static str {
        ["States\\SPC1000.STA", "States\\SPC1500.STA", "States\\X1.STA", "States\\X1TURBO.STA"][self.index()]
    }
}

/// 펌웨어 길로 미리 읽어 둔 ROM (SPC-1000 은 따로)
#[derive(Clone, Copy, Default)]
pub struct Roms {
    /// ipl, basic, 글꼴 4개
    pub s1500: Option<[&'static [u8]; 6]>,
    /// ipl, ank8, ank16
    pub x1: Option<[&'static [u8]; 3]>,
    pub x1turbo: Option<[&'static [u8]; 3]>,
    pub kanji: [Option<&'static [u8]>; 4],
}

impl Roms {
    /// 고를 수 있는 기종 (비트 = 순서)
    pub fn mask(&self) -> u8 {
        1 | u8::from(self.s1500.is_some()) << 1 | u8::from(self.x1.is_some()) << 2 | u8::from(self.x1turbo.is_some()) << 3
    }
}

pub enum Machine {
    S1000(&'static mut Spc1000),
    S1500(&'static mut Spc1500),
    X1(&'static mut X1),
}

/// 0 으로 채운 새 영역을 `T` 자리로 (돌려주지 않음)
pub fn zeroed<T>(t: &BspToken) -> Option<&'static mut core::mem::MaybeUninit<T>> {
    let mem = hal::uefi::alloc_pages(t, core::mem::size_of::<T>(), false)?;
    // SAFETY: 4 KiB 정렬·크기 충분·0 으로 채운 새 영역
    Some(unsafe { &mut *mem.as_mut_ptr().cast::<core::mem::MaybeUninit<T>>() })
}

impl Machine {
    /// SPC-1500·X1 을 처음 고를 때 만듦 (SPC-1000 은 앱이 시작 때 만듦)
    pub fn create(t: &BspToken, kind: Kind, roms: &Roms) -> Option<Self> {
        match kind {
            Kind::Spc1000 => None,
            Kind::Spc1500 => {
                let r = roms.s1500?;
                let m = Spc1500::init_in(zeroed::<Spc1500>(t)?);
                if !m.load_ipl(r[0]) || !m.load_basic(r[1]) || !(0..4).all(|i| m.load_font(i, r[2 + i])) {
                    return None;
                }
                m.attach_fdd(spc1500_core::Fdd::init_in(zeroed::<spc1500_core::Fdd>(t)?));
                m.reset();
                Some(Self::S1500(m))
            }
            Kind::X1 | Kind::X1Turbo => {
                let turbo = kind == Kind::X1Turbo;
                let r = if turbo { roms.x1turbo? } else { roms.x1? };
                let m = X1::init_in(zeroed::<X1>(t)?, if turbo { Model::X1Turbo } else { Model::X1 });
                if !m.load_rom(Rom::Ipl, r[0]) || !m.load_rom(Rom::Ank8, r[1]) || !m.load_rom(Rom::Ank16, r[2]) {
                    return None;
                }
                if turbo {
                    for (n, k) in roms.kanji.iter().enumerate() {
                        if let Some(k) = k {
                            m.load_rom(Rom::Kanji(n as u8 + 1), k);
                        }
                    }
                }
                m.reset();
                Some(Self::X1(m))
            }
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Self::S1000(_) => Kind::Spc1000,
            Self::S1500(_) => Kind::Spc1500,
            Self::X1(m) if m.model() == Model::X1Turbo => Kind::X1Turbo,
            Self::X1(_) => Kind::X1,
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::S1000(m) => m.reset(),
            Self::S1500(m) => m.reset(),
            Self::X1(m) => m.reset(),
        }
    }

    pub fn pc(&self) -> u16 {
        match self {
            Self::S1000(m) => m.cpu.pc,
            Self::S1500(m) => m.cpu.pc,
            Self::X1(m) => m.cpu.pc,
        }
    }

    /// 키·조이스틱 포트 값(위·아래·왼쪽·오른쪽·A·B)을 넣고 한 프레임. 포트 2 는 X1 계열만
    pub fn run_frame(&mut self, keys: &Matrix, joy: [u8; 2]) {
        match self {
            Self::S1000(m) => {
                m.hw.kbd.copy_from_slice(&keys.0[..10]);
                m.hw.joy = spc_core::joy_from_pad(joy[0]);
                m.run_frame();
            }
            Self::S1500(m) => {
                // 눌림 = 1
                for (o, k) in m.hw.kbd.iter_mut().zip(&keys.0) {
                    *o = !k;
                }
                m.hw.joy = spc1500_core::joy_from_pad(joy[0]);
                m.run_frame();
            }
            Self::X1(m) => {
                for (row, k) in keys.0.iter().enumerate() {
                    for bit in 0..8 {
                        m.key(row, bit, k & (1 << bit) == 0);
                    }
                }
                m.set_pad(0, joy[0]);
                m.set_pad(1, joy[1]);
                m.run_frame();
            }
        }
    }

    /// 믹서 값을 음원에 (프레임마다)
    pub fn apply_mixer(&mut self, mx: &ui::Mixer) {
        use ui::Ch;
        let (psg, tape) = (mx.ch_vol(Ch::Psg), mx.ch_vol(Ch::Tape));
        match self {
            Self::S1000(m) => (m.hw.psg.tone_vol, m.hw.psg.click_vol) = (psg, tape),
            Self::S1500(m) => (m.hw.psg.tone_vol, m.hw.psg.click_vol) = (psg, tape),
            Self::X1(m) => {
                // PSG 와 테이프 소리는 칩에서 따로 줄임
                (m.psg_vol, m.fm_vol) = (100, mx.ch_vol(Ch::Fm));
                (m.hw.psg.tone_vol, m.hw.psg.click_vol) = (psg, tape);
                (m.psg_pan, m.fm_pan) = (mx.pan[Ch::Psg as usize], mx.pan[Ch::Fm as usize]);
            }
        }
    }

    /// 이 기종에 그 음원이 있는가
    pub fn has_channel(&self, c: ui::Ch) -> bool {
        match c {
            ui::Ch::Psg => true,
            ui::Ch::Disk => self.has_disk_unit(),
            ui::Ch::Hard => matches!(self, Self::X1(m) if m.model() == Model::X1Turbo),
            ui::Ch::Fm => matches!(self, Self::X1(m) if m.fm_present()),
            ui::Ch::Tape => true,
        }
    }

    /// 계기용: 지난 프레임의 채널별 최대 진폭
    pub fn levels(&self) -> [u16; ui::Ch::N] {
        let peak = |s: &[i16]| s.iter().fold(0u16, |a, &v| a.max(v.unsigned_abs()));
        match self {
            Self::S1000(m) => [peak(&m.hw.psg.buf[..m.hw.psg.buf_n]), 0, if m.hw.tape.motor && m.hw.tape.input { 30 * u16::from(m.hw.psg.click_vol) } else { 0 }, 0, 0],
            Self::S1500(m) => [peak(&m.hw.psg.buf[..m.hw.psg.buf_n]), 0, if m.hw.tape.motor && m.hw.tape.input { 30 * u16::from(m.hw.psg.click_vol) } else { 0 }, 0, 0],
            Self::X1(m) => [m.psg_peak, m.fm_peak, if m.tape_sound() { 30 * u16::from(m.hw.psg.click_vol) } else { 0 }, 0, 0],
        }
    }

    /// 지난 프레임의 소리 (48 kHz): 왼쪽, 오른쪽, 키울 배율 (1000 분)
    pub fn audio(&self) -> (&[i16], &[i16], i32) {
        match self {
            Self::S1000(m) => {
                let s = &m.hw.psg.buf[..m.hw.psg.buf_n];
                (s, s, 1196)
            }
            Self::S1500(m) => {
                let s = &m.hw.psg.buf[..m.hw.psg.buf_n];
                (s, s, 1196)
            }
            Self::X1(m) => (&m.audio_l[..m.audio_n], &m.audio_r[..m.audio_n], 1000),
        }
    }

    pub fn size(&self) -> (usize, usize) {
        match self {
            Self::S1000(_) => (mc6847::W, mc6847::H),
            _ => (spc1500_core::FB_W, spc1500_core::FB_H),
        }
    }

    /// 화면을 `fb` 앞의 [`Machine::size`] 만큼에
    pub fn render(&self, font: &Font, fb: &mut [u32]) {
        let (w, h) = self.size();
        let fb = &mut fb[..w * h];
        match self {
            Self::S1000(m) => match m.hw.vdp.as_deref() {
                // VDP-UNIT 표시가 켜져 있으면 카드 화면, 아니면 본체(MC6847)
                Some(v) if v.reg[1] & 0x40 != 0 => vdp_frame(v, fb),
                _ => mc6847::render(font, &m.hw.vram, m.hw.gmode, fb),
            },
            Self::S1500(m) => m.render(fb),
            Self::X1(m) => m.render(fb),
        }
    }

    // ------------------------------------------------ 테이프

    pub fn tape_insert(&mut self, buf: &'static mut [u8], len: usize) {
        match self {
            Self::S1000(m) => m.hw.tape.insert(&buf[..len]),
            Self::S1500(m) => m.hw.tape.insert(&buf[..len]),
            Self::X1(m) => {
                m.eject_tape();
                let _ = m.insert_tape(buf, len, false);
            }
        }
    }

    pub fn tape_eject(&mut self) {
        match self {
            Self::S1000(m) => m.hw.tape.insert(&[]),
            Self::S1500(m) => m.hw.tape.insert(&[]),
            Self::X1(m) => {
                m.eject_tape();
            }
        }
    }

    /// SAVE 로 나온 바이트 (SPC 만. X1 은 새 테이프에 바로 씀)
    pub fn take_recorded(&mut self, out: &mut [u8]) -> usize {
        match self {
            Self::S1000(m) => m.hw.tape.take_recorded(out),
            Self::S1500(m) => m.hw.tape.take_recorded(out),
            Self::X1(_) => 0,
        }
    }

    /// X1: 빈 녹음 테이프를 꽂음
    pub fn tape_new(&mut self, buf: &'static mut [u8]) -> bool {
        let Self::X1(m) = self else { return false };
        m.eject_tape();
        m.insert_tape(buf, 0, true).is_ok()
    }

    pub fn tape_image_len(&self) -> usize {
        match self {
            Self::X1(m) => m.hw.tape.image().len(),
            _ => 0,
        }
    }

    /// X1: 녹음해서 테이프가 바뀌었으면 그 내용
    pub fn tape_written(&mut self) -> Option<&[u8]> {
        let Self::X1(m) = self else { return None };
        m.take_tape_dirty().then(|| m.hw.tape.image())
    }

    pub fn tape_motor(&self) -> bool {
        match self {
            Self::S1000(m) => m.hw.tape.motor,
            Self::S1500(m) => m.hw.tape.motor,
            Self::X1(m) => m.hw.tape.motor,
        }
    }

    /// (위치, 전체) — 단위는 기종마다 다르고 비율만 씀
    pub fn tape_at(&self) -> (u64, u64) {
        match self {
            Self::S1000(m) => (m.hw.tape.bit, m.hw.tape.total_bits()),
            Self::S1500(m) => (m.hw.tape.bit, m.hw.tape.total_bits()),
            Self::X1(m) => (m.hw.tape.pos, m.hw.tape.bits()),
        }
    }

    // ------------------------------------------------ 디스크 (드라이브 0·1)

    pub fn has_disk_unit(&self) -> bool {
        match self {
            Self::S1000(m) => m.hw.fdd.is_some(),
            Self::S1500(m) => m.hw.fdd.is_some(),
            Self::X1(_) => true,
        }
    }

    /// `d88` 이 아니면 원시 이미지. X1 은 D88 만 받음 (부르는 쪽이 바꿔 넣음)
    pub fn disk_insert(&mut self, d: usize, data: &'static mut [u8], d88: bool) -> bool {
        match self {
            Self::S1000(m) => m.hw.fdd.as_deref_mut().is_some_and(|f| if d88 { f.insert_d88(d, data) } else { f.insert(d, Some(data), false) }),
            Self::S1500(m) => m.hw.fdd.as_deref_mut().is_some_and(|f| if d88 { f.insert_d88(d, data) } else { f.insert(d, Some(data), false) }),
            Self::X1(m) => m.insert_d88(d, data, false).is_ok(),
        }
    }

    pub fn disk_eject(&mut self, d: usize) {
        match self {
            Self::S1000(m) => {
                if let Some(f) = m.hw.fdd.as_deref_mut() {
                    f.insert(d, None, false);
                }
            }
            Self::S1500(m) => {
                if let Some(f) = m.hw.fdd.as_deref_mut() {
                    f.insert(d, None, false);
                }
            }
            Self::X1(m) => {
                m.eject_disk(d);
            }
        }
    }

    /// (쓰기 보호, 썼음)
    fn flags(&mut self, d: usize) -> Option<(&mut bool, &mut bool)> {
        match self {
            Self::S1000(m) => m.hw.fdd.as_deref_mut().map(|f| (&mut f.card.drive[d].wp, &mut f.card.drive[d].dirty)),
            Self::S1500(m) => m.hw.fdd.as_deref_mut().map(|f| (&mut f.drive[d].wp, &mut f.drive[d].dirty)),
            Self::X1(m) => {
                let x = &mut m.hw.fdc.drive[d];
                Some((&mut x.wp, &mut x.dirty))
            }
        }
    }

    pub fn disk_wp(&mut self, d: usize) -> bool {
        self.flags(d).is_some_and(|x| *x.0)
    }

    pub fn set_disk_wp(&mut self, d: usize, v: bool) {
        if let Some(x) = self.flags(d) {
            *x.0 = v;
        }
    }

    /// 쓴 적이 있으면 참 (표시를 지움)
    pub fn disk_take_dirty(&mut self, d: usize) -> bool {
        self.flags(d).is_some_and(|x| core::mem::take(x.1))
    }

    pub fn disk_data(&self, d: usize) -> Option<&[u8]> {
        match self {
            Self::S1000(m) => m.hw.fdd.as_deref()?.card.drive[d].data.as_deref(),
            Self::S1500(m) => m.hw.fdd.as_deref()?.drive[d].data.as_deref(),
            Self::X1(m) => m.hw.fdc.drive[d].image(),
        }
    }

    /// 하드디스크 접근 횟수 (X1 turbo)
    pub fn hd_used(&self) -> u32 {
        match self {
            Self::X1(m) => m.hd_used(),
            _ => 0,
        }
    }

    pub fn disk_motor(&self) -> bool {
        match self {
            Self::S1000(m) => m.hw.fdd.as_deref().is_some_and(|f| f.card.motor),
            Self::S1500(m) => m.fdd_busy(),
            Self::X1(m) => m.fdd_busy(),
        }
    }

    /// X1 turbo: DIP 자동 부팅 장치를 꽂힌 것에 맞춤 (C 판: 하드 = 0x0F, 2HD = 0x05, 2D = 0x01). 바꿨으면 참 (다시 켜야 IPL 이 읽음)
    pub fn turbo_dip_sync(&mut self, hd_boot: bool) -> bool {
        let Self::X1(m) = self else { return false };
        if m.model() != Model::X1Turbo {
            return false;
        }
        let hd = m.hd_data(0).is_some();
        // 하드를 빼면 5" 2D 로 (다시 켜지 않음)
        if !hd && m.hw.dip == 0x0F {
            m.hw.dip = 0x01;
        }
        let floppy = m.hw.fdc.drive[0].image().map(|d| if x1_core::d88_is_2hd(d) { 0x05 } else { 0x01 });
        let want = match floppy {
            _ if hd && hd_boot => 0x0F,
            Some(v) => v,
            None if m.hw.dip == 0x0F => 0x01,
            None => m.hw.dip,
        };
        let changed = m.hw.dip != want;
        m.hw.dip = want;
        changed
    }

    // ------------------------------------------------ 본체 스위치

    /// 설정의 스위치를 기계에. IPL 이 다시 읽어야 하면 참
    pub fn apply_board(&mut self, b: &ui::Board) -> bool {
        match self {
            Self::S1000(_) => false,
            Self::S1500(m) => m.set_dip(b.col80, b.korean, b.vres400),
            Self::X1(m) => {
                m.pad_keys = match b.pad_keys {
                    1 => x1_core::PadKeys::Cursor,
                    2 => x1_core::PadKeys::Numpad,
                    _ => x1_core::PadKeys::Off,
                };
                let changed = m.model() == Model::X1Turbo && m.fm_present() != b.fm;
                if changed {
                    m.set_fm(b.fm);
                }
                changed
            }
        }
    }

    /// 상태를 불러온 뒤 (바로 다시 켜져 상태를 잃지 않게): 상태에 담긴 SPC-1500 DIP 를 설정으로,
    /// X1 turbo 의 자동 부팅 DIP 는 지금 꽂힌 것으로 (다시 켜지 않음)
    pub fn read_board(&mut self, b: &mut ui::Board) {
        if let Self::S1500(m) = self {
            (b.col80, b.korean, b.vres400) = (m.hw.col80, m.hw.korean, m.hw.vres400);
        }
        self.turbo_dip_sync(b.hd_boot);
    }

    /// X1 시계를 PC 시계에 맞춤
    pub fn set_clock(&mut self, t: &BspToken) {
        let Self::X1(m) = self else { return };
        let Some([y, mo, d, h, mi, s]) = hal::uefi::get_time(t) else { return };
        m.set_time(y as u32, mo as u32, d as u32, ui::weekday(y, mo, d), h as u32, mi as u32, s as u32);
    }

    /// 앞면 NMI·IPL 리셋과 레코더 단추 (X1)
    pub fn front_button(&mut self, op: ui::BoardOp) {
        use ui::BoardOp;
        let Self::X1(m) = self else { return };
        match op {
            BoardOp::Nmi => m.nmi_reset(),
            BoardOp::Ipl => m.ipl_reset(),
            BoardOp::Stop => m.tape_command(1),
            BoardOp::Play => m.tape_command(2),
            BoardOp::Ff => m.tape_command(3),
            BoardOp::Rew => m.tape_command(4),
            _ => {}
        }
    }

    pub fn tape_cmd(&self) -> u8 {
        match self {
            Self::X1(m) => m.hw.tape.cmd,
            _ => 0,
        }
    }

    // ------------------------------------------------ 상태

    pub fn save_state(&mut self, out: &mut [u8]) -> Option<usize> {
        match self {
            Self::S1000(m) => m.save_state(out),
            Self::S1500(m) => m.save_state(out),
            Self::X1(m) => m.save_state(out),
        }
    }

    pub fn load_state(&mut self, data: &[u8]) -> bool {
        match self {
            Self::S1000(m) => m.load_state(data),
            Self::S1500(m) => m.load_state(data),
            Self::X1(m) => m.load_state(data),
        }
    }
}

fn vdp_frame(v: &Tms9918, fb: &mut [u32]) {
    fb.fill(tms9918::PALETTE[usize::from(v.backdrop())]);
    let (bx, by) = ((mc6847::W - tms9918::W) / 2, (mc6847::H - tms9918::H) / 2);
    for y in 0..tms9918::H {
        let dst = &mut fb[(by + y) * mc6847::W + bx..][..tms9918::W];
        for (d, &c) in dst.iter_mut().zip(&v.fb[y * tms9918::W..][..tms9918::W]) {
            *d = tms9918::PALETTE[usize::from(c & 15)];
        }
    }
}

/// SPC-1000 디스크 카드
pub fn spc1000_fdd(t: &BspToken, spc: &mut Spc1000, rom: &[u8]) {
    if let Some(slot) = zeroed::<Fdd>(t) {
        let fdd = Fdd::init_in(slot);
        if fdd.load_rom(rom) {
            spc.attach_fdd(fdd);
        }
    }
}
