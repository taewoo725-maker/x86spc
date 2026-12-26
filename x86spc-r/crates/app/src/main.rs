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

    const STACK: usize = 8 << 20;
    static POOL: rt_sched::Pool = rt_sched::Pool::new();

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
        say(&t, format_args!("X86SPC (Rust) {} - stage 1", env!("CARGO_PKG_VERSION")));
        let (tsc_hz, _) = hal::uefi::tsc_calibrate(&t);
        say(&t, format_args!("tsc {} MHz", tsc_hz / 1_000_000));
        let Some(stack) = hal::uefi::alloc_pages(&t, STACK, false) else {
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
            hal::uefi::connect_all(t);
        }
        let (mut ps2, mut fw_usb) = (false, 0);
        if firmware_input {
            ps2 = hal::uefi::ps2::start(t).present;
            if usbio.is_none() {
                fw_usb = hal::uefi::usbkbd::scan(t);
            }
            say(t, format_args!("input: PS/2 {ps2}, firmware USB keyboards {fw_usb}"));
        }
        let pool = rt_sched::uefi::start(t, &POOL, rt_sched::uefi::StartConfig { reserve: usize::from(usbio.is_some()), ..Default::default() });
        say(t, format_args!("workers: {} (cores {})", pool.workers, pool.cpus_enabled));
        // 기계 만들기는 2단계 (spc-core)
        let mut audio = open_sound(t);
        beep(t, &mut audio);
        say(t, format_args!("ready. keys are shown below; B = beep, Esc = power off"));

        let mut last = [0u8; 8];
        loop {
            let mut beep_now = false;
            let mut quit = false;
            if let Some(st) = usbio.as_mut() {
                while let Some(r) = st.poll_key_report() {
                    if r != last {
                        last = r;
                        say(t, format_args!("usb key: mod {:02X} keys {:02X} {:02X} {:02X}", r[0], r[2], r[3], r[4]));
                        quit |= r[2..].contains(&0x29);
                        beep_now |= r[2..].contains(&0x05);
                    }
                }
                drvboot::tick(st);
                drvboot::usb_sound_tick(st);
            }
            if ps2 {
                hal::uefi::ps2::poll(t, |c| {
                    say(t, format_args!("ps2 key: {c:02X}"));
                    quit |= c == 0x01;
                    beep_now |= c == 0x30;
                });
            }
            if fw_usb > 0 {
                hal::uefi::usbkbd::poll(t, |i, r| {
                    say(t, format_args!("fw usb key {i}: keys {:02X} {:02X}", r[2], r[3]));
                    quit |= r[2..].contains(&0x29);
                    beep_now |= r[2..].contains(&0x05);
                });
            }
            drvboot::touch_tick();
            drvboot::board_tick();
            if beep_now {
                beep(t, &mut audio);
            }
            if quit {
                break;
            }
            hal::uefi::stall(t, 1000);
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

    /// 0.3 초 삑 (약 750 Hz 네모파)
    fn beep(t: &BspToken, audio: &mut Option<hal::hda::Hda>) {
        let Some(h) = audio.as_mut() else { return };
        for (i, s) in h.ring().iter_mut().enumerate() {
            *s = if (i / 2 / 32) % 2 == 0 { 3000 } else { -3000 };
        }
        h.flush(0, hal::hda::RING_FRAMES);
        hal::uefi::stall(t, 300_000);
        h.ring().fill(0);
        h.flush(0, hal::hda::RING_FRAMES);
    }
}
