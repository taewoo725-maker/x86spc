//! YM2151(OPM). Nuked OPM 1.0 (Copyright (C) 2020, 2026 Nuke.YKT, <https://github.com/nukeykt/Nuked-OPM>) 를 Rust 로 옮김.
//! X1 turbo 의 FM 보드(CZ-8BS1)가 쓰는 것만: YM2164(OPP) 갈래와 핀 출력(CT1·CT2·IRQ)은 뺌.
//! C 판과 표본이 같아야 한다 (`tests/opm.rs`).
//!
//! SPDX-License-Identifier: LGPL-2.1-or-later — 이 파일은 원본의 라이선스를 따른다.
//!
//! This file is free software: you can redistribute it and/or modify it under the terms of the GNU Lesser General Public
//! License as published by the Free Software Foundation, either version 2.1 of the License, or (at your option) any later
//! version. It is distributed WITHOUT ANY WARRANTY; see the GNU Lesser General Public License for more details.

const EG_ATTACK: u8 = 0;
const EG_DECAY: u8 = 1;
const EG_SUSTAIN: u8 = 2;
const EG_RELEASE: u8 = 3;

#[rustfmt::skip]
static LOGSINROM: [u16; 256] = [
    0x859, 0x6c3, 0x607, 0x58b, 0x52e, 0x4e4, 0x4a6, 0x471, 0x443, 0x41a, 0x3f5, 0x3d3, 0x3b5, 0x398, 0x37e, 0x365,
    0x34e, 0x339, 0x324, 0x311, 0x2ff, 0x2ed, 0x2dc, 0x2cd, 0x2bd, 0x2af, 0x2a0, 0x293, 0x286, 0x279, 0x26d, 0x261,
    0x256, 0x24b, 0x240, 0x236, 0x22c, 0x222, 0x218, 0x20f, 0x206, 0x1fd, 0x1f5, 0x1ec, 0x1e4, 0x1dc, 0x1d4, 0x1cd,
    0x1c5, 0x1be, 0x1b7, 0x1b0, 0x1a9, 0x1a2, 0x19b, 0x195, 0x18f, 0x188, 0x182, 0x17c, 0x177, 0x171, 0x16b, 0x166,
    0x160, 0x15b, 0x155, 0x150, 0x14b, 0x146, 0x141, 0x13c, 0x137, 0x133, 0x12e, 0x129, 0x125, 0x121, 0x11c, 0x118,
    0x114, 0x10f, 0x10b, 0x107, 0x103, 0x0ff, 0x0fb, 0x0f8, 0x0f4, 0x0f0, 0x0ec, 0x0e9, 0x0e5, 0x0e2, 0x0de, 0x0db,
    0x0d7, 0x0d4, 0x0d1, 0x0cd, 0x0ca, 0x0c7, 0x0c4, 0x0c1, 0x0be, 0x0bb, 0x0b8, 0x0b5, 0x0b2, 0x0af, 0x0ac, 0x0a9,
    0x0a7, 0x0a4, 0x0a1, 0x09f, 0x09c, 0x099, 0x097, 0x094, 0x092, 0x08f, 0x08d, 0x08a, 0x088, 0x086, 0x083, 0x081,
    0x07f, 0x07d, 0x07a, 0x078, 0x076, 0x074, 0x072, 0x070, 0x06e, 0x06c, 0x06a, 0x068, 0x066, 0x064, 0x062, 0x060,
    0x05e, 0x05c, 0x05b, 0x059, 0x057, 0x055, 0x053, 0x052, 0x050, 0x04e, 0x04d, 0x04b, 0x04a, 0x048, 0x046, 0x045,
    0x043, 0x042, 0x040, 0x03f, 0x03e, 0x03c, 0x03b, 0x039, 0x038, 0x037, 0x035, 0x034, 0x033, 0x031, 0x030, 0x02f,
    0x02e, 0x02d, 0x02b, 0x02a, 0x029, 0x028, 0x027, 0x026, 0x025, 0x024, 0x023, 0x022, 0x021, 0x020, 0x01f, 0x01e,
    0x01d, 0x01c, 0x01b, 0x01a, 0x019, 0x018, 0x017, 0x017, 0x016, 0x015, 0x014, 0x014, 0x013, 0x012, 0x011, 0x011,
    0x010, 0x00f, 0x00f, 0x00e, 0x00d, 0x00d, 0x00c, 0x00c, 0x00b, 0x00a, 0x00a, 0x009, 0x009, 0x008, 0x008, 0x007,
    0x007, 0x007, 0x006, 0x006, 0x005, 0x005, 0x005, 0x004, 0x004, 0x004, 0x003, 0x003, 0x003, 0x002, 0x002, 0x002,
    0x002, 0x001, 0x001, 0x001, 0x001, 0x001, 0x001, 0x001, 0x000, 0x000, 0x000, 0x000, 0x000, 0x000, 0x000, 0x000,
];

#[rustfmt::skip]
static EXPROM: [u16; 256] = [
    0x7fa, 0x7f5, 0x7ef, 0x7ea, 0x7e4, 0x7df, 0x7da, 0x7d4, 0x7cf, 0x7c9, 0x7c4, 0x7bf, 0x7b9, 0x7b4, 0x7ae, 0x7a9,
    0x7a4, 0x79f, 0x799, 0x794, 0x78f, 0x78a, 0x784, 0x77f, 0x77a, 0x775, 0x770, 0x76a, 0x765, 0x760, 0x75b, 0x756,
    0x751, 0x74c, 0x747, 0x742, 0x73d, 0x738, 0x733, 0x72e, 0x729, 0x724, 0x71f, 0x71a, 0x715, 0x710, 0x70b, 0x706,
    0x702, 0x6fd, 0x6f8, 0x6f3, 0x6ee, 0x6e9, 0x6e5, 0x6e0, 0x6db, 0x6d6, 0x6d2, 0x6cd, 0x6c8, 0x6c4, 0x6bf, 0x6ba,
    0x6b5, 0x6b1, 0x6ac, 0x6a8, 0x6a3, 0x69e, 0x69a, 0x695, 0x691, 0x68c, 0x688, 0x683, 0x67f, 0x67a, 0x676, 0x671,
    0x66d, 0x668, 0x664, 0x65f, 0x65b, 0x657, 0x652, 0x64e, 0x649, 0x645, 0x641, 0x63c, 0x638, 0x634, 0x630, 0x62b,
    0x627, 0x623, 0x61e, 0x61a, 0x616, 0x612, 0x60e, 0x609, 0x605, 0x601, 0x5fd, 0x5f9, 0x5f5, 0x5f0, 0x5ec, 0x5e8,
    0x5e4, 0x5e0, 0x5dc, 0x5d8, 0x5d4, 0x5d0, 0x5cc, 0x5c8, 0x5c4, 0x5c0, 0x5bc, 0x5b8, 0x5b4, 0x5b0, 0x5ac, 0x5a8,
    0x5a4, 0x5a0, 0x59c, 0x599, 0x595, 0x591, 0x58d, 0x589, 0x585, 0x581, 0x57e, 0x57a, 0x576, 0x572, 0x56f, 0x56b,
    0x567, 0x563, 0x560, 0x55c, 0x558, 0x554, 0x551, 0x54d, 0x549, 0x546, 0x542, 0x53e, 0x53b, 0x537, 0x534, 0x530,
    0x52c, 0x529, 0x525, 0x522, 0x51e, 0x51b, 0x517, 0x514, 0x510, 0x50c, 0x509, 0x506, 0x502, 0x4ff, 0x4fb, 0x4f8,
    0x4f4, 0x4f1, 0x4ed, 0x4ea, 0x4e7, 0x4e3, 0x4e0, 0x4dc, 0x4d9, 0x4d6, 0x4d2, 0x4cf, 0x4cc, 0x4c8, 0x4c5, 0x4c2,
    0x4be, 0x4bb, 0x4b8, 0x4b5, 0x4b1, 0x4ae, 0x4ab, 0x4a8, 0x4a4, 0x4a1, 0x49e, 0x49b, 0x498, 0x494, 0x491, 0x48e,
    0x48b, 0x488, 0x485, 0x482, 0x47e, 0x47b, 0x478, 0x475, 0x472, 0x46f, 0x46c, 0x469, 0x466, 0x463, 0x460, 0x45d,
    0x45a, 0x457, 0x454, 0x451, 0x44e, 0x44b, 0x448, 0x445, 0x442, 0x43f, 0x43c, 0x439, 0x436, 0x433, 0x430, 0x42d,
    0x42a, 0x428, 0x425, 0x422, 0x41f, 0x41c, 0x419, 0x416, 0x414, 0x411, 0x40e, 0x40b, 0x408, 0x406, 0x403, 0x400,
];

