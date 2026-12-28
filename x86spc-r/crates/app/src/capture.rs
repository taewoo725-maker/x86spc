//! 화면 저장(PrtSc → `\Screenshots\X86SPC_0001.png`)·소리 저장(LShift+F7 → `\Audio\X86SPC_0001.wav`)과 잠깐 알림.
//! C 판 `fe_state.inc` 와 같은 폴더·이름·꼴. 메모리는 처음 쓸 때 한 번 잡아 둠.

use hal::BspToken;

use crate::bootlog;
use crate::usbfs::Fs;

/// WAV 한 파일의 크기 (USB 모음 버퍼와 같음. 48 kHz 모노로 약 5분 40초)
const WAV_CAP: usize = 32 << 20;
const PNG_RAW: usize = 14 << 20;
const PNG_OUT: usize = 16 << 20;
const NOTE_MS: u64 = 2500;

pub struct Capture {
    png: Option<(&'static mut [u8], &'static mut [u8])>,
    wav: Option<&'static mut [u8]>,
    /// 녹음한 바이트 (머리 뺌)
    len: usize,
    pub recording: bool,
    note: ui::Txt<96>,
    until: u64,
}

/// `dir` 의 다음 빈 이름 `dir\X86SPC_nnnn.ext`
fn next_name(t: &BspToken, fs: &mut Fs, st: &mut Option<&mut io_boot::Storage>, dir: &str, ext: &str) -> Option<ui::Txt<64>> {
    let mut last = 0u32;
    let mut scan = |fs: &mut Fs, st: Option<&mut io_boot::Storage>| {
        fs.list(t, st, dir, &mut |name, _, _| {
            let b = name.as_bytes();
            if b.len() == 11 + ext.len() + 1 && b[..7].eq_ignore_ascii_case(b"X86SPC_") {
                let n = name.get(7..11).and_then(|s| s.parse().ok()).unwrap_or(0);
                last = last.max(n);
            }
        })
    };
    if !scan(fs, st.as_deref_mut()) {
        fs.mkdir(t, st.as_deref_mut(), dir);
        if !scan(fs, st.as_deref_mut()) {
            return None;
        }
    }
    let n = last + 1;
    if n > 9999 {
        return None;
    }
    let mut p = ui::Txt::<64>::new();
    p.push(dir).push("\\X86SPC_");
    for d in [1000, 100, 10, 1] {
        p.num(u64::from(n / d % 10));
    }
    p.push(".").push(ext);
    Some(p)
}

impl Capture {
    pub const fn new() -> Self {
        Self { png: None, wav: None, len: 0, recording: false, note: ui::Txt::new(), until: 0 }
    }

    fn say(&mut self, text: &str, name: &str, now_ms: u64) {
        self.note = ui::Txt::new();
        self.note.push(text).push(name.rsplit('\\').next().unwrap_or(""));
        self.until = now_ms + NOTE_MS;
    }

    /// 다른 곳의 알림을 같은 자리에 잠깐
    pub fn notify(&mut self, text: &str, now_ms: u64) {
        self.say(text, "", now_ms);
    }

    /// 지금 띄울 알림
    pub fn note(&self) -> Option<&str> {
        (self.until != 0).then(|| self.note.as_str())
    }

    /// 알림 시간이 지났으면 지우고 참
    pub fn expire(&mut self, now_ms: u64) -> bool {
        let gone = self.until != 0 && now_ms >= self.until;
        if gone {
            self.until = 0;
        }
        gone
    }

    /// `w`×`h` 그림을 PNG 로 저장. 화면이 아주 크면 정수배로 줄임
    #[allow(clippy::too_many_arguments)]
    pub fn screenshot(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, w: usize, h: usize, pixel: impl Fn(usize, usize) -> u32, now_ms: u64) {
        if self.png.is_none() {
            self.png = hal::uefi::alloc_pages(t, PNG_RAW, false).zip(hal::uefi::alloc_pages(t, PNG_OUT, false));
        }
        let mut shrink = 1;
        while (w / shrink * 3 + 1) * (h / shrink) > PNG_RAW {
            shrink += 1;
        }
        let done = next_name(t, fs, &mut st, "Screenshots", "png").filter(|path| {
            let Some((raw, out)) = self.png.as_mut() else { return false };
            let n = ui::png(w / shrink, h / shrink, |x, y| pixel(x * shrink, y * shrink), raw, out);
            n.is_some_and(|n| fs.save(t, st.as_deref_mut(), path.as_str(), &out[..n]))
        });
        bootlog::serial(format_args!("screenshot {}", done.as_ref().map_or("FAILED", |p| p.as_str())));
        match done {
            Some(p) => self.say("화면을 저장했습니다: ", p.as_str(), now_ms),
            None => self.say("화면을 저장하지 못했습니다", "", now_ms),
        }
    }

    pub fn start(&mut self, t: &BspToken, now_ms: u64) {
        if self.wav.is_none() {
            self.wav = hal::uefi::alloc_pages(t, WAV_CAP, false);
        }
        if self.wav.is_none() {
            self.say("소리 저장에 쓸 메모리가 없습니다", "", now_ms);
            return;
        }
        (self.len, self.recording) = (0, true);
        self.say("소리 녹음을 시작했습니다 (LShift+F7 로 멈춤)", "", now_ms);
    }

    /// 한 프레임 소리 (좌우를 합쳐 모노). 참 = 가득 참 ([`Capture::stop`] 을 불러야 함)
    pub fn feed(&mut self, (left, right, gain): (&[i16], &[i16], i32)) -> bool {
        let Some(w) = self.wav.as_mut().filter(|_| self.recording) else { return false };
        for (&l, &r) in left.iter().zip(right) {
            let Some(o) = w.get_mut(44 + self.len..46 + self.len) else { return true };
            let v = ((i32::from(l) + i32::from(r)) / 2 * gain / 1000).clamp(-32768, 32767) as i16;
            o.copy_from_slice(&v.to_le_bytes());
            self.len += 2;
        }
        false
    }

    /// 녹음을 끝내고 저장
    pub fn stop(&mut self, t: &BspToken, fs: &mut Fs, mut st: Option<&mut io_boot::Storage>, now_ms: u64) {
        if !core::mem::take(&mut self.recording) {
            return;
        }
        let done = next_name(t, fs, &mut st, "Audio", "wav").filter(|path| {
            let Some(w) = self.wav.as_mut() else { return false };
            w[..44].copy_from_slice(&ui::wav_header(self.len as u32));
            fs.save(t, st.as_deref_mut(), path.as_str(), &w[..44 + self.len])
        });
        bootlog::serial(format_args!("sound recording {}", done.as_ref().map_or("FAILED", |p| p.as_str())));
        match done {
            Some(p) => self.say("소리를 저장했습니다: ", p.as_str(), now_ms),
            None => self.say("소리를 저장하지 못했습니다", "", now_ms),
        }
    }
}
