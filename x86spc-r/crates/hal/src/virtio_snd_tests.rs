// made in Kim.T.W. 수정일 : 2026-11-28
//! 호스트 시험: 가짜 virtio-snd 장치(공통 설정·가상큐 넷·알림·장치 설정·스트림 상태기계 흉내)로
//! 초기화·기능 협상·정보 조회·SET_PARAMS·PREPARE·미리 채움·START·버퍼 채우기·위치·멈춤·RELEASE·사건·복구를 확인한다.
//! 실제 장치와의 일치는 QEMU(`-device virtio-sound-pci`)에서 — 여기서는 우리 논리를 시험한다.

use crate::virtio_snd::*;
use std::cell::RefCell;
use std::rc::Rc;

const BASE: u64 = 0x5000_0000;
const MULT: u32 = 4;

#[derive(Clone, Copy, Default)]
struct Q {
    size: u16,
    desc: u64,
    driver: u64,
    device: u64,
    enable: u16,
    msix: u16,
    avail_seen: u16,
    used_idx: u16,
}

/// 가짜 장치의 스트림 하나
#[derive(Clone, Copy)]
struct SimStream {
    info: [u8; 32],
    /// 0 없음 1 매개변수 2 준비 3 시작 4 멈춤 5 놓음
    state: u8,
}

fn pcm_info(dir: u8, formats: u64, rates: u64, ch_min: u8, ch_max: u8) -> [u8; 32] {
    let mut b = [0u8; 32];
    b[8..16].copy_from_slice(&formats.to_le_bytes());
    b[16..24].copy_from_slice(&rates.to_le_bytes());
    b[24] = dir;
    b[25] = ch_min;
    b[26] = ch_max;
    b
}

const S16_48K: (u64, u64) = (1 << 5, 1 << 7);

struct Sim {
    mem: Vec<u8>,
    q: [Q; 4],
    sel: u16,
    status: u8,
    feat_sel: u32,
    drv_sel: u32,
    drv_feat: [u32; 2],
    off_hi: u32,
    qmax: [u16; 4],
    num_queues: u16,
    jacks: u32,
    chmaps: u32,
    streams: Vec<SimStream>,
    clock: u64,
    /// 받은 제어 요청 코드 차례
    ctl_log: Vec<u32>,
    /// SET_PARAMS 요청 원본
    params: Vec<[u8; 24]>,
    /// JACK_INFO 에 NOT_SUPP 로 답함(QEMU 처럼)
    jack_not_supp: bool,
    /// 제어 큐에 답하지 않음
    ctl_silent: bool,
    /// 장치가 꺼내 둔(복사한) tx 버퍼: (머리 서술자, 스트림, PCM)
    tx_queue: Vec<(u16, u32, Vec<u8>)>,
    /// START 를 받기 전에 꺼낸 tx 버퍼 수
    tx_before_start: usize,
    /// 재생된 샘플(좌·우 번갈아)
    played: Vec<i16>,
    /// 다음 tx 완료 상태 코드
    tx_status: u32,
    resets: u32,
    kicks: [u32; 4],
    /// 마지막으로 본 eventq avail 수
    evt_seen: u16,
}

type Shared = Rc<RefCell<Sim>>;

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Common,
    Notify,
    Dev,
}
struct Reg(Shared, Which);
struct SimMem(Shared);

fn new_sim() -> Shared {
    Rc::new(RefCell::new(Sim {
        mem: vec![0; MEM_BYTES],
        q: [Q::default(); 4],
        sel: 0,
        status: 0,
        feat_sel: 0,
        drv_sel: 0,
        drv_feat: [0; 2],
        off_hi: 1 | 2, // VERSION_1 + ACCESS_PLATFORM
        qmax: [64, 64, 64, 64],
        num_queues: 4,
        jacks: 0,
        chmaps: 0,
        streams: vec![
            SimStream { info: pcm_info(D_OUTPUT, S16_48K.0 | 1 << 3, S16_48K.1 | 1 << 6, 1, 2), state: 0 },
            SimStream { info: pcm_info(D_INPUT, S16_48K.0, S16_48K.1, 1, 2), state: 0 },
        ],
        clock: 1_000,
        ctl_log: Vec::new(),
        params: Vec::new(),
        jack_not_supp: true,
        ctl_silent: false,
        tx_queue: Vec::new(),
        tx_before_start: 0,
        played: Vec::new(),
        tx_status: S_OK,
        resets: 0,
        kicks: [0; 4],
        evt_seen: 0,
    }))
}