const EG_STEPHI: [[u8; 4]; 4] = [[0, 0, 0, 0], [1, 0, 0, 0], [1, 0, 1, 0], [1, 1, 1, 0]];
const PG_DETUNE: [u32; 8] = [16, 17, 19, 20, 22, 24, 27, 29];

/// (basefreq, approxtype, slope)
#[rustfmt::skip]
static PG_FREQTABLE: [(i32, i32, i32); 64] = [
    (1299, 1, 19), (1318, 1, 19), (1337, 1, 19), (1356, 1, 20), (1376, 1, 20), (1396, 1, 20), (1416, 1, 21), (1437, 1, 20),
    (1458, 1, 21), (1479, 1, 21), (1501, 1, 22), (1523, 1, 22), (0, 0, 16),    (0, 0, 16),    (0, 0, 16),    (0, 0, 16),
    (1545, 1, 22), (1567, 1, 22), (1590, 1, 23), (1613, 1, 23), (1637, 1, 23), (1660, 1, 24), (1685, 1, 24), (1709, 1, 24),
    (1734, 1, 25), (1759, 1, 25), (1785, 1, 26), (1811, 1, 26), (0, 0, 16),    (0, 0, 16),    (0, 0, 16),    (0, 0, 16),
    (1837, 1, 26), (1864, 1, 27), (1891, 1, 27), (1918, 1, 28), (1946, 1, 28), (1975, 1, 28), (2003, 1, 29), (2032, 1, 30),
    (2062, 1, 30), (2092, 1, 30), (2122, 1, 31), (2153, 1, 31), (0, 0, 16),    (0, 0, 16),    (0, 0, 16),    (0, 0, 16),
    (2185, 1, 31), (2216, 0, 31), (2249, 0, 31), (2281, 0, 31), (2315, 0, 31), (2348, 0, 31), (2382, 0, 30), (2417, 0, 30),
    (2452, 0, 30), (2488, 0, 30), (2524, 0, 30), (2561, 0, 30), (0, 0, 16),    (0, 0, 16),    (0, 0, 16),    (0, 0, 16),
];

#[rustfmt::skip]
static FM_ALGORITHM: [[[u8; 8]; 6]; 4] = [
    [[1,1,1,1,1,1,1,1], [1,1,1,1,1,1,1,1], [0,0,0,0,0,0,0,0], [0,0,0,0,0,0,0,0], [0,0,0,0,0,0,0,0], [0,0,0,0,0,0,0,1]],
    [[0,1,0,0,0,1,0,0], [0,0,0,0,0,0,0,0], [1,1,1,0,0,0,0,0], [0,0,0,0,0,0,0,0], [0,0,0,0,0,0,0,0], [0,0,0,0,0,1,1,1]],
    [[0,0,0,0,0,0,0,0], [0,0,0,0,0,0,0,0], [0,0,0,0,0,0,0,0], [1,0,0,1,1,1,1,0], [0,0,0,0,0,0,0,0], [0,0,0,0,1,1,1,1]],
    [[0,0,1,0,0,1,0,0], [0,0,0,0,0,0,0,0], [0,0,0,1,0,0,0,0], [1,1,0,1,1,0,0,0], [0,0,1,0,0,0,0,0], [1,1,1,1,1,1,1,1]],
];

static LFO_COUNTER2_TABLE: [u16; 16] =
    [0x0000, 0x4000, 0x6000, 0x7000, 0x7800, 0x7c00, 0x7e00, 0x7f00, 0x7f80, 0x7fc0, 0x7fe0, 0x7ff0, 0x7ff8, 0x7ffc, 0x7ffe, 0x7fff];

/// 칩 상태. 칸 이름은 원본과 같음. 0 으로 채운 것이 올바른 값이다.
#[derive(Clone, Default)]
pub struct Opm {
    cycles: u32,
    ic: u8,
    ic2: u8,
    write_data: u8,
    write_a: u8,
    write_a_en: u8,
    write_d: u8,
    write_d_en: u8,
    write_busy: u8,
    write_busy_cnt: u8,
    mode_address: u8,

    lfo_am_lock: u8,
    lfo_pm_lock: u8,
    lfo_counter1: u8,
    lfo_counter1_of1: u8,
    lfo_counter1_of2: u8,
    lfo_counter2: u16,
    lfo_counter2_load: u8,
    lfo_counter2_of: u8,
    lfo_counter2_of_lock: u8,
    lfo_counter2_of_lock2: u8,
    lfo_counter3_clock: u8,
    lfo_counter3: u16,
    lfo_counter3_step: u8,
    lfo_frq_update: u8,
    lfo_clock: u8,
    lfo_clock_lock: u8,
    lfo_test: u8,
    lfo_val: u32,
    lfo_val_carry: u8,
    lfo_out1: u32,
    lfo_out2: u32,
    lfo_out2_b: u32,
    lfo_mult_carry: u8,
    lfo_trig_sign: u8,
    lfo_saw_sign: u8,
    lfo_bit_counter: u8,

    eg_state: [u8; 32],
    eg_level: [u16; 32],
    eg_rate: [u8; 2],
    eg_sl: [u8; 2],
    eg_tl: [u8; 3],
    eg_zr: [u8; 2],
    eg_timershift_lock: u8,
    eg_timer_lock: u8,
    eg_inchi: u8,
    eg_shift: u8,
    eg_clock: u8,
    eg_clockcnt: u8,
    eg_inc: u8,
    eg_ratemax: [u8; 2],
    eg_instantattack: u8,
    eg_inclinear: u8,
    eg_incattack: u8,
    eg_mute: u8,
    eg_outtemp: [u16; 2],
    eg_out: [u16; 2],
    eg_am: u16,
    eg_timercarry: u8,
    eg_timer: u32,
    eg_timer2: u32,
    eg_timerbstop: u8,
    eg_serial: u32,
    eg_serial_bit: u8,
    eg_test: u8,

    pg_fnum: [u16; 32],
    pg_kcode: [u8; 32],
    pg_inc: [u32; 32],
    pg_phase: [u32; 32],
    pg_reset: [u8; 32],
    pg_reset_latch: [u8; 32],
    pg_serial: u32,

    op_phase_in: u16,
    op_mod_in: u16,
    op_phase: u16,
    op_logsin: [u16; 3],
    op_atten: u16,
    op_exp: [u16; 2],
    op_pow: [u8; 2],
    op_sign: u32,
    op_out: [i16; 6],
    op_connect: u32,
    op_counter: u8,
    op_fbupdate: u8,
    op_fbshift: u8,
    op_c1update: u8,
    op_modtable: [u8; 5],
    op_m1: [[i16; 2]; 8],
    op_c1: [i16; 8],
    op_mod: [i16; 3],
    op_fb: [i16; 2],
    op_mixl: u8,
    op_mixr: u8,

    mix: [i32; 2],
    mix2: [i32; 2],
    mix_serial: [u32; 2],
    mix_bits: u32,
    mix_top_bits_lock: u32,
    mix_sign_lock: u8,
    mix_sign_lock2: u8,
    mix_exp_lock: u8,
    mix_clamp_low: [u8; 2],
    mix_clamp_high: [u8; 2],
    mix_out_bit: u8,

    smp_so: u8,
    smp_sh1: u8,
    smp_sh2: u8,

    noise_lfsr: u32,
    noise_timer: u32,
    noise_timer_of: u8,
    noise_update: u8,
    noise_bit: u8,

    mode_test: [u8; 8],
    mode_kon_operator: [u8; 4],
    mode_kon_channel: u8,

    reg_address: u8,
    reg_address_ready: u8,
    reg_data: u8,
    reg_data_ready: u8,

    ch_rl: [u8; 8],
    ch_fb: [u8; 8],
    ch_connect: [u8; 8],
    ch_kc: [u8; 8],
    ch_kf: [u8; 8],
    ch_pms: [u8; 8],
    ch_ams: [u8; 8],

    sl_dt1: [u8; 32],
    sl_mul: [u8; 32],
    sl_tl: [u8; 32],
    sl_ks: [u8; 32],
    sl_ar: [u8; 32],
    sl_am_e: [u8; 32],
    sl_d1r: [u8; 32],
    sl_dt2: [u8; 32],
    sl_d2r: [u8; 32],
    sl_d1l: [u8; 32],
    sl_rr: [u8; 32],

    noise_en: u8,
    noise_freq: u8,

    timer_a_reg: u16,
    timer_b_reg: u8,
    timer_a_temp: u8,
    timer_a_do_reset: u8,
    timer_a_do_load: u8,
    timer_a_inc: u8,
    timer_a_val: u16,
    timer_a_of: u8,
    timer_a_load: u8,
    timer_a_status: u8,

    timer_b_sub: u8,
    timer_b_sub_of: u8,
    timer_b_inc: u8,
    timer_b_val: u16,
    timer_b_of: u8,
    timer_b_do_reset: u8,
    timer_b_do_load: u8,
    timer_b_temp: u8,
    timer_b_status: u8,

