//! X86SPC Rust 판 UEFI 앱 — 1단계: 원본(NEWmsx)과 같은 순서로 드라이버를 켜고 점검 화면을 낸다.
//! 순서: 초기화 → TSC → 큰 스택 → 드라이버 블록(기종→소리→USB 소리→터치패드) → 화면 → USB 넘겨받기(안 되면 펌웨어 길)
//! → 일꾼 코어 → (기계 만들기: 2단계) → 소리 → 키 고리. (docs/14 §10)
#![cfg_attr(target_os = "uefi", no_std)]
#![cfg_attr(target_os = "uefi", no_main)]

#[cfg(target_os = "uefi")]
mod bootlog;
#[cfg(target_os = "uefi")]
mod bootvol;
#[cfg(target_os = "uefi")]
mod drvboot;
#[cfg(target_os = "uefi")]
mod keys;
#[cfg(target_os = "uefi")]
mod keyed;
#[cfg(target_os = "uefi")]
mod machine;
#[cfg(target_os = "uefi")]
mod media;
#[cfg(target_os = "uefi")]
mod perf;
#[cfg(target_os = "uefi")]
mod settings;
#[cfg(target_os = "uefi")]
mod titleboot;
#[cfg(target_os = "uefi")]
mod usbfs;
#[cfg(target_os = "uefi")]
mod spc;

#[cfg(not(target_os = "uefi"))]
fn main() {}

#[cfg(target_os = "uefi")]
mod app {
    use core::ffi::c_void;

    use hal::BspToken;
    use hal::uefi::SystemTable;
    use hal::uefi::file::BootVolume;

    use crate::bootlog::{self, say};
    use crate::bootvol::BootVol;
    use crate::drvboot;
    use crate::{keys, spc, titleboot};

    const STACK: usize = 8 << 20;
    pub(crate) static POOL: rt_sched::Pool = rt_sched::Pool::new();
    /// 메뉴에서 "PC 리부팅"을 골랐으면 참 (끝낼 때 끄지 않고 다시 시작)
    pub(crate) static REBOOT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    /// PC 의 코어 수 (시스템 보기)
    pub(crate) static CPUS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

    #[panic_handler]
    fn panic(i: &core::panic::PanicInfo) -> ! {
        bootlog::serial(format_args!("PANIC: {i}"));
        loop {
            core::hint::spin_loop();
        }
    }

    struct Boot {
        t: BspToken,
        tsc_hz: u64,
    }

    #[unsafe(export_name = "efi_main")]
    extern "efiapi" fn efi_main(image: *mut c_void, st: *mut SystemTable) -> hal::uefi::Status {
        // SAFETY: UEFI 진입점, 한 번.
        let t = unsafe { hal::uefi::init_with_image(st, image) };
        hal::uefi::watchdog_off(&t);
        hal::uefi::clear_screen(&t);
        // 켜자마자 타이틀이 화면을 맡는다 — 이 뒤의 준비 글은 화면에 안 나오고 기록에만. 못 올리면 예전처럼 글로
        titleboot::arm();
        titleboot::start(&t);
        titleboot::set_name("SPC-1000");
        bootlog::serial(format_args!("title: {}", if titleboot::quiet() { "on - the boot text goes to the log only" } else { "off (no memory or no picture) - boot text on the screen" }));
        say(&t, format_args!("X86SPC (Rust) {} - stage 4", env!("CARGO_PKG_VERSION")));
        let (tsc_hz, _) = hal::uefi::tsc_calibrate(&t);
        titleboot::set_tsc_hz(tsc_hz); // 이때부터 타이틀이 움직인다
        say(&t, format_args!("tsc {} MHz", tsc_hz / 1_000_000));
        let Some(stack) = hal::uefi::alloc_pages(&t, STACK, false) else {
            titleboot::stop(&t); // 타이머를 남긴 채 펌웨어로 돌아가지 않게
            say(&t, format_args!("cannot allocate stack"));
            return 1;
        };
        let mut boot = Boot { t, tsc_hz };
        // SAFETY: stack 은 방금 받은 우리 전용 메모리, run 은 돌아오지 않고, boot 는 그동안 살아 있음.
        unsafe { hal::cpu::call_on_stack(stack, run, (&mut boot as *mut Boot).cast()) };
        0
    }