impl Sim {
    fn off(&self, a: u64) -> usize {
        (a - BASE) as usize
    }
    fn m16(&self, o: usize) -> u16 {
        u16::from_le_bytes(self.mem[o..o + 2].try_into().unwrap())
    }
    fn m32(&self, o: usize) -> u32 {
        u32::from_le_bytes(self.mem[o..o + 4].try_into().unwrap())
    }
    fn set16(&mut self, o: usize, v: u16) {
        self.mem[o..o + 2].copy_from_slice(&v.to_le_bytes());
    }
    fn set32(&mut self, o: usize, v: u32) {
        self.mem[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn reset(&mut self) {
        self.resets += 1;
        self.status = 0;
        self.drv_feat = [0; 2];
        self.q = [Q::default(); 4];
        for s in &mut self.streams {
            s.state = 0;
        }
        self.tx_queue.clear();
        self.evt_seen = 0;
    }

    /// 서술자 `i` → (주소, 길이, 플래그, next)
    fn desc(&self, qi: usize, i: u16) -> (u64, u32, u16, u16) {
        let o = self.off(self.q[qi].desc) + usize::from(i) * 16;
        let addr = u64::from(self.m32(o)) | (u64::from(self.m32(o + 4)) << 32);
        (addr, self.m32(o + 8), self.m16(o + 12), self.m16(o + 14))
    }

    /// 큐의 avail 에서 아직 안 본 머리 하나
    fn take_avail(&mut self, qi: usize) -> Option<u16> {
        let q = self.q[qi];
        let a = self.off(q.driver);
        let idx = self.m16(a + 2);
        if idx == q.avail_seen {
            return None;
        }
        let slot = usize::from(q.avail_seen) % usize::from(q.size);
        let head = self.m16(a + 4 + 2 * slot);
        self.q[qi].avail_seen = q.avail_seen.wrapping_add(1);
        Some(head)
    }

    fn push_used(&mut self, qi: usize, head: u16, len: u32) {
        let q = self.q[qi];
        let u = self.off(q.device);
        let slot = usize::from(q.used_idx) % usize::from(q.size);
        self.set32(u + 4 + 8 * slot, u32::from(head));
        self.set32(u + 4 + 8 * slot + 4, len);
        let ni = q.used_idx.wrapping_add(1);
        self.q[qi].used_idx = ni;
        self.set16(u + 2, ni);
    }

    /// 사슬을 따라 (읽기 바이트 모음, 쓰기 서술자 목록(주소, 길이))
    fn chain(&self, qi: usize, head: u16) -> (Vec<u8>, Vec<(u64, u32)>) {
        let mut rd = Vec::new();
        let mut wr = Vec::new();
        let mut i = head;
        for _ in 0..16 {
            let (a, l, f, n) = self.desc(qi, i);
            if f & 2 != 0 {
                wr.push((a, l));
            } else {
                assert!(wr.is_empty(), "읽기 서술자가 쓰기 서술자 뒤에 있음");
                let o = self.off(a);
                rd.extend_from_slice(&self.mem[o..o + l as usize]);
            }
            if f & 1 == 0 {
                break;
            }
            i = n;
        }
        (rd, wr)
    }

    fn write_out(&mut self, wr: &[(u64, u32)], data: &[u8]) -> u32 {
        let mut k = 0;
        for &(a, l) in wr {
            let o = self.off(a);
            let n = (l as usize).min(data.len() - k);
            self.mem[o..o + n].copy_from_slice(&data[k..k + n]);
            k += n;
            if k == data.len() {
                break;
            }
        }
        k as u32
    }

    fn on_notify(&mut self, qi: u16) {
        let qi = usize::from(qi);
        self.kicks[qi] += 1;
        if self.status & 4 == 0 {
            panic!("DRIVER_OK 전에 알림");
        }
        match qi {
            0 => self.do_ctl(),
            2 => self.do_tx(),
            _ => {}
        }
    }

    fn do_ctl(&mut self) {
        if self.ctl_silent {
            return;
        }
        while let Some(h) = self.take_avail(0) {
            let (rd, wr) = self.chain(0, h);
            let code = u32::from_le_bytes(rd[0..4].try_into().unwrap());
            self.ctl_log.push(code);
            let mut resp = vec![0u8; 4];
            let st = self.handle_ctl(code, &rd, &mut resp);
            resp[0..4].copy_from_slice(&st.to_le_bytes());
            let n = self.write_out(&wr, &resp);
            self.push_used(0, h, n);
        }
    }

    fn handle_ctl(&mut self, code: u32, rd: &[u8], resp: &mut Vec<u8>) -> u32 {
        let le = |o: usize| u32::from_le_bytes(rd[o..o + 4].try_into().unwrap());
        match code {
            R_JACK_INFO if self.jack_not_supp => S_NOT_SUPP,
            R_JACK_INFO => {
                let (start, count) = (le(4), le(8));
                if start + count > self.jacks {
                    return S_BAD_MSG;
                }
                for i in 0..count {
                    let mut j = [0u8; 24];
                    j[16] = u8::from(i % 2 == 0);
                    resp.extend_from_slice(&j);
                }
                S_OK
            }
            R_PCM_INFO => {
                let (start, count, size) = (le(4), le(8), le(12));
                if start + count > self.streams.len() as u32 || size != 32 {
                    return S_BAD_MSG;
                }
                for i in start..start + count {
                    resp.extend_from_slice(&self.streams[i as usize].info);
                }
                S_OK
            }
            R_CHMAP_INFO => {
                if le(4) + le(8) > self.chmaps {
                    return S_BAD_MSG;
                }
                resp.extend_from_slice(&vec![0u8; 24 * le(8) as usize]);
                S_OK
            }
            R_PCM_SET_PARAMS => {
                assert_eq!(rd.len(), 24);
                self.params.push(rd.try_into().unwrap());
                let id = le(4) as usize;
                let Some(s) = self.streams.get(id).copied() else { return S_BAD_MSG };
                let (buf, per) = (le(8), le(12));
                if per == 0 || buf % per != 0 {
                    return S_BAD_MSG;
                }
                let p = PcmInfo::parse(&s.info);
                if p.formats & (1 << rd[21]) == 0 || p.rates & (1 << rd[22]) == 0 || rd[20] < p.ch_min || rd[20] > p.ch_max || le(16) & 3 != 0 {
                    return S_NOT_SUPP;
                }
                if !matches!(s.state, 0 | 1 | 2 | 5) {
                    return S_BAD_MSG;
                }
                self.streams[id].state = 1;
                S_OK
            }
            R_PCM_PREPARE | R_PCM_RELEASE | R_PCM_START | R_PCM_STOP => {
                let id = le(4) as usize;
                let Some(s) = self.streams.get(id).copied() else { return S_BAD_MSG };
                // p187 의 허용 전이
                let (ok, next) = match code {
                    R_PCM_PREPARE => (matches!(s.state, 1 | 2 | 5), 2),
                    R_PCM_START => (matches!(s.state, 2 | 4), 3),
                    R_PCM_STOP => (s.state == 3, 4),
                    _ => (matches!(s.state, 2 | 4), 5),
                };
                if !ok {
                    return S_BAD_MSG;
                }
                if code == R_PCM_RELEASE {
                    // p190: 남은 I/O 를 모두 끝낸 뒤에 답한다
                    self.complete_all();
                }
                self.streams[id].state = next;
                S_OK
            }
            _ => S_NOT_SUPP,
        }
    }

    fn do_tx(&mut self) {
        while let Some(h) = self.take_avail(2) {
            let (rd, wr) = self.chain(2, h);
            assert_eq!(wr.len(), 1, "상태 서술자 하나");
            assert_eq!(wr[0].1, 8);
            let sid = u32::from_le_bytes(rd[0..4].try_into().unwrap());
            if !self.streams.get(sid as usize).is_some_and(|s| s.state == 3) {
                self.tx_before_start += 1;
            }
            // QEMU 처럼 꺼낼 때 복사해 둔다
            self.tx_queue.push((h, sid, rd[4..].to_vec()));
        }
    }

    /// 시작 상태면 버퍼 `n` 개를 소비(재생)하고 돌려준다
    fn play(&mut self, n: usize) -> usize {
        let mut k = 0;
        while k < n && !self.tx_queue.is_empty() {
            let sid = self.tx_queue[0].1 as usize;
            if self.streams[sid].state != 3 {
                break;
            }
            let (h, _, pcm) = self.tx_queue.remove(0);
            self.take_pcm(&pcm);
            self.finish_tx(h);
            k += 1;
        }
        k
    }

    fn finish_tx(&mut self, h: u16) {
        let (_, wr) = self.chain(2, h);
        let mut st = [0u8; 8];
        st[0..4].copy_from_slice(&self.tx_status.to_le_bytes());
        st[4..8].copy_from_slice(&(1024u32).to_le_bytes());
        self.write_out(&wr, &st);
        self.push_used(2, h, 8);
    }

    fn take_pcm(&mut self, pcm: &[u8]) {
        for c in pcm.as_chunks::<2>().0 {
            self.played.push(i16::from_le_bytes(*c));
        }
    }

    fn complete_all(&mut self) {
        let q = std::mem::take(&mut self.tx_queue);
        for (h, _, pcm) in q {
            self.take_pcm(&pcm);
            self.finish_tx(h);
        }
    }

    /// 사건 하나를 eventq 버퍼에 써 넣는다
    fn raise(&mut self, code: u32, data: u32) -> bool {
        let Some(h) = self.take_avail(1) else { return false };
        let (_, wr) = self.chain(1, h);
        let mut e = [0u8; 8];
        e[0..4].copy_from_slice(&code.to_le_bytes());
        e[4..8].copy_from_slice(&data.to_le_bytes());
        self.write_out(&wr, &e);
        self.push_used(1, h, 8);
        true
    }

    fn evt_avail_count(&self) -> u16 {
        let a = self.off(self.q[1].driver);
        self.m16(a + 2).wrapping_sub(self.q[1].avail_seen)
    }
}

impl Regs for Reg {
    fn r8(&self, off: usize) -> u8 {
        let s = self.0.borrow();
        match (self.1, off) {
            (Which::Common, 20) => s.status,
            _ => 0,
        }
    }
    fn r16(&self, off: usize) -> u16 {
        let s = self.0.borrow();
        if self.1 != Which::Common {
            return 0;
        }
        let q = s.q.get(usize::from(s.sel)).copied().unwrap_or_default();
        match off {
            18 => s.num_queues,
            22 => s.sel,
            24 => {
                if q.size == 0 {
                    s.qmax.get(usize::from(s.sel)).copied().unwrap_or(0)
                } else {
                    q.size
                }
            }
            26 => q.msix,
            28 => q.enable,
            30 => s.sel * 2, // queue_notify_off
            _ => 0,
        }
    }
    fn r32(&self, off: usize) -> u32 {
        let s = self.0.borrow();
        match self.1 {
            Which::Common => match off {
                4 if s.feat_sel == 1 => s.off_hi,
                _ => 0,
            },
            Which::Dev => match off {
                0 => s.jacks,
                4 => s.streams.len() as u32,
                8 => s.chmaps,
                _ => 0,
            },
            Which::Notify => 0,
        }
    }
    fn w8(&self, off: usize, v: u8) {
        let mut s = self.0.borrow_mut();
        if self.1 == Which::Common && off == 20 {
            if v == 0 {
                s.reset();
                return;
            }
            let mut v = v;
            if v & 8 != 0 && s.status & 8 == 0 {
                // FEATURES_OK: VERSION_1 이 있고 내놓지 않은 비트가 없어야
                let ok = s.drv_feat[1] & 1 != 0 && s.drv_feat[1] & !s.off_hi == 0 && s.drv_feat[0] == 0;
                if !ok {
                    v &= !8;
                }
            }
            s.status = v;
        }
    }
    fn w16(&self, off: usize, v: u16) {
        let n = {
            let mut s = self.0.borrow_mut();
            match self.1 {
                Which::Common => {
                    let sel = usize::from(s.sel);
                    match off {
                        22 => s.sel = v,
                        24 if sel < 4 => s.q[sel].size = v,
                        26 if sel < 4 => s.q[sel].msix = v,
                        28 if sel < 4 => s.q[sel].enable = v,
                        _ => {}
                    }
                    None
                }
                Which::Notify => {
                    assert_eq!(off % (MULT as usize), 0);
                    assert_eq!(off / MULT as usize, usize::from(v) * 2, "알림 위치 = notify_off × 배수");
                    Some(v)
                }
                Which::Dev => None,
            }
        };
        if let Some(q) = n {
            self.0.borrow_mut().on_notify(q);
        }
    }
    fn w32(&self, off: usize, v: u32) {
        let mut s = self.0.borrow_mut();
        if self.1 != Which::Common {
            return;
        }
        let sel = usize::from(s.sel);
        let lo = |a: u64| (a & !0xFFFF_FFFF) | u64::from(v);
        let hi = |a: u64| (a & 0xFFFF_FFFF) | (u64::from(v) << 32);
        match off {
            0 => s.feat_sel = v,
            8 => s.drv_sel = v,
            12 => {
                let i = (s.drv_sel as usize).min(1);
                s.drv_feat[i] = v;
            }
            32 if sel < 4 => s.q[sel].desc = lo(s.q[sel].desc),
            36 if sel < 4 => s.q[sel].desc = hi(s.q[sel].desc),
            40 if sel < 4 => s.q[sel].driver = lo(s.q[sel].driver),
            44 if sel < 4 => s.q[sel].driver = hi(s.q[sel].driver),
            48 if sel < 4 => s.q[sel].device = lo(s.q[sel].device),
            52 if sel < 4 => s.q[sel].device = hi(s.q[sel].device),
            _ => {}
        }
    }
    fn delay_us(&self, us: u32) {
        self.0.borrow_mut().clock += u64::from(us);
    }
    fn now_us(&self) -> u64 {
        self.0.borrow().clock
    }
}

impl Dma for SimMem {
    fn dev_base(&self) -> u64 {
        BASE
    }
    fn size(&self) -> usize {
        self.0.borrow().mem.len()
    }
    fn r32(&self, off: usize) -> u32 {
        self.0.borrow().m32(off)
    }
    fn w32(&self, off: usize, v: u32) {
        self.0.borrow_mut().set32(off, v);
    }
    fn read(&self, off: usize, out: &mut [u8]) {
        out.copy_from_slice(&self.0.borrow().mem[off..off + out.len()]);
    }
    fn write(&self, off: usize, data: &[u8]) {
        self.0.borrow_mut().mem[off..off + data.len()].copy_from_slice(data);
    }
}

type Drv = VirtioSnd<Reg, SimMem, Vec<i16>>;

fn try_open(sim: &Shared) -> Result<Drv, InitError> {
    VirtioSnd::init(
        Reg(sim.clone(), Which::Common),
        Reg(sim.clone(), Which::Notify),
        Reg(sim.clone(), Which::Dev),
        MULT,
        SimMem(sim.clone()),
        vec![0i16; RING_FRAMES * 2],
    )
    .map_err(|f| f.err)
}

fn open(sim: &Shared) -> Drv {
    try_open(sim).unwrap_or_else(|e| panic!("init 실패: {e:?}"))
}

/// 링의 주기 `p` 를 알아볼 수 있는 값으로 채운다
fn fill_period(d: &mut Drv, p: usize, tag: i16) {
    let r = d.ring();
    for k in 0..PERIOD_FRAMES {
        let f = (p * PERIOD_FRAMES + k) % RING_FRAMES;
        r[f * 2] = tag;
        r[f * 2 + 1] = -tag;
    }
}

fn advance(sim: &Shared, us: u64) {
    sim.borrow_mut().clock += us;
}

// ---------------------------------------------------------------- 시험
#[test]
fn ids_and_layout_match_spec() {
    assert_eq!(PCI_VENDOR, 0x1AF4);
    assert_eq!(PCI_DEVICE, 0x1040 + 25);
    assert_eq!(R_PCM_INFO, 0x0100);
    assert_eq!(R_PCM_STOP, 0x0105);
    assert_eq!(R_CHMAP_INFO, 0x0200);
    assert_eq!(EVT_PCM_XRUN, 0x1101);
    assert_eq!(S_IO_ERR, 0x8003);
    let r = set_params_req(3);
    assert_eq!(u32::from_le_bytes(r[0..4].try_into().unwrap()), 0x0101);
    assert_eq!(u32::from_le_bytes(r[4..8].try_into().unwrap()), 3);
    assert_eq!(u32::from_le_bytes(r[8..12].try_into().unwrap()), RING_BYTES as u32);
    assert_eq!(u32::from_le_bytes(r[12..16].try_into().unwrap()), PERIOD_BYTES as u32);
    assert_eq!(u32::from_le_bytes(r[16..20].try_into().unwrap()), 0);
    assert_eq!(&r[20..24], &[2, 5, 7, 0]);
    let l = layout(64);
    assert_eq!(l.avail, 1024);
    assert_eq!(l.used % 4, 0);
    assert!(l.end <= 4096);
    assert_eq!(pick_queue_size(256, 32), 32);
    assert_eq!(pick_queue_size(12, 64), 8);
    assert_eq!(pick_queue_size(1, 64), 0);
}

#[test]
fn caps_parse() {
    // 0x40: 공통(BAR4, 0x0000, 0x38) → 0x50: ISR → 0x60: 장치(BAR4 0x2000 len 12) → 0x70: 알림(BAR4 0x3000 len 0x1000, 배수 4)
    let space = |o: u32| -> Option<u32> {
        Some(match o {
            0x04 => 0x0010_0000,
            0x34 => 0x40,
            0x40 => 0x0110_5009,
            0x44 => 4,
            0x48 => 0,
            0x4C => 0x38,
            0x50 => 0x0310_6009,
            0x54 => 4,
            0x58 => 0x1000,
            0x5C => 4,
            0x60 => 0x0410_7009,
            0x64 => 4,
            0x68 => 0x2000,
            0x6C => 12,
            0x70 => 0x0214_0009,
            0x74 => 4,
            0x78 => 0x3000,
            0x7C => 0x1000,
            0x80 => 4,
            _ => 0,
        })
    };
    let c = parse_caps(space);
    assert_eq!(c.common, Some(Region { bar: 4, off: 0, len: 0x38 }));
    assert_eq!(c.notify, Some((Region { bar: 4, off: 0x3000, len: 0x1000 }, 4)));
    assert_eq!(c.device, Some(Region { bar: 4, off: 0x2000, len: 12 }));
    assert!(c.usable());
    // 장치 설정이 12 바이트보다 짧으면 못 씀
    let short = Caps { device: Some(Region { bar: 4, off: 0x2000, len: 8 }), ..c };
    assert!(!short.usable());
    // 기능 목록이 없으면 빈 결과
    assert_eq!(parse_caps(|o| Some(if o == 4 { 0 } else { 0x40 })), Caps::default());
}

#[test]
fn init_negotiates_and_starts() {
    let sim = new_sim();
    let d = open(&sim);
    let s = sim.borrow();
    // 상태: ACK|DRIVER|FEATURES_OK|DRIVER_OK
    assert_eq!(s.status, 1 | 2 | 8 | 4);
    // 기능: VERSION_1 + ACCESS_PLATFORM(내놓았으므로), 아래 32 는 0
    assert_eq!(s.drv_feat, [0, 1 | 2]);
    assert!(d.accepted_access_platform());
    // 큐 넷 모두 켜짐, 벡터 없음
    for q in &s.q {
        assert_eq!(q.enable, 1);
        assert_eq!(q.msix, 0xFFFF);
        assert!(q.size.is_power_of_two());
    }
    assert_eq!(s.q[1].size as usize, EVT_BUFS);
    assert_eq!(s.q[2].size as usize, TX_SLOTS * 2);
    // 제어 요청 차례: PCM_INFO → SET_PARAMS → PREPARE → START (jacks·chmaps 0 이면 안 물음)
    assert_eq!(s.ctl_log, vec![R_PCM_INFO, R_PCM_SET_PARAMS, R_PCM_PREPARE, R_PCM_START]);
    assert_eq!(s.params.len(), 1);
    assert_eq!(s.params[0], set_params_req(0));
    // 미리 채움: START 전에 lead 개
    assert_eq!(s.tx_before_start, DEFAULT_LEAD);
    assert_eq!(s.tx_queue.len(), DEFAULT_LEAD);
    // eventq 는 빈 버퍼로 채워짐
    assert_eq!(s.evt_avail_count() as usize, EVT_BUFS);
    drop(s);
    assert!(d.running());
    assert_eq!(d.state(), PcmState::Started);
    assert_eq!(d.stream().0, 0);
    assert_eq!(d.config(), (0, 2, 0, 0));
    assert_eq!(d.slots(), TX_SLOTS);
    assert_eq!(d.in_flight(), DEFAULT_LEAD);
    assert_eq!(d.raw_pos(), 0);
    assert!(!d.digital());
}

#[test]
fn picks_first_fitting_output_stream() {
    let sim = new_sim();
    {
        let mut s = sim.borrow_mut();
        s.streams = vec![
            SimStream { info: pcm_info(D_INPUT, S16_48K.0, S16_48K.1, 1, 2), state: 0 },
            SimStream { info: pcm_info(D_OUTPUT, S16_48K.0, 1 << 6, 1, 2), state: 0 }, // 44100 만
            SimStream { info: pcm_info(D_OUTPUT, S16_48K.0, S16_48K.1, 1, 1), state: 0 }, // 모노만
            SimStream { info: pcm_info(D_OUTPUT, S16_48K.0, S16_48K.1, 2, 8), state: 0 },
        ];
    }
    let d = open(&sim);
    assert_eq!(d.stream().0, 3);
    assert_eq!(sim.borrow().params[0], set_params_req(3));
    // tx 머리의 stream_id 도 3
    assert!(sim.borrow().tx_queue.iter().all(|t| t.1 == 3));
}

#[test]
fn no_fitting_stream_is_unsupported_and_resets() {
    let sim = new_sim();
    sim.borrow_mut().streams = vec![SimStream { info: pcm_info(D_OUTPUT, 1 << 17, S16_48K.1, 1, 2), state: 0 }]; // S32 만
    assert_eq!(try_open(&sim).err(), Some(InitError::NoStream));
    assert_eq!(sim.borrow().status, 0, "실패하면 리셋해 둔다");
    // 스트림이 하나도 없음
    let sim = new_sim();
    sim.borrow_mut().streams.clear();
    assert_eq!(try_open(&sim).err(), Some(InitError::NoStream));
}

#[test]
fn legacy_device_without_version1_refused() {
    let sim = new_sim();
    sim.borrow_mut().off_hi = 0;
    assert_eq!(try_open(&sim).err(), Some(InitError::Features));
    assert_eq!(sim.borrow().status, 0);
}

#[test]
fn too_few_queues_or_bad_memory() {
    let sim = new_sim();
    sim.borrow_mut().num_queues = 2;
    assert_eq!(try_open(&sim).err(), Some(InitError::Queue));
    let sim = new_sim();
    sim.borrow_mut().mem.truncate(MEM_BYTES - 4096);
    assert_eq!(try_open(&sim).err(), Some(InitError::MemTooSmall));
    // 링 길이 틀림
    let sim = new_sim();
    let r = VirtioSnd::init(Reg(sim.clone(), Which::Common), Reg(sim.clone(), Which::Notify), Reg(sim.clone(), Which::Dev), MULT, SimMem(sim.clone()), vec![0i16; 100]);
    assert_eq!(r.err().map(|f| f.err), Some(InitError::BadRing));
}

#[test]
fn jack_not_supp_tolerated_and_jack_info_read() {
    // QEMU 처럼 JACK_INFO 에 NOT_SUPP — 그래도 연다
    let sim = new_sim();
    sim.borrow_mut().jacks = 2;
    let d = open(&sim);
    assert_eq!(sim.borrow().ctl_log[0], R_JACK_INFO);
    assert_eq!(d.config().3, 0);
    // 답하는 장치: 짝수 번 잭이 꽂힘 → 3 개 중 2 개
    let sim = new_sim();
    {
        let mut s = sim.borrow_mut();
        s.jacks = 3;
        s.chmaps = 1;
        s.jack_not_supp = false;
    }
    let d = open(&sim);
    assert_eq!(d.config(), (3, 2, 1, 2));
    assert_eq!(sim.borrow().ctl_log, vec![R_JACK_INFO, R_PCM_INFO, R_CHMAP_INFO, R_PCM_SET_PARAMS, R_PCM_PREPARE, R_PCM_START]);
}

#[test]
fn control_timeout_reported() {
    let sim = new_sim();
    sim.borrow_mut().ctl_silent = true;
    assert_eq!(try_open(&sim).err(), Some(InitError::Ctl(R_PCM_INFO, 0)));
}

#[test]
fn ring_data_reaches_device_in_order_and_position_moves() {
    let sim = new_sim();
    let mut d = open(&sim);
    // 미리 채운 lead 개는 0 (링이 비어 있었음). 그 뒤 주기들에 표시를 쓰고 넘김
    for p in 0..40 {
        fill_period(&mut d, p, (p as i16 + 1) * 10);
    }
    let mut played_periods = 0;
    for _ in 0..30 {
        sim.borrow_mut().play(1);
        played_periods += 1;
        // 셸이 쓰기 뒤 flush → service 로 다음 주기를 넘긴다
        d.flush(0, 0);
        assert_eq!(d.raw_pos() as usize, (played_periods % RING_PERIODS) * PERIOD_BYTES);
        assert!(d.in_flight() <= d.lead());
    }
    let s = sim.borrow();
    assert_eq!(s.played.len(), 30 * PERIOD_FRAMES * 2);
    // 처음 lead 주기는 미리 채운 0
    assert!(s.played[..DEFAULT_LEAD * PERIOD_FRAMES * 2].iter().all(|&v| v == 0));
    // 그 뒤는 주기 p 의 표시 (좌 = tag, 우 = -tag)
    for p in DEFAULT_LEAD..30 {
        let tag = (p as i16 + 1) * 10;
        let chunk = &s.played[p * PERIOD_FRAMES * 2..(p + 1) * PERIOD_FRAMES * 2];
        assert!(chunk.as_chunks::<2>().0.iter().all(|c| c[0] == tag && c[1] == -tag), "주기 {p}");
    }
    drop(s);
    assert_eq!(d.stats().tx_ok, 30);
    assert_eq!(d.stats().latency_bytes, 1024);
}

#[test]
fn raw_pos_counts_unreaped_completions_and_wraps() {
    let sim = new_sim();
    let mut d = open(&sim);
    // 거두기 전에도 위치가 움직인다(&self 로 읽기)
    sim.borrow_mut().play(3);
    assert_eq!(d.raw_pos() as usize, 3 * PERIOD_BYTES);
    // 링 한 바퀴 넘게 돌리면 링 안으로 돈다
    for _ in 0..(RING_PERIODS + 5) {
        d.service();
        sim.borrow_mut().play(1);
    }
    d.service();
    let total = d.consumed_periods() as usize;
    assert_eq!(total, 3 + RING_PERIODS + 5);
    assert_eq!(d.raw_pos() as usize, (total % RING_PERIODS) * PERIOD_BYTES);
    assert!(d.raw_pos() < RING_BYTES as u32);
}

#[test]
fn lead_is_bounded_and_adjustable() {
    let sim = new_sim();
    let mut d = open(&sim);
    for _ in 0..5 {
        d.service();
    }
    assert_eq!(sim.borrow().tx_queue.len(), DEFAULT_LEAD, "소비가 없으면 더 넘기지 않음");
    d.set_lead(100);
    assert_eq!(d.lead(), TX_SLOTS);
    d.service();
    assert_eq!(sim.borrow().tx_queue.len(), TX_SLOTS);
    d.set_lead(0);
    assert_eq!(d.lead(), 1);
}

#[test]
fn small_tx_queue_reduces_slots() {
    let sim = new_sim();
    sim.borrow_mut().qmax = [64, 64, 12, 64]; // txq 최대 12 → 8 → 슬롯 4
    let d = open(&sim);
    assert_eq!(sim.borrow().q[2].size, 8);
    assert_eq!(d.slots(), 4);
    assert_eq!(d.lead(), 4);
    assert_eq!(d.in_flight(), 4);
}

#[test]
fn mute_sends_zeros() {
    let sim = new_sim();
    let mut d = open(&sim);
    for p in 0..RING_PERIODS {
        fill_period(&mut d, p, 1000);
    }
    d.set_mute(true);
    assert!(d.muted());
    sim.borrow_mut().play(DEFAULT_LEAD);
    d.service();
    sim.borrow_mut().play(DEFAULT_LEAD);
    let s = sim.borrow();
    assert_eq!(s.played.len(), 2 * DEFAULT_LEAD * PERIOD_FRAMES * 2);
    assert!(s.played.iter().all(|&v| v == 0));
}

#[test]
fn stop_and_restart() {
    let sim = new_sim();
    let mut d = open(&sim);
    assert!(d.stop());
    assert_eq!(d.state(), PcmState::Stopped);
    assert!(!d.running());
    assert_eq!(*sim.borrow().ctl_log.last().unwrap(), R_PCM_STOP);
    // 멈춘 동안 장치는 소비하지 않고, 우리도 더 넘기지 않음
    assert_eq!(sim.borrow_mut().play(5), 0);
    d.service();
    assert_eq!(sim.borrow().tx_queue.len(), DEFAULT_LEAD);
    // 두 번 멈춤은 그냥 성공
    assert!(d.stop());
    assert_eq!(sim.borrow().ctl_log.iter().filter(|&&c| c == R_PCM_STOP).count(), 1);
    // 다시 시작 — 남은 버퍼부터 이어서
    assert!(d.start());
    assert!(d.running());
    assert_eq!(*sim.borrow().ctl_log.last().unwrap(), R_PCM_START);
    assert_eq!(sim.borrow_mut().play(2), 2);
    d.service();
    assert_eq!(d.in_flight(), DEFAULT_LEAD);
}

#[test]
fn silence_clears_ring_and_stops() {
    let sim = new_sim();
    let mut d = open(&sim);
    fill_period(&mut d, 0, 77);
    d.silence();
    assert!(d.ring().iter().all(|&v| v == 0));
    assert_eq!(d.state(), PcmState::Stopped);
}

#[test]
fn shutdown_releases_and_resets() {
    let sim = new_sim();
    let mut d = open(&sim);
    let r0 = sim.borrow().resets;
    d.shutdown();
    let s = sim.borrow();
    let n = s.ctl_log.len();
    assert_eq!(&s.ctl_log[n - 2..], &[R_PCM_STOP, R_PCM_RELEASE]);
    // RELEASE 는 남은 I/O 를 모두 끝낸 뒤 답함 → 우리가 다 거둠
    assert!(s.tx_queue.is_empty());
    assert_eq!(s.resets, r0 + 1);
    assert_eq!(s.status, 0);
    drop(s);
    assert_eq!(d.in_flight(), 0);
    assert_eq!(d.stats().tx_ok as usize, DEFAULT_LEAD);
    assert!(!d.running());
    assert_eq!(d.raw_pos(), 0);
    // 끝낸 뒤엔 아무것도 안 함
    d.service();
    assert!(!d.start());
    assert!(!d.reopen());
    let (_c, m, ring) = d.into_parts();
    assert_eq!(m.size(), MEM_BYTES);
    assert_eq!(ring.len(), RING_FRAMES * 2);
}

#[test]
fn device_needs_reset_then_reopen() {
    let sim = new_sim();
    let mut d = open(&sim);
    sim.borrow_mut().play(4);
    d.service();
    sim.borrow_mut().status |= 0x40; // NEEDS_RESET
    advance(&sim, 300_000);
    d.service();
    assert!(!d.running(), "셸이 reopen 을 부르게");
    let before = sim.borrow().resets;
    assert!(d.reopen());
    assert!(d.running());
    assert_eq!(sim.borrow().resets, before + 1);
    assert_eq!(d.raw_pos(), 0, "위치는 0 부터 다시");
    assert_eq!(d.stats().reopens, 1);
    assert_eq!(sim.borrow().tx_queue.len(), DEFAULT_LEAD);
}

#[test]
fn events_counted_and_buffers_reposted() {
    let sim = new_sim();
    let mut d = open(&sim);
    {
        let mut s = sim.borrow_mut();
        assert!(s.raise(EVT_PCM_XRUN, 0));
        assert!(s.raise(EVT_JACK_CONNECTED, 1));
        assert!(s.raise(EVT_PCM_PERIOD_ELAPSED, 0));
        assert!(s.raise(0x7777, 0)); // 모르는 사건은 세지 않음
        assert_eq!(s.evt_avail_count() as usize, EVT_BUFS - 4);
    }
    let k0 = sim.borrow().kicks[1];
    d.service();
    let st = d.stats();
    assert_eq!((st.xruns, st.jack_events, st.period_events), (1, 1, 1));
    assert_eq!(sim.borrow().evt_avail_count() as usize, EVT_BUFS, "버퍼를 돌려줌");
    assert_eq!(sim.borrow().kicks[1], k0 + 1);
}

#[test]
fn tx_error_status_counted() {
    let sim = new_sim();
    let mut d = open(&sim);
    sim.borrow_mut().tx_status = S_IO_ERR;
    sim.borrow_mut().play(2);
    d.service();
    assert_eq!(d.stats().tx_err, 2);
    assert_eq!(d.stats().tx_ok, 0);
    // 위치는 그래도 움직임(장치가 소비함)
    assert_eq!(d.raw_pos() as usize, 2 * PERIOD_BYTES);
}

#[test]
fn one_kick_per_service_batch() {
    let sim = new_sim();
    let mut d = open(&sim);
    let k0 = sim.borrow().kicks[2];
    sim.borrow_mut().play(5);
    d.service();
    assert_eq!(sim.borrow().kicks[2], k0 + 1, "다섯 주기를 넘겨도 알림은 한 번");
    d.service();
    assert_eq!(sim.borrow().kicks[2], k0 + 1, "넘길 것이 없으면 알림 없음");
}

#[cfg(feature = "diag")]
#[test]
fn unsupported_line_in_diag_log() {
    let sim = new_sim();
    sim.borrow_mut().streams = vec![SimStream { info: pcm_info(D_INPUT, S16_48K.0, S16_48K.1, 1, 2), state: 0 }];
    assert_eq!(try_open(&sim).err(), Some(InitError::NoStream));
    let lines = crate::virtio_snd::diag_captured();
    assert!(lines.iter().any(|l| l == "virtio-snd unsupported: no output stream with S16/48000/2ch"), "{lines:?}");
    // 정적 모음 읽기도 된다(다른 시험이 함께 채우므로 내용은 따지지 않음)
    crate::virtio_snd::diag_dump(&mut |_| {});
}