    lfo_freq_hi: u8,
    lfo_freq_lo: u8,
    lfo_pmd: u8,
    lfo_amd: u8,
    lfo_wave: u8,

    timer_irqa: u8,
    timer_irqb: u8,
    timer_loada: u8,
    timer_loadb: u8,
    timer_reseta: u8,
    timer_resetb: u8,
    mode_csm: u8,

    nc_active: u8,
    nc_active_lock: u8,
    nc_sign: u8,
    nc_sign_lock: u8,
    nc_sign_lock2: u8,
    nc_out: u16,
    op_mix: i16,

    kon_csm: u8,
    kon_csm_lock: u8,
    kon_chanmatch: u8,
    kon: [u8; 32],
    kon2: [u8; 32],
    mode_kon: [u8; 32],

    dac_osh1: u8,
    dac_osh2: u8,
    dac_bits: u16,
    dac_output: [i32; 2],
}

fn kc_to_fnum(kcode: i32) -> i32 {
    let (basefreq, approx, s) = PG_FREQTABLE[((kcode >> 4) & 63) as usize];
    let l = kcode & 15;
    let mut sum = 0;
    if approx != 0 {
        for i in 0..4 {
            if l & (1 << i) != 0 {
                sum += s >> (3 - i);
            }
        }
    } else {
        let slope = s | 1;
        if l & 1 != 0 {
            sum += (slope >> 3) + 2;
        }
        if l & 2 != 0 {
            sum += 8;
        }
        if l & 4 != 0 {
            sum += slope >> 1;
        }
        if l & 8 != 0 {
            sum += slope + 1;
        }
        if l & 12 == 12 && s & 1 == 0 {
            sum += 4;
        }
    }
    basefreq + (sum >> 1)
}

fn lfo_apply_pms(lfo: i32, pms: i32) -> i32 {
    let mut top = (lfo >> 4) & 7;
    if pms != 7 {
        top >>= 1;
    }
    let t = i32::from(((top & 6) == 6 && pms == 7) || ((top & 3) == 3 && pms >= 6));
    let mut out = top + ((top >> 2) & 1) + t;
    out = out * 2 + ((lfo >> 4) & 1);
    if pms == 7 {
        out >>= 1;
    }
    out &= 15;
    out = (lfo & 15) + out * 16;
    match pms {
        1 => (out >> 5) & 3,
        2 => (out >> 4) & 7,
        3 => (out >> 3) & 15,
        4 => (out >> 2) & 31,
        5 => (out >> 1) & 63,
        6 => (out & 255) << 1,
        7 => (out & 255) << 2,
        _ => 0,
    }
}

fn calc_kcode(kcf: i32, mut lfo: i32, lfo_sign: bool, dt: i32) -> i32 {
    let ns = i32::from(!lfo_sign);
    if !lfo_sign {
        lfo = !lfo;
    }
    let mut sum = (kcf & 8191) + (lfo & 8191) + ns;
    let cr = ((kcf & 255) + (lfo & 255) + ns) >> 8;
    let overflow1 = sum & (1 << 13) != 0;
    let mut overflow2 = false;
    let mut negoverflow = false;
    sum &= 8191;
    if lfo_sign && (((sum >> 6) & 3) == 3 || cr != 0) {
        sum += 64;
    }
    if !lfo_sign && cr == 0 && (lfo & 192) != 0 {
        sum += (-64) & 8191;
        negoverflow = true;
    }
    if sum & (1 << 13) != 0 {
        overflow2 = true;
    }
    sum &= 8191;
    if (!lfo_sign && !overflow1) || (negoverflow && !overflow2) {
        sum = 0;
    }
    if lfo_sign && (overflow1 || overflow2) {
        sum = 8127;
    }
    let mut t2 = sum & 63;
    if dt == 2 {
        t2 += 20;
    }
    if dt == 2 || dt == 3 {
        t2 += 32;
    }
    let b0 = (t2 >> 6) & 1 != 0;
    let b1 = dt == 2;
    let b2 = (sum >> 6) & 1 != 0;
    let b3 = (sum >> 7) & 1 != 0;
    let w2 = b0 && b1 && b2;
    let w3 = b0 && b3;
    let w6 = (b0 && !w2 && !w3) || (b3 && !b0 && b1);
    t2 &= 63;
    let mut t3 = (sum >> 6) + i32::from(w6) + i32::from(b1) + i32::from(w2 || w3) * 2 + i32::from(dt == 3) * 4 + i32::from(dt != 0) * 8;
    if t3 & 128 != 0 {
        t2 = 63;
        t3 = 126;
    }
    t3 * 64 + t2
}

/// 참 = 1
#[inline(always)]
fn b(v: bool) -> u8 {
    u8::from(v)
}

impl Opm {
    /// 상태 저장·불러오기. 칸을 모두 풀어 받으므로 칸을 더하고 여기를 빠뜨리면 컴파일이 안 된다
    #[rustfmt::skip]
    pub(crate) fn state(&mut self, v: &mut dyn chips::state::Visit) {
        let Self {
            cycles, ic, ic2, write_data, write_a, write_a_en, write_d, write_d_en, write_busy, write_busy_cnt, mode_address,
            lfo_am_lock, lfo_pm_lock, lfo_counter1, lfo_counter1_of1, lfo_counter1_of2, lfo_counter2, lfo_counter2_load,
            lfo_counter2_of, lfo_counter2_of_lock, lfo_counter2_of_lock2, lfo_counter3_clock, lfo_counter3, lfo_counter3_step,
            lfo_frq_update, lfo_clock, lfo_clock_lock, lfo_test, lfo_val, lfo_val_carry, lfo_out1, lfo_out2, lfo_out2_b,
            lfo_mult_carry, lfo_trig_sign, lfo_saw_sign, lfo_bit_counter, eg_state, eg_level, eg_rate, eg_sl, eg_tl, eg_zr,
            eg_timershift_lock, eg_timer_lock, eg_inchi, eg_shift, eg_clock, eg_clockcnt, eg_inc, eg_ratemax, eg_instantattack,
            eg_inclinear, eg_incattack, eg_mute, eg_outtemp, eg_out, eg_am, eg_timercarry, eg_timer, eg_timer2, eg_timerbstop,
            eg_serial, eg_serial_bit, eg_test, pg_fnum, pg_kcode, pg_inc, pg_phase, pg_reset, pg_reset_latch, pg_serial,
            op_phase_in, op_mod_in, op_phase, op_logsin, op_atten, op_exp, op_pow, op_sign, op_out, op_connect, op_counter,
            op_fbupdate, op_fbshift, op_c1update, op_modtable, op_m1, op_c1, op_mod, op_fb, op_mixl, op_mixr, mix, mix2,
            mix_serial, mix_bits, mix_top_bits_lock, mix_sign_lock, mix_sign_lock2, mix_exp_lock, mix_clamp_low, mix_clamp_high,
            mix_out_bit, smp_so, smp_sh1, smp_sh2, noise_lfsr, noise_timer, noise_timer_of, noise_update, noise_bit, mode_test,
            mode_kon_operator, mode_kon_channel, reg_address, reg_address_ready, reg_data, reg_data_ready, ch_rl, ch_fb,
            ch_connect, ch_kc, ch_kf, ch_pms, ch_ams, sl_dt1, sl_mul, sl_tl, sl_ks, sl_ar, sl_am_e, sl_d1r, sl_dt2, sl_d2r,
            sl_d1l, sl_rr, noise_en, noise_freq, timer_a_reg, timer_b_reg, timer_a_temp, timer_a_do_reset, timer_a_do_load,
            timer_a_inc, timer_a_val, timer_a_of, timer_a_load, timer_a_status, timer_b_sub, timer_b_sub_of, timer_b_inc,
            timer_b_val, timer_b_of, timer_b_do_reset, timer_b_do_load, timer_b_temp, timer_b_status, lfo_freq_hi, lfo_freq_lo,
            lfo_pmd, lfo_amd, lfo_wave, timer_irqa, timer_irqb, timer_loada, timer_loadb, timer_reseta, timer_resetb, mode_csm,
            nc_active, nc_active_lock, nc_sign, nc_sign_lock, nc_sign_lock2, nc_out, op_mix, kon_csm, kon_csm_lock,
            kon_chanmatch, kon, kon2, mode_kon, dac_osh1, dac_osh2, dac_bits, dac_output
        } = self;
        chips::items!(v;
            cycles, ic, ic2, write_data, write_a, write_a_en, write_d, write_d_en, write_busy, write_busy_cnt, mode_address,
            lfo_am_lock, lfo_pm_lock, lfo_counter1, lfo_counter1_of1, lfo_counter1_of2, lfo_counter2, lfo_counter2_load,
            lfo_counter2_of, lfo_counter2_of_lock, lfo_counter2_of_lock2, lfo_counter3_clock, lfo_counter3, lfo_counter3_step,
            lfo_frq_update, lfo_clock, lfo_clock_lock, lfo_test, lfo_val, lfo_val_carry, lfo_out1, lfo_out2, lfo_out2_b,
            lfo_mult_carry, lfo_trig_sign, lfo_saw_sign, lfo_bit_counter, eg_state, eg_level, eg_rate, eg_sl, eg_tl, eg_zr,
            eg_timershift_lock, eg_timer_lock, eg_inchi, eg_shift, eg_clock, eg_clockcnt, eg_inc, eg_ratemax, eg_instantattack,
            eg_inclinear, eg_incattack, eg_mute, eg_outtemp, eg_out, eg_am, eg_timercarry, eg_timer, eg_timer2, eg_timerbstop,
            eg_serial, eg_serial_bit, eg_test, pg_fnum, pg_kcode, pg_inc, pg_phase, pg_reset, pg_reset_latch, pg_serial,
            op_phase_in, op_mod_in, op_phase, op_logsin, op_atten, op_exp, op_pow, op_sign, op_out, op_connect, op_counter,
            op_fbupdate, op_fbshift, op_c1update, op_modtable, op_m1, op_c1, op_mod, op_fb, op_mixl, op_mixr, mix, mix2,
            mix_serial, mix_bits, mix_top_bits_lock, mix_sign_lock, mix_sign_lock2, mix_exp_lock, mix_clamp_low, mix_clamp_high,
            mix_out_bit, smp_so, smp_sh1, smp_sh2, noise_lfsr, noise_timer, noise_timer_of, noise_update, noise_bit, mode_test,
            mode_kon_operator, mode_kon_channel, reg_address, reg_address_ready, reg_data, reg_data_ready, ch_rl, ch_fb,
            ch_connect, ch_kc, ch_kf, ch_pms, ch_ams, sl_dt1, sl_mul, sl_tl, sl_ks, sl_ar, sl_am_e, sl_d1r, sl_dt2, sl_d2r,
            sl_d1l, sl_rr, noise_en, noise_freq, timer_a_reg, timer_b_reg, timer_a_temp, timer_a_do_reset, timer_a_do_load,
            timer_a_inc, timer_a_val, timer_a_of, timer_a_load, timer_a_status, timer_b_sub, timer_b_sub_of, timer_b_inc,
            timer_b_val, timer_b_of, timer_b_do_reset, timer_b_do_load, timer_b_temp, timer_b_status, lfo_freq_hi, lfo_freq_lo,
            lfo_pmd, lfo_amd, lfo_wave, timer_irqa, timer_irqb, timer_loada, timer_loadb, timer_reseta, timer_resetb, mode_csm,
            nc_active, nc_active_lock, nc_sign, nc_sign_lock, nc_sign_lock2, nc_out, op_mix, kon_csm, kon_csm_lock,
            kon_chanmatch, kon, kon2, mode_kon, dac_osh1, dac_osh2, dac_bits, dac_output);
        // 깨진 파일이 표 밖을 가리키지 않게
        *cycles &= 31;
    }