    extern "efiapi" fn run(arg: *mut c_void) {
        // SAFETY: efi_main 이 넘긴 Boot (같은 코어, 호출 동안 유효).
        let boot = unsafe { &mut *arg.cast::<Boot>() };
        main_loop(&boot.t, boot.tsc_hz);
        titleboot::stop(&boot.t); // 보통은 이미 끝나 있어 아무것도 안 함
        if REBOOT.load(core::sync::atomic::Ordering::Relaxed) {
            hal::uefi::reset_cold(&boot.t);
        }
        hal::uefi::power_off(&boot.t);
        loop {
            core::hint::spin_loop();
        }
    }

    fn main_loop(t: &BspToken, tsc_hz: u64) {
        // 드라이버 블록: USB 를 넘겨받기 전에 펌웨어 파일 길로
        match BootVolume::open(t) {
            Ok(v) => {
                drvboot::boot_blocks(t, &BootVol(v), tsc_hz);
                say(t, format_args!("driver blocks: done"));
            }
            Err(_) => say(t, format_args!("driver blocks: no boot volume")),
        }
        // ROM·테이프도 USB 를 넘겨받기 전에 읽는다
        let mut files = BootVolume::open(t).ok().and_then(|v| spc::read_files(t, &v));
        match hal::uefi::gop::Gop::locate(t) {
            Some(g) => {
                let m = g.now();
                say(t, format_args!("screen: {}x{}", m.w, m.h));
            }
            None => say(t, format_args!("screen: no GOP")),
        }
        // USB 넘겨받기
        io_boot::set_diag_sink(|stage, s| if stage { bootlog::diag_stage(s) } else { bootlog::diag_note(format_args!("{s}")) });
        let started = io_boot::Storage::start_boot(t, io_boot::clock_from_hz(tsc_hz));
        drvboot::usb_sound_boot_done();
        let mut usbio = match started {
            Ok(st) => {
                say(t, format_args!("usb: taken over (keyboard {})", if st.has_keyboard() { "yes" } else { "no" }));
                Some(st)
            }
            Err(_) => {
                say(t, format_args!("usb: not taken over - firmware path"));
                None
            }
        };
        // 안 넘겨받았거나 USB 키보드가 없으면 펌웨어 쪽 입력도 켠다
        let firmware_input = usbio.as_ref().is_none_or(|s| !s.has_keyboard());
        if usbio.is_none() {
            titleboot::hold(); // 화면 장치가 바뀔 수 있는 구간 — 그동안 타이틀을 그리지 않는다
            hal::uefi::connect_all(t);
            match hal::uefi::gop::Gop::locate(t) {
                Some(g) => titleboot::screen_changed(t, g, g.now()),
                None => titleboot::stop(t),
            }
        }
        let (ps2, ps2_mouse);
        let mut fw_usb = 0;
        // PS/2 는 늘 켬 (X86MSX 와 같음): 노트북 자판·터치패드. 8042 가 없으면 아무 일도 없음
        {
            let info = hal::uefi::ps2::start(t);
            ps2 = info.present;
            ps2_mouse = info.mouse.then(|| usb_host::hidmouse::Ps2Mouse::new(hal::uefi::ps2::mouse_packet_size()));
        }
        if firmware_input && usbio.is_none() {
            fw_usb = hal::uefi::usbkbd::scan(t);
        }
        // I2C 터치패드 (AMD, 그리고 PS/2 마우스가 없는 인텔). 블록 후보가 멈추면 다음 부팅이 그 파일을 건너뜀
        drvboot::touch_try(true);
        let mut probe = hal::uefi::i2ctp::Probe::default();
        let i2c = hal::uefi::i2ctp::init(t, &mut probe, ps2_mouse.is_some()).map(|tp| hal::uefi::i2ctp::install(t, tp)).is_some();
        drvboot::touch_try(false);
        drvboot::touch_used(probe.blk);
        say(t, format_args!("input: PS/2 {ps2} (mouse {}), firmware USB keyboards {fw_usb}, I2C touchpad {i2c} (amd {}, i2c devices {}, block {})", ps2_mouse.is_some(), probe.amd, probe.devs, probe.blk));
        let pool = rt_sched::uefi::start(t, &POOL, rt_sched::uefi::StartConfig { reserve: usize::from(usbio.is_some()), ..Default::default() });
        say(t, format_args!("workers: {} (cores {})", pool.workers, pool.cpus_enabled));
        CPUS.store(pool.cpus_enabled as u32, core::sync::atomic::Ordering::Relaxed);
        let mut audio = open_sound(t);
        let mut input = Input { usb: usbio.as_mut(), ps2, fw_usb, usb_keys: keys::Matrix::NONE, ps2_keys: keys::Matrix::NONE, queue: [[0; 8]; 32], head: 0, len: 0, hold: 0, e0: false, pads: [0; 2], faces: [0; 2], ps2_held: [false; 256], ps2_mouse, i2c, tsc_ms: (tsc_hz / 1000).max(1), pad_keys: 0, usb_buttons: 0, ps2_buttons: 0, ps2_seen: keys::Matrix::NONE, ps2_queue: [keys::Matrix::NONE; 32], ps2_head: 0, ps2_len: 0, ps2_hold: 0, last: [0; 8], map: keys::Keymap::new() };
        match files.as_mut() {
            Some(f) => audio = spc::run(t, tsc_hz, f, audio, &mut input),
            None => {
                // 타이틀을 내리고 까닭을 화면에 (준비 글은 기록에만 갔으므로 다시 적는다)
                titleboot::stop(t);
                say(t, format_args!("{}", spc::NO_ROM));
                say(t, format_args!("press F12 to power off"));
                loop {
                    let p = spc::Host::poll(&mut input, t);
                    if p.pressed[..p.n].contains(&0x45) {
                        break;
                    }
                    hal::uefi::stall(t, 1000);
                }
            }
        }
        if let Some(a) = audio.as_mut() {
            a.shutdown(t);
        }
        say(t, format_args!("stopping"));
        if let Some(st) = usbio.take()
            && st.stop(t).is_err()
        {
            say(t, format_args!("usb: could not give the controller back"));
        }
    }