    /// 전원 투입: 0 으로 지우고 /IC 를 건 채 32 x 64 클럭 (원본 `OPM_Reset`)
    pub fn reset(&mut self) {
        *self = Self::default();
        self.ic = 1;
        for _ in 0..32 * 64 {
            self.clock();
        }
        self.ic = 0;
        self.cycles = 0;
    }

    /// 주소(짝수 포트)·데이터(홀수 포트) 쓰기
    pub fn write(&mut self, port: u16, data: u8) {
        self.write_data = data;
        if self.ic != 0 {
            return;
        }
        if port & 1 != 0 {
            self.write_d = 1;
        } else {
            self.write_a = 1;
        }
    }

    /// 상태 레지스터 (bit7 busy, bit1 타이머 B, bit0 타이머 A)
    pub fn status(&self) -> u8 {
        if self.mode_test[6] != 0 {
            let t = self.op_out[5] as u16 | u16::from(self.eg_serial_bit ^ 1) << 14 | ((self.pg_serial & 1) as u16) << 15;
            return if self.mode_test[7] != 0 { t as u8 } else { (t >> 8) as u8 };
        }
        (self.write_busy << 7) | (self.timer_b_status << 1) | self.timer_a_status
    }

    #[inline]
    fn slot(&self, off: u32) -> usize {
        ((self.cycles + off) & 31) as usize
    }

    fn phase_calc_fnum_block(&mut self) {
        let slot = self.slot(7);
        let channel = slot & 7;
        let kcf = (i32::from(self.ch_kc[channel]) << 6) + i32::from(self.ch_kf[channel]);
        let lfo = if self.lfo_pmd != 0 { i32::from(self.lfo_pm_lock) } else { 0 };
        let pms = i32::from(self.ch_pms[channel]);
        let dt = i32::from(self.sl_dt2[slot]);
        let lfo_pm = lfo_apply_pms(lfo & 127, pms);
        let kcode = calc_kcode(kcf, lfo_pm, !((lfo & 0x80) != 0 && pms != 0), dt);
        self.pg_fnum[slot] = kc_to_fnum(kcode) as u16;
        self.pg_kcode[slot] = (kcode >> 8) as u8;
    }

    fn phase_calc_increment(&mut self) {
        let slot = self.cycles as usize;
        let dt = u32::from(self.sl_dt1[slot]);
        let dt_l = dt & 3;
        let mut detune = 0;
        let multi = u32::from(self.sl_mul[slot]);
        let mut kcode = u32::from(self.pg_kcode[slot]);
        let fnum = u32::from(self.pg_fnum[slot]);
        let mut basefreq = fnum.wrapping_shl(kcode >> 2) >> 2;
        if dt_l != 0 {
            if kcode > 0x1c {
                kcode = 0x1c;
            }
            let block = kcode >> 2;
            let note = kcode & 3;
            let sum = block + 9 + (u32::from(dt_l == 3) | (dt_l & 2));
            detune = PG_DETUNE[(((sum & 1) << 2) | note) as usize] >> (9 - (sum >> 1));
        }
        if dt & 4 != 0 {
            basefreq = basefreq.wrapping_sub(detune);
        } else {
            basefreq = basefreq.wrapping_add(detune);
        }
        basefreq &= 0x1ffff;
        let inc = if multi != 0 { basefreq * multi } else { basefreq >> 1 };
        self.pg_inc[slot] = inc & 0xfffff;
    }

    fn phase_generate(&mut self) {
        let slot = self.slot(27);
        self.pg_reset_latch[slot] = self.pg_reset[slot];
        let slot = self.slot(25);
        if self.pg_reset_latch[slot] != 0 {
            self.pg_inc[slot] = 0;
        }
        let slot = self.slot(24);
        if self.pg_reset_latch[slot] != 0 || self.mode_test[3] != 0 {
            self.pg_phase[slot] = 0;
        }
        self.pg_phase[slot] = self.pg_phase[slot].wrapping_add(self.pg_inc[slot]) & 0xfffff;
    }

    fn phase_debug(&mut self) {
        self.pg_serial >>= 1;
        if self.cycles == 5 {
            self.pg_serial |= self.pg_phase[29] & 0x3ff;
        }
    }

    fn key_on1(&mut self) {
        let cycles = (self.cycles + 1) & 31;
        self.kon_chanmatch = b(u32::from(self.mode_kon_channel) + 24 == cycles);
    }

    fn key_on2(&mut self) {
        if self.kon_chanmatch != 0 {
            let (a, c, d, e) = (self.slot(8), self.slot(16), self.slot(24), self.slot(32));
            self.mode_kon[a] = self.mode_kon_operator[0];
            self.mode_kon[c] = self.mode_kon_operator[2];
            self.mode_kon[d] = self.mode_kon_operator[1];
            self.mode_kon[e] = self.mode_kon_operator[3];
        }
    }

    fn envelope_phase1(&mut self) {
        let slot = self.slot(2);
        self.kon2[slot] = self.kon[slot];
        self.kon[slot] = self.mode_kon[slot] | self.kon_csm;
    }

    fn envelope_phase2(&mut self) {
        let slot = self.cycles as usize;
        let chan = slot & 7;
        let mut sel = self.eg_state[slot];
        if self.kon[slot] != 0 && self.kon2[slot] == 0 {
            sel = EG_ATTACK;
        }
        let mut rate: u8 = match sel {
            EG_ATTACK => self.sl_ar[slot],
            EG_DECAY => self.sl_d1r[slot],
            EG_SUSTAIN => self.sl_d2r[slot],
            EG_RELEASE => self.sl_rr[slot] * 2 + 1,
            _ => 0,
        };
        if self.ic != 0 {
            rate = 31;
        }
        let zr = rate == 0;
        let mut ksv = self.pg_kcode[slot] >> (self.sl_ks[slot] ^ 3);
        if self.sl_ks[slot] == 0 && zr {
            ksv &= !3;
        }
        rate = rate.wrapping_mul(2).wrapping_add(ksv);
        if rate & 64 != 0 {
            rate = 63;
        }
        self.eg_tl[2] = self.eg_tl[1];
        self.eg_tl[1] = self.eg_tl[0];
        self.eg_tl[0] = self.sl_tl[slot];
        self.eg_sl[1] = self.eg_sl[0];
        self.eg_sl[0] = self.sl_d1l[slot];
        if self.eg_sl[0] == 15 {
            self.eg_sl[0] = 31;
        }
        self.eg_zr[1] = self.eg_zr[0];
        self.eg_zr[0] = b(zr);
        self.eg_rate[1] = self.eg_rate[0];
        self.eg_rate[0] = rate;
        self.eg_ratemax[1] = self.eg_ratemax[0];
        self.eg_ratemax[0] = b((rate >> 1) == 31);
        let ams = if self.sl_am_e[slot] != 0 { self.ch_ams[chan] } else { 0 };
        let am = u16::from(self.lfo_am_lock);
        self.eg_am = match ams {
            1 => am,
            2 => am << 1,
            3 => am << 2,
            _ => 0,
        };
    }

    fn envelope_phase3(&mut self) {
        let slot = self.slot(31);
        self.eg_shift = self.eg_timershift_lock.wrapping_add(self.eg_rate[0] >> 2) & 15;
        self.eg_inchi = EG_STEPHI[usize::from(self.eg_rate[0] & 3)][usize::from(self.eg_timer_lock & 3)];
        self.eg_outtemp[1] = self.eg_outtemp[0];
        self.eg_outtemp[0] = self.eg_level[slot].wrapping_add(self.eg_am);
        if self.eg_outtemp[0] & 1024 != 0 {
            self.eg_outtemp[0] = 1023;
        }
    }

    fn envelope_phase4(&mut self) {
        let slot = self.slot(30);
        let mut inc = 0u8;
        if self.eg_clock & 2 != 0 {
            let r = self.eg_rate[1];
            if r >= 48 {
                inc = (self.eg_inchi + (r >> 2) - 11).min(4);
            } else if self.eg_zr[1] == 0 {
                match self.eg_shift {
                    12 => inc = b(r != 0),
                    13 => inc = (r >> 1) & 1,
                    14 => inc = r & 1,
                    _ => {}
                }
            }
        }
        self.eg_inc = inc;
        let kon = self.kon[slot] != 0 && self.kon2[slot] == 0;
        self.pg_reset[slot] = b(kon);
        self.eg_instantattack = b(self.eg_ratemax[1] != 0 && (kon || self.eg_ratemax[1] == 0));
        let eg_off = (self.eg_level[slot] & 0x3f0) == 0x3f0;
        let slreach = (self.eg_level[slot] >> 4) == u16::from(self.eg_sl[1]) << 1;
        let eg_zero = self.eg_level[slot] == 0;
        self.eg_mute = b(eg_off && self.eg_state[slot] != EG_ATTACK && !kon);
        self.eg_inclinear = 0;
        if !kon && !eg_off {
            match self.eg_state[slot] {
                EG_DECAY => {
                    if !slreach {
                        self.eg_inclinear = 1;
                    }
                }
                EG_SUSTAIN | EG_RELEASE => self.eg_inclinear = 1,
                _ => {}
            }
        }
        self.eg_incattack = b(self.eg_state[slot] == EG_ATTACK && self.eg_ratemax[1] == 0 && self.kon[slot] != 0 && !eg_zero);
        if kon {
            self.eg_state[slot] = EG_ATTACK;
        } else if self.kon[slot] == 0 {
            self.eg_state[slot] = EG_RELEASE;
        } else {
            match self.eg_state[slot] {
                EG_ATTACK => {
                    if eg_zero {
                        self.eg_state[slot] = EG_DECAY;
                    }
                }
                EG_DECAY => {
                    if eg_off {
                        self.eg_state[slot] = EG_RELEASE;
                    } else if slreach {
                        self.eg_state[slot] = EG_SUSTAIN;
                    }
                }
                EG_SUSTAIN => {
                    if eg_off {
                        self.eg_state[slot] = EG_RELEASE;
                    }
                }
                _ => {}
            }
        }
        if self.ic != 0 {
            self.eg_state[slot] = EG_RELEASE;
        }
    }

    fn envelope_phase5(&mut self) {
        let slot = self.slot(29);
        let mut level = u32::from(self.eg_level[slot]);
        let mut step = 0u32;
        if self.eg_instantattack != 0 {
            level = 0;
        }
        if self.eg_mute != 0 || self.ic != 0 {
            level = 0x3ff;
        }
        if self.eg_inc != 0 {
            if self.eg_inclinear != 0 {
                step |= 1 << (self.eg_inc - 1);
            }
            if self.eg_incattack != 0 {
                step |= (((!i32::from(self.eg_level[slot])) << self.eg_inc) >> 5) as u32;
            }
        }
        self.eg_level[slot] = level.wrapping_add(step) as u16;
        self.eg_out[0] = self.eg_outtemp[1].wrapping_add(u16::from(self.eg_tl[2]) << 3);
        if self.eg_out[0] & 1024 != 0 {
            self.eg_out[0] = 1023;
        }
        if self.eg_test != 0 {
            self.eg_out[0] = 0;
        }
        self.eg_test = self.mode_test[5];
    }

    fn envelope_phase6(&mut self) {
        self.eg_serial_bit = ((self.eg_serial >> 9) & 1) as u8;
        if self.cycles == 3 {
            self.eg_serial = u32::from(self.eg_out[0] ^ 1023);
        } else {
            self.eg_serial <<= 1;
        }
        self.eg_out[1] = self.eg_out[0];
    }

    fn envelope_clock(&mut self) {
        self.eg_clock <<= 1;
        if (self.eg_clockcnt & 2) != 0 || self.mode_test[0] != 0 {
            self.eg_clock |= 1;
        }
        if self.ic != 0 || (self.cycles == 31 && (self.eg_clockcnt & 2) != 0) {
            self.eg_clockcnt = 0;
        } else if self.cycles == 31 {
            self.eg_clockcnt = self.eg_clockcnt.wrapping_add(1);
        }
    }

    fn envelope_timer(&mut self) {
        let cycle = (self.cycles + 31) & 15;
        let inc = ((self.cycles + 31) & 31) < 16 && (self.eg_clock & 1) != 0 && (cycle == 0 || self.eg_timercarry != 0);
        let timerbit = ((self.eg_timer >> cycle) & 1) as u8;
        let sum = timerbit + b(inc);
        let sum0 = (sum & 1) != 0 && self.ic == 0;
        self.eg_timercarry = sum >> 1;
        self.eg_timer = (self.eg_timer & !(1 << cycle)) | (u32::from(sum0) << cycle);
        let cycle2 = (self.cycles + 30) & 15;
        self.eg_timer2 <<= 1;
        if (self.eg_timer & (1 << cycle2)) != 0 && self.eg_timerbstop == 0 {
            self.eg_timer2 |= 1;
        }
        if self.eg_timer & (1 << cycle2) != 0 {
            self.eg_timerbstop = 1;
        }
        if cycle == 0 || self.ic2 != 0 {
            self.eg_timerbstop = 0;
        }
        if self.cycles == 1 && (self.eg_clock & 1) != 0 {
            let t = self.eg_timer2;
            self.eg_timershift_lock = b(t & (8 + 32 + 128 + 512 + 2048 + 8192 + 32768) != 0)
                | b(t & (4 + 32 + 64 + 512 + 1024 + 8192 + 16384) != 0) << 1
                | b(t & (4 + 8 + 16 + 512 + 1024 + 2048 + 4096) != 0) << 2
                | b(t & (4 + 8 + 16 + 32 + 64 + 128 + 256) != 0) << 3;
            self.eg_timer_lock = self.eg_timer as u8;
        }
    }

    fn operator_phase1(&mut self) {
        let slot = self.cycles as usize;
        let mut m = self.op_mod[2];
        self.op_phase_in = (self.pg_phase[slot] >> 10) as u16;
        if self.op_fbshift & 8 != 0 {
            m = if self.op_fb[1] == 0 { 0 } else { (i32::from(m) >> (9 - i32::from(self.op_fb[1]))) as i16 };
        }
        self.op_mod_in = m as u16;
    }

    fn operator_phase3(&mut self) {
        let mut phase = usize::from(self.op_phase & 255);
        if self.op_phase & 256 != 0 {
            phase ^= 255;
        }
        self.op_logsin[0] = LOGSINROM[phase];
        self.op_sign = (self.op_sign << 1) | u32::from((self.op_phase >> 9) & 1);
    }