    /// 1단계 소리: HDA 만 (USB 소리·virtio 는 뒤에)
    fn open_sound(t: &BspToken) -> Option<hal::hda::Hda> {
        let Some(dma) = hal::hda::alloc_dma(t) else {
            say(t, format_args!("sound: no DMA area"));
            return None;
        };
        let addr = dma.as_ptr() as usize;
        let vt = hal::uefi::vtd::hda_map(t, addr, hal::hda::DMA_BYTES);
        let r = hal::hda::Hda::init_ex(t, dma, 0, vt.maps);
        match r {
            Ok(h) => {
                say(t, format_args!("sound: HDA on [{}]", h.info.as_str()));
                drvboot::sound_result(h.info.as_str());
                Some(h)
            }
            Err((e, info)) => {
                say(t, format_args!("{e} [{}]", info.as_str()));
                drvboot::sound_result(info.as_str());
                None
            }
        }
    }

    /// 키 입력: USB(넘겨받은 것·펌웨어)는 HID 보고를 줄 세워 3 프레임씩 유지(짧게 친 키도 ROM 이 읽게), PS/2 는 세트 1 그대로
    struct Input<'a> {
        usb: Option<&'a mut io_boot::Storage>,
        ps2: bool,
        fw_usb: usize,
        usb_keys: keys::Matrix,
        ps2_keys: keys::Matrix,
        queue: [[u8; 8]; 32],
        head: usize,
        len: usize,
        hold: u32,
        e0: bool,
        /// USB 게임패드 두 개의 지금 값과 앞 단추 넷
        pads: [u8; 2],
        faces: [u8; 2],
        /// PS/2 에서 눌려 있는 키 (세트 1, 확장은 0x80)
        ps2_held: [bool; 256],
        /// PS/2 마우스가 켜져 있으면 그 묶음 모으개
        ps2_mouse: Option<usb_host::hidmouse::Ps2Mouse>,
        /// 마우스의 지금 단추 [USB, PS/2]
        usb_buttons: u8,
        ps2_buttons: u8,
        /// I2C 터치패드가 켜졌음, 1 ms 의 TSC
        i2c: bool,
        tsc_ms: u64,
        /// 직전의 Start·Select
        pad_keys: u8,
        /// PS/2 도 USB 처럼 바뀐 모양을 줄 세워 3 프레임씩 (`ps2_seen` = 마지막으로 받은 모양)
        ps2_seen: keys::Matrix,
        ps2_queue: [keys::Matrix; 32],
        ps2_head: usize,
        ps2_len: usize,
        ps2_hold: u32,
        /// 직전 HID 보고 (새로 눌린 키를 가려냄)
        last: [u8; 8],
        map: keys::Keymap,
    }

    impl spc::Host for Input<'_> {

        fn keymap(&mut self) -> &mut keys::Keymap {
            &mut self.map
        }

        fn storage(&mut self) -> Option<&mut io_boot::Storage> {
            self.usb.as_deref_mut()
        }

        fn poll(&mut self, t: &BspToken) -> spc::Polled {
            let (mut pressed, mut n) = ([0u8; 16], 0usize);
            let mut press = |u: u8| {
                if n < pressed.len() && u != 0 {
                    pressed[n] = u;
                    n += 1;
                }
            };
            let (queue, head, len) = (&mut self.queue, self.head, &mut self.len);
            let mut push = |r: [u8; 8]| {
                // 가득 차면 맨 뒤를 덮음: 마지막 모양(뗌)은 잃지 않게
                *len = (*len).min(queue.len() - 1);
                queue[(head + *len) % queue.len()] = r;
                *len += 1;
            };
            let mut mouse: [Option<(i32, i32, i32, u8)>; 3] = [None, None, None];
            if let Some(st) = self.usb.as_deref_mut() {
                if st.mouse_now() {
                    mouse[0] = Some((0, 0, 0, self.usb_buttons));
                }
                while let Some(e) = st.poll_mouse() {
                    self.usb_buttons = e.buttons;
                    let (x, y, z, _) = mouse[0].unwrap_or((0, 0, 0, 0));
                    mouse[0] = Some((x + i32::from(e.dx), y + i32::from(e.dy), z + i32::from(e.wheel), e.buttons));
                }
                while let Some(r) = st.poll_key_report() {
                    push(r);
                }
                while let Some((kind, ps)) = st.poll_pad() {
                    use usb_host::padmap::Kind;
                    if matches!(kind, Kind::Joystick | Kind::Gamepad) && ps.joy >= 0 {
                        let i = usize::from(ps.idx & 1);
                        (self.pads[i], self.faces[i]) = (ps.joy as u8, (ps.joy >> 8) as u8 & 0x0F);
                    }
                }
                // 뽑힌 패드는 눌린 채 남지 않게
                let mask = st.pad_mask();
                for i in 0..2 {
                    if mask & (1 << i) == 0 {
                        (self.pads[i], self.faces[i]) = (0, 0);
                    }
                }
                drvboot::tick(st);
                drvboot::usb_sound_tick(st);
            }
            if self.fw_usb > 0 {
                hal::uefi::usbkbd::poll(t, |_, r| push(*r));
            }
            if self.hold > 0 {
                self.hold -= 1;
            } else if self.len > 0 {
                let r = self.queue[self.head];
                self.head = (self.head + 1) % self.queue.len();
                self.len -= 1;
                for &u in &r[2..] {
                    if u > 3 && !self.last[2..].contains(&u) {
                        press(u);
                    }
                }
                self.last = r;
                self.usb_keys = keys::hid_report(&self.map, &r);
                self.hold = 2;
            }
            if self.ps2 {
                let (e0, m, map, held) = (&mut self.e0, &mut self.ps2_seen, &self.map, &mut self.ps2_held);
                let (queue, head, len) = (&mut self.ps2_queue, self.ps2_head, &mut self.ps2_len);
                hal::uefi::ps2::poll(t, |c| {
                    if c == 0xE0 {
                        *e0 = true;
                        return;
                    }
                    let code = (c & 0x7F) | if *e0 { 0x80 } else { 0 };
                    *e0 = false;
                    let down = c & 0x80 == 0;
                    held[usize::from(code)] = down;
                    if down {
                        press(keys::set1_to_hid(code));
                    }
                    let before = *m;
                    map.set(m, code, down);
                    // 자동 반복은 모양이 같아 쌓지 않음
                    if *m != before {
                        *len = (*len).min(queue.len() - 1);
                        queue[(head + *len) % queue.len()] = *m;
                        *len += 1;
                    }
                });
                if self.ps2_hold > 0 {
                    self.ps2_hold -= 1;
                } else if self.ps2_len > 0 {
                    self.ps2_keys = self.ps2_queue[self.ps2_head];
                    self.ps2_head = (self.ps2_head + 1) % self.ps2_queue.len();
                    self.ps2_len -= 1;
                    self.ps2_hold = 2;
                }
            }
            if let Some(ms) = self.ps2_mouse.as_mut() {
                let (mut x, mut y, mut z) = (0, 0, 0);
                let buttons = &mut self.ps2_buttons;
                hal::uefi::ps2::take_aux(|b| {
                    if let Some(mv) = ms.byte(b) {
                        (x, y, z, *buttons) = (x + mv.dx, y + mv.dy, z + mv.dz, mv.buttons);
                    }
                });
                mouse[1] = Some((x, y, z, self.ps2_buttons));
            }
            if self.i2c {
                // IO 코어가 돌면 쌓인 것을 가져가기만 함
                mouse[2] = Some(hal::uefi::i2ctp::main_poll(t, (hal::time::tsc() / self.tsc_ms) as u32));
            }
            drvboot::touch_tick();
            drvboot::board_tick();
            let mut both = self.usb_keys;
            for (a, b) in both.0.iter_mut().zip(self.ps2_keys.0) {
                *a &= b;
            }
            let pad = self.pads[0] | self.pads[1];
            // 눌려 있는 키: PS/2 와 마지막 USB 보고
            let mut held = self.ps2_held;
            for (bit, code) in [0x1D, 0x2A, 0x38, 0, 0x9D, 0x36, 0xB8, 0].into_iter().enumerate() {
                if self.last[0] & (1 << bit) != 0 && code != 0 {
                    held[code as usize] = true;
                }
            }
            for &u in &self.last[2..] {
                let code = keys::set1_of_hid(u);
                if code != 0 {
                    held[code as usize] = true;
                }
            }
            let mask = self.usb.as_deref().map_or(0, |st| st.pad_mask());
            // Start = 메뉴(F10), Select = 일시정지(F7 로 알림)
            let now = pad & 0xC0;
            let hit = now & !self.pad_keys;
            self.pad_keys = now;
            for (bit, hid) in [(0x40u8, 0x43u8), (0x80, 0x40)] {
                if hit & bit != 0 && n < pressed.len() {
                    pressed[n] = hid;
                    n += 1;
                }
            }
            spc::Polled { keys: both, pressed, n, pads: self.pads, face: self.faces, pad_mask: mask, held, mouse }
        }
    }
}