    fn operator_phase9(&mut self) {
        let mut out = ((u32::from(self.op_exp[1]) << 2) >> self.op_pow[1]) as i16;
        if self.mode_test[4] != 0 {
            out |= 0x2000;
        }
        self.op_out[0] = out;
    }

    fn operator_phase10(&mut self) {
        let mut out = self.op_out[0];
        if self.op_sign & 64 != 0 {
            out ^= 0x3fff;
            out = out.wrapping_add(1) & 0x3fff;
        }
        self.op_out[1] = (out << 2) >> 2;
    }

    fn operator_phase14(&mut self) {
        let channel = self.slot(19) & 7;
        self.op_out[5] = self.op_out[4];
        self.op_mix = self.op_out[5];
        self.op_fbupdate = b(self.op_counter == 0);
        self.op_c1update = b(self.op_counter == 2);
        self.op_fbshift = (self.op_fbshift << 1) | b(self.op_counter == 2);
        let c = usize::from(self.op_counter.wrapping_add(2) & 3);
        let con = (self.op_connect & 7) as usize;
        for k in 0..5 {
            self.op_modtable[k] = FM_ALGORITHM[c][k][con];
        }
        let rl = self.ch_rl[channel];
        let out = FM_ALGORITHM[usize::from(self.op_counter & 3)][5][con] != 0;
        self.op_mixl = b(out && (rl & 1) != 0);
        self.op_mixr = b(out && (rl & 2) != 0);
    }

    fn operator_phase15(&mut self) {
        let ch = self.slot(18) & 7;
        let (mut mod1, mut mod2) = (0i16, 0i16);
        if self.op_modtable[0] != 0 {
            mod2 |= self.op_m1[ch][0];
        }
        if self.op_modtable[1] != 0 {
            mod1 |= self.op_m1[ch][1];
        }
        if self.op_modtable[2] != 0 {
            mod1 |= self.op_c1[ch];
        }
        if self.op_modtable[3] != 0 {
            mod2 |= self.op_out[5];
        }
        if self.op_modtable[4] != 0 {
            mod1 |= self.op_out[5];
        }
        self.op_mod[0] = ((i32::from(mod1) + i32::from(mod2)) >> 1) as i16;
        if self.op_fbupdate != 0 {
            self.op_m1[ch][1] = self.op_m1[ch][0];
            self.op_m1[ch][0] = self.op_out[5];
        }
        if self.op_c1update != 0 {
            self.op_c1[ch] = self.op_out[5];
        }
    }

    fn operator_phases(&mut self) {
        // 16
        let ch = self.slot(17) & 7;
        self.op_mod[2] = self.op_mod[1];
        self.op_fb[1] = self.op_fb[0];
        self.op_mod[1] = self.op_mod[0];
        self.op_fb[0] = i16::from(self.ch_fb[ch]);
        self.operator_phase15();
        self.operator_phase14();
        // 13 ~ 11
        self.op_out[4] = self.op_out[3];
        self.op_connect = u32::from(self.ch_connect[self.slot(20) & 7]);
        self.op_out[3] = self.op_out[2];
        self.op_out[2] = self.op_out[1];
        self.operator_phase10();
        self.operator_phase9();
        // 8 ~ 4
        self.op_exp[1] = self.op_exp[0];
        self.op_pow[1] = self.op_pow[0];
        self.op_exp[0] = EXPROM[usize::from(self.op_atten & 255)];
        self.op_pow[0] = (self.op_atten >> 8) as u8;
        self.op_atten = self.op_logsin[2].wrapping_add(self.eg_out[1] << 2);
        if self.op_atten & 4096 != 0 {
            self.op_atten = 4095;
        }
        self.op_logsin[2] = self.op_logsin[1];
        self.op_logsin[1] = self.op_logsin[0];
        self.operator_phase3();
        self.op_phase = self.op_phase_in.wrapping_add(self.op_mod_in) & 1023;
        self.operator_phase1();
        // counter
        if (self.cycles & 7) == 4 {
            self.op_counter = self.op_counter.wrapping_add(1);
        }
        if self.cycles == 12 {
            self.op_counter = 0;
        }
    }

    fn mixer2(&mut self) {
        let cycles = (self.cycles + 30) & 31;
        let bit = self.mix_serial[usize::from(cycles >= 16)] & 1;
        if (self.cycles & 15) == 1 {
            self.mix_sign_lock = bit as u8 ^ 1;
            self.mix_top_bits_lock = (self.mix_bits >> 15) & 63;
        }
        if (self.cycles & 15) == 7 {
            let mut top = self.mix_top_bits_lock as u8;
            if self.mix_sign_lock != 0 {
                top ^= 63;
            }
            let ex = if top & 32 != 0 {
                7
            } else if top & 16 != 0 {
                6
            } else if top & 8 != 0 {
                5
            } else if top & 4 != 0 {
                4
            } else if top & 2 != 0 {
                3
            } else if top & 1 != 0 {
                2
            } else {
                1
            };
            self.mix_sign_lock2 = self.mix_sign_lock;
            self.mix_exp_lock = ex;
        }
        self.mix_out_bit <<= 1;
        match self.cycles & 15 {
            0 => self.mix_out_bit |= self.mix_sign_lock2 ^ 1,
            1 => self.mix_out_bit |= self.mix_exp_lock & 1,
            2 => self.mix_out_bit |= (self.mix_exp_lock >> 1) & 1,
            3 => self.mix_out_bit |= (self.mix_exp_lock >> 2) & 1,
            _ => {
                if self.mix_exp_lock != 0 {
                    self.mix_out_bit |= ((self.mix_bits >> (self.mix_exp_lock - 1)) & 1) as u8;
                }
            }
        }
        self.mix_bits >>= 1;
        self.mix_bits |= bit << 20;
    }

    fn output(&mut self) {
        let slot = self.slot(27);
        self.smp_so = self.mix_out_bit & 1;
        self.smp_sh1 = b((slot & 24) == 8 && self.ic == 0);
        self.smp_sh2 = b((slot & 24) == 24 && self.ic == 0);
    }

    fn dac(&mut self) {
        let value = |bits: u16| {
            let exp = (bits >> 10) & 7;
            let mant = i32::from(bits & 1023) - 512;
            (mant << exp) >> 1
        };
        if self.dac_osh1 != 0 && self.smp_sh1 == 0 {
            self.dac_output[1] = value(self.dac_bits);
        }
        if self.dac_osh2 != 0 && self.smp_sh2 == 0 {
            self.dac_output[0] = value(self.dac_bits);
        }
        self.dac_bits >>= 1;
        self.dac_bits |= u16::from(self.smp_so) << 12;
        self.dac_osh1 = self.smp_sh1;
        self.dac_osh2 = self.smp_sh2;
    }

    /// 한 쪽 채널의 직렬 출력 (`side` 0 왼쪽, 1 오른쪽. `base` = 담는 사이클)
    #[inline]
    fn mix_side(&mut self, side: usize, base: u32) {
        self.mix_serial[side] >>= 1;
        if self.cycles == base {
            self.mix_serial[side] |= (self.mix[side] & 1023) as u32 * 16;
        }
        if self.cycles == base + 1 {
            let m = self.mix2[side];
            self.mix_serial[side] |= (((m >> 10) & 31) as u32) << 13;
            self.mix_serial[side] |= ((((m >> 17) & 1) ^ 1) as u32) << 18;
            let top = (m >> 15) & 7;
            self.mix_clamp_high[side] = b(matches!(top, 1..=3));
            self.mix_clamp_low[side] = b(matches!(top, 4..=6));
        }
        if self.mix_clamp_low[side] != 0 {
            self.mix_serial[side] &= !2;
        }
        if self.mix_clamp_high[side] != 0 {
            self.mix_serial[side] |= 2;
        }
    }

    fn mixer(&mut self) {
        self.mix_side(1, 13);
        self.mix_side(0, 29);
        self.mix2 = self.mix;
        if self.cycles == 13 {
            self.mix[1] = 0;
        }
        if self.cycles == 29 {
            self.mix[0] = 0;
        }
        self.mix[0] = self.mix[0].wrapping_add(i32::from(self.op_mix) * i32::from(self.op_mixl));
        self.mix[1] = self.mix[1].wrapping_add(i32::from(self.op_mix) * i32::from(self.op_mixr));
    }

    fn noise(&mut self) {
        let mut bit = 0;
        if self.ic != 0 || self.noise_update != 0 {
            if self.ic == 0 {
                let rst = (self.noise_lfsr & 0xffff) == 0 && self.noise_bit == 0;
                let xr = ((self.noise_lfsr >> 2) & 1) ^ u32::from(self.noise_bit);
                bit = u32::from(rst) | xr;
            }
            self.noise_bit = (self.noise_lfsr & 1) as u8;
        } else {
            bit = self.noise_lfsr & 1;
        }
        self.noise_lfsr >>= 1;
        self.noise_lfsr |= bit << 15;
    }

    fn noise_timer(&mut self) {
        let mut timer = self.noise_timer;
        self.noise_update = self.noise_timer_of;
        if (self.cycles & 15) == 15 {
            timer = (timer + 1) & 31;
        }
        if self.ic != 0 || (self.noise_timer_of != 0 && (self.cycles & 15) == 15) {
            timer = 0;
        }
        self.noise_timer_of = b(self.noise_timer == u32::from(self.noise_freq ^ 31));
        self.noise_timer = timer;
    }

    fn do_timer_a(&mut self) {
        let mut value = self.timer_a_val.wrapping_add(u16::from(self.timer_a_inc));
        self.timer_a_of = ((value >> 10) & 1) as u8;
        if self.timer_a_do_reset != 0 {
            value = 0;
        }
        if self.timer_a_do_load != 0 {
            value = self.timer_a_reg;
        }
        self.timer_a_val = value & 1023;
    }

    fn do_timer_a2(&mut self) {
        if self.cycles == 1 {
            self.timer_a_load = self.timer_loada;
        }
        self.timer_a_inc = b(self.mode_test[2] != 0 || (self.timer_a_load != 0 && self.cycles == 0));
        self.timer_a_do_load = b(self.timer_a_of != 0 || (self.timer_a_load != 0 && self.timer_a_temp != 0));
        self.timer_a_do_reset = self.timer_a_temp;
        self.timer_a_temp = b(self.timer_a_load == 0);
        if self.timer_reseta != 0 || self.ic != 0 {
            self.timer_a_status = 0;
        } else {
            self.timer_a_status |= b(self.timer_irqa != 0 && self.timer_a_of != 0);
        }
        self.timer_reseta = 0;
    }

    fn do_timer_b(&mut self) {
        let mut value = self.timer_b_val.wrapping_add(u16::from(self.timer_b_inc));
        self.timer_b_of = ((value >> 8) & 1) as u8;
        if self.timer_b_do_reset != 0 {
            value = 0;
        }
        if self.timer_b_do_load != 0 {
            value = u16::from(self.timer_b_reg);
        }
        self.timer_b_val = value & 255;
        if self.cycles == 0 {
            self.timer_b_sub = self.timer_b_sub.wrapping_add(1);
        }
        self.timer_b_sub_of = (self.timer_b_sub >> 4) & 1;
        self.timer_b_sub &= 15;
        if self.ic != 0 {
            self.timer_b_sub = 0;
        }
    }

    fn do_timer_b2(&mut self) {
        self.timer_b_inc = b(self.mode_test[2] != 0 || (self.timer_loadb != 0 && self.timer_b_sub_of != 0));
        self.timer_b_do_load = b(self.timer_b_of != 0 || (self.timer_loadb != 0 && self.timer_b_temp != 0));
        self.timer_b_do_reset = self.timer_b_temp;
        self.timer_b_temp = b(self.timer_loadb == 0);
        if self.timer_resetb != 0 || self.ic != 0 {
            self.timer_b_status = 0;
        } else {
            self.timer_b_status |= b(self.timer_irqb != 0 && self.timer_b_of != 0);
        }
        self.timer_resetb = 0;
    }

    fn do_lfo_mult(&mut self) {
        let dp = u32::from(if (self.lfo_bit_counter & 8) != 0 { self.lfo_pmd } else { self.lfo_amd });
        let n = self.lfo_bit_counter & 7;
        self.lfo_out2_b = self.lfo_out2;
        let bit = n < 7 && {
            let m = 64u32 >> n;
            (dp & m) != 0 && (self.lfo_out1 & m) != 0
        };
        let b1 = n != 0 && (self.lfo_out2 & 1) != 0;
        let b2 = if (self.cycles & 15) == 15 { 0 } else { self.lfo_mult_carry };
        let sum = b(bit) + b(b1) + b2;
        self.lfo_out2 >>= 1;
        self.lfo_out2 |= u32::from(sum & 1) << 15;
        self.lfo_mult_carry = sum >> 1;
    }

    fn do_lfo1(&mut self) {
        let mut counter2 = self.lfo_counter2;
        let of_old = self.lfo_counter2_of;
        let ampm_sel = (self.lfo_bit_counter & 8) != 0;
        let c15 = self.cycles & 15;
        counter2 = counter2.wrapping_add(u16::from((self.lfo_counter1_of1 & 2) != 0 || self.mode_test[3] != 0));
        self.lfo_counter2_of = ((counter2 >> 15) & 1) as u8;
        if self.ic != 0 {
            counter2 = 0;
        }
        if self.lfo_counter2_load != 0 {
            counter2 = LFO_COUNTER2_TABLE[usize::from(self.lfo_freq_hi & 15)];
        }
        self.lfo_counter2 = counter2 & 32767;
        self.lfo_counter2_load = b(self.lfo_frq_update != 0 || of_old != 0);
        self.lfo_frq_update = 0;
        if c15 == 12 {
            self.lfo_counter1 = self.lfo_counter1.wrapping_add(1);
        }
        self.lfo_counter1_of1 = (self.lfo_counter1_of1 << 1) | ((self.lfo_counter1 >> 4) & 1);
        self.lfo_counter1 &= 15;
        if self.ic != 0 {
            self.lfo_counter1 = 0;
        }
        if c15 == 5 {
            self.lfo_counter2_of_lock2 = self.lfo_counter2_of_lock;
        }
        self.lfo_counter3 = self.lfo_counter3.wrapping_add(u16::from(self.lfo_counter3_clock));
        if self.ic != 0 {
            self.lfo_counter3 = 0;
        }
        self.lfo_counter3_clock = b(c15 == 13 && self.lfo_counter2_of_lock2 != 0);
        if c15 == 15 && (self.lfo_bit_counter & 7) == 0 {
            self.lfo_trig_sign = b((self.lfo_val & 0x80) != 0);
            self.lfo_saw_sign = b((self.lfo_val & 0x100) != 0);
        }
        let lfo_pm_sign = if self.lfo_wave == 2 { self.lfo_trig_sign } else { self.lfo_saw_sign };
        let x = self.lfo_clock != 0 && self.lfo_wave != 3 && c15 == 15;
        let w2 = self.lfo_wave == 2 && x;
        let w3 = self.ic == 0 && self.mode_test[1] == 0 && (self.lfo_clock_lock == 0 || self.lfo_wave != 3) && (self.lfo_val & 0x8000) != 0;
        let mulm = ((self.cycles + 1) & 15) < 8;
        let mut bb = if ampm_sel { self.lfo_saw_sign } else { b(self.lfo_wave != 2 || self.lfo_trig_sign == 0) };
        bb ^= b(w3);
        let sb = if ampm_sel { b(c15 == 6) } else { b(self.lfo_saw_sign == 0) };
        let mb = mulm && (if self.lfo_wave == 1 { sb } else { bb }) != 0;
        self.lfo_out1 = (self.lfo_out1 << 1) | u32::from(mb);
        let carry = x || (c15 != 15 && self.lfo_val_carry != 0 && self.lfo_wave != 3);
        let sum = b(carry) + b(w2) + b(w3);
        let mut lfo_bit = u32::from(sum & 1);
        if self.lfo_wave == 3 && self.lfo_clock_lock != 0 {
            lfo_bit |= self.noise_lfsr & 1;
        }
        self.lfo_val_carry = sum >> 1;
        self.lfo_val = (self.lfo_val << 1) | lfo_bit;
        if c15 == 15 && (self.lfo_bit_counter & 7) == 7 {
            if ampm_sel {
                self.lfo_pm_lock = (self.lfo_out2_b >> 8) as u8;
                self.lfo_pm_lock ^= lfo_pm_sign << 7;
            } else {
                self.lfo_am_lock = (self.lfo_out2_b >> 8) as u8;
            }
        }
        if c15 == 14 {
            self.lfo_bit_counter = self.lfo_bit_counter.wrapping_add(1);
        }
        if c15 != 12 && self.lfo_counter1_of2 != 0 {
            self.lfo_bit_counter = 0;
        }
        self.lfo_counter1_of2 = b(self.lfo_counter1 == 2);
    }

    fn do_lfo2(&mut self) {
        self.lfo_clock = b(self.lfo_counter2_of != 0 || self.lfo_test != 0 || self.lfo_counter3_step != 0);
        if (self.cycles & 15) == 14 {
            self.lfo_counter2_of_lock = self.lfo_counter2_of;
            self.lfo_clock_lock = self.lfo_clock;
        }
        self.lfo_counter3_step = 0;
        if self.lfo_counter3_clock != 0 {
            for (bit, m) in [(1u16, 8u8), (2, 4), (4, 2), (8, 1)] {
                if self.lfo_counter3 & bit == 0 {
                    self.lfo_counter3_step = b((self.lfo_freq_lo & m) != 0);
                    break;
                }
            }
        }
        self.lfo_test = self.mode_test[2];
    }

    fn csm(&mut self) {
        self.kon_csm = self.kon_csm_lock;
        if self.cycles == 1 {
            self.kon_csm_lock = b(self.timer_a_do_load != 0 && self.mode_csm != 0);
        }
    }

    fn noise_channel(&mut self) {
        self.nc_active |= self.eg_serial_bit & 1;
        if self.cycles == 13 {
            self.nc_active = 0;
        }
        self.nc_out = (self.nc_out << 1) | u16::from(self.nc_sign ^ self.eg_serial_bit);
        self.nc_sign = b(self.nc_sign_lock == 0);
        if self.cycles == 12 {
            self.nc_active_lock = self.nc_active;
            self.nc_sign_lock2 = b(self.nc_active_lock != 0 && self.nc_sign_lock == 0);
            self.nc_sign_lock = (self.noise_lfsr & 1) as u8;
            if self.noise_en != 0 {
                let v = i32::from(self.nc_out & !1) << 2;
                self.op_mix = if self.nc_sign_lock2 != 0 { (v | -4089) as i16 } else { v as i16 };
            }
        }
    }

    fn do_io(&mut self) {
        self.write_busy_cnt = self.write_busy_cnt.wrapping_add(self.write_busy);
        self.write_busy = b((self.write_busy_cnt >> 5) == 0 && self.write_busy != 0 && self.ic == 0) | self.write_d_en;
        self.write_busy_cnt &= 0x1f;
        if self.ic != 0 {
            self.write_busy_cnt = 0;
        }
        self.write_a_en = self.write_a;
        self.write_d_en = self.write_d;
        self.write_a = 0;
        self.write_d = 0;
    }

    fn do_reg_write(&mut self) {
        let slot = self.cycles as usize;
        let channel = slot & 7;
        if self.reg_data_ready != 0 {
            let d = self.reg_data;
            if (self.reg_address & 0xe7) == (0x20 | channel as u8) {
                match self.reg_address & 0x18 {
                    0x00 => {
                        self.ch_rl[channel] = d >> 6;
                        self.ch_fb[channel] = (d >> 3) & 7;
                        self.ch_connect[channel] = d & 7;
                    }
                    0x08 => self.ch_kc[channel] = d & 0x7f,
                    0x10 => self.ch_kf[channel] = d >> 2,
                    _ => {
                        self.ch_pms[channel] = (d >> 4) & 7;
                        self.ch_ams[channel] = d & 3;
                    }
                }
            }
            if usize::from(self.reg_address & 0x1f) == slot {
                match self.reg_address & 0xe0 {
                    0x40 => {
                        self.sl_dt1[slot] = (d >> 4) & 7;
                        self.sl_mul[slot] = d & 0x0f;
                    }
                    0x60 => self.sl_tl[slot] = d & 0x7f,
                    0x80 => {
                        self.sl_ks[slot] = d >> 6;
                        self.sl_ar[slot] = d & 0x1f;
                    }
                    0xa0 => {
                        self.sl_am_e[slot] = d >> 7;
                        self.sl_d1r[slot] = d & 0x1f;
                    }
                    0xc0 => {
                        self.sl_dt2[slot] = d >> 6;
                        self.sl_d2r[slot] = d & 0x1f;
                    }
                    0xe0 => {
                        self.sl_d1l[slot] = d >> 4;
                        self.sl_rr[slot] = d & 0x0f;
                    }
                    _ => {}
                }
            }
        }
        if self.write_d_en != 0 {
            let d = self.write_data;
            if self.mode_address == 1 {
                for i in 0..8 {
                    self.mode_test[i] = (d >> i) & 1;
                }
            }
            match self.mode_address {
                0x08 => {
                    for i in 0..4 {
                        self.mode_kon_operator[i] = (d >> (i + 3)) & 1;
                    }
                    self.mode_kon_channel = d & 7;
                }
                0x0f => {
                    self.noise_en = d >> 7;
                    self.noise_freq = d & 0x1f;
                }
                0x10 => self.timer_a_reg = (self.timer_a_reg & 0x03) | (u16::from(d) << 2),
                0x11 => self.timer_a_reg = (self.timer_a_reg & 0x3fc) | u16::from(d & 3),
                0x12 => self.timer_b_reg = d,
                0x14 => {
                    self.mode_csm = (d >> 7) & 1;
                    self.timer_irqb = (d >> 3) & 1;
                    self.timer_irqa = (d >> 2) & 1;
                    self.timer_resetb = (d >> 5) & 1;
                    self.timer_reseta = (d >> 4) & 1;
                    self.timer_loadb = (d >> 1) & 1;
                    self.timer_loada = d & 1;
                }
                0x18 => {
                    self.lfo_freq_hi = d >> 4;
                    self.lfo_freq_lo = d & 0x0f;
                    self.lfo_frq_update = 1;
                }
                0x19 => {
                    if d & 0x80 != 0 {
                        self.lfo_pmd = d & 0x7f;
                    } else {
                        self.lfo_amd = d;
                    }
                }
                0x1b => self.lfo_wave = d & 3,
                _ => {}
            }
        }
        self.reg_data_ready = b(self.reg_data_ready != 0 && self.write_a_en == 0);
        if self.reg_address_ready != 0 && self.write_d_en != 0 {
            self.reg_data = self.write_data;
            self.reg_data_ready = 1;
        }
        self.reg_address_ready = b(self.reg_address_ready != 0 && self.write_a_en == 0);
        if self.write_a_en != 0 && (self.write_data & 0xe0) != 0 {
            self.reg_address = self.write_data;
            self.reg_address_ready = 1;
        }
        if self.write_a_en != 0 {
            self.mode_address = self.write_data;
        }
    }

    fn do_ic(&mut self) {
        let channel = (self.cycles & 7) as usize;
        let slot = self.cycles as usize;
        if self.ic != 0 {
            for r in [&mut self.ch_rl, &mut self.ch_fb, &mut self.ch_connect, &mut self.ch_kc, &mut self.ch_kf, &mut self.ch_pms, &mut self.ch_ams] {
                r[channel] = 0;
            }
            for r in [
                &mut self.sl_dt1,
                &mut self.sl_mul,
                &mut self.sl_tl,
                &mut self.sl_ks,
                &mut self.sl_ar,
                &mut self.sl_am_e,
                &mut self.sl_d1r,
                &mut self.sl_dt2,
                &mut self.sl_d2r,
                &mut self.sl_d1l,
                &mut self.sl_rr,
            ] {
                r[slot] = 0;
            }
            self.timer_a_reg = 0;
            self.timer_b_reg = 0;
            self.timer_irqa = 0;
            self.timer_irqb = 0;
            self.timer_loada = 0;
            self.timer_loadb = 0;
            self.mode_csm = 0;
            self.mode_test = [0; 8];
            self.noise_en = 0;
            self.noise_freq = 0;
            self.mode_kon_channel = 0;
            self.mode_kon_operator = [0; 4];
            let s = self.slot(8);
            self.mode_kon[s] = 0;
            self.lfo_pmd = 0;
            self.lfo_amd = 0;
            self.lfo_wave = 0;
            self.lfo_freq_hi = 0;
            self.lfo_freq_lo = 0;
            self.reg_address = 0;
            self.reg_data = 0;
        }
        self.ic2 = self.ic;
    }

    /// 한 클럭. 돌려주는 값 = 지금 DAC 출력 [왼쪽, 오른쪽]
    pub fn clock(&mut self) -> [i32; 2] {
        self.output();
        self.dac();
        self.mixer2();
        self.mixer();
        self.operator_phases();
        self.envelope_timer();
        self.envelope_phase6();
        self.envelope_phase5();
        self.envelope_phase4();
        self.envelope_phase3();
        self.envelope_phase2();
        self.envelope_phase1();
        self.phase_debug();
        self.phase_generate();
        self.phase_calc_increment();
        self.phase_calc_fnum_block();
        self.do_timer_a();
        self.do_timer_b();
        self.do_lfo_mult();
        self.do_lfo1();
        self.noise();
        self.key_on2();
        self.do_reg_write();
        self.envelope_clock();
        self.noise_timer();
        self.key_on1();
        self.do_io();
        self.do_timer_a2();
        self.do_timer_b2();
        self.do_lfo2();
        self.csm();
        self.noise_channel();
        self.do_ic();
        let out = self.dac_output;
        self.cycles = (self.cycles + 1) & 31;
        out
    }
}
