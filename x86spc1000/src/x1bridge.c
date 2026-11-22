/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* x1bridge.c - X1 ↔ 프런트엔드 다리. 설명은 x1bridge.h */
#include "x1bridge.h"

#include "x1.h"
#include "x1vid.h"
#include <string.h>

static X1 g_x1;
static int g_on;
static uint32_t g_frame_id;

/* 원시 2D 이미지를 D88 로 바꾼 것을 담는 자리 (드라이브마다, 읽기 전용). 2DD 80 트랙까지 */
#define CONV_MAX (0x2B0u + 160u * 16u * (16u + 256u))
static uint8_t g_conv[2][CONV_MAX];

/* ------------------------------------------------------------------ 디스크 */
int x1b_fdd_present(void) { return g_on; }
int x1b_is_d88(const uint8_t *d, uint32_t n)
{
    if (n < 0x2B0 + 16) return 0;
    uint32_t sz = (uint32_t)d[0x1C] | (uint32_t)d[0x1D] << 8 | (uint32_t)d[0x1E] << 16 | (uint32_t)d[0x1F] << 24;
    if (sz == n) return 1;
    /* 머리의 크기가 파일보다 작은 것(끝에 쓰레기·복사본이 붙은 이미지: robowres)도 트랙 표가 말이 되면 받음 */
    uint32_t t0 = (uint32_t)d[0x20] | (uint32_t)d[0x21] << 8 | (uint32_t)d[0x22] << 16 | (uint32_t)d[0x23] << 24;
    return sz < n && sz >= 0x2B0 + 16 && t0 >= 0x2B0 && (uint64_t)t0 + 16 <= sz;
}
int x1b_disk_insert_d88(int d, uint8_t *data, uint32_t size)
{
    if (!g_on || !x1b_is_d88(data, size)) return 0;
    x1_disk_insert(&g_x1, d & 1, data, size, 0);
    return 1;
}
int x1b_disk_insert(int d, uint8_t *data, uint32_t size, int wp)
{
    (void)wp;
    if (!g_on) return 0;
    if (size == 0 || (size % 4096)) return 0;                       /* 256 B x 16 섹터 x 트랙 */
    uint32_t tracks = size / 4096;
    if (tracks > 160) return 0;
    uint8_t *o = g_conv[d & 1];
    memset(o, 0, CONV_MAX);
    uint32_t p = 0x2B0;
    memcpy(o, "RAW2D", 5);                                           /* 이름 */
    o[0x1B] = 0;                                                    /* 2D */
    for (uint32_t t = 0; t < tracks; t++) {
        o[0x20 + 4 * t] = (uint8_t)p; o[0x21 + 4 * t] = (uint8_t)(p >> 8); o[0x22 + 4 * t] = (uint8_t)(p >> 16); o[0x23 + 4 * t] = (uint8_t)(p >> 24);
        for (uint32_t s = 0; s < 16; s++) {
            o[p + 0] = (uint8_t)(t >> 1); o[p + 1] = (uint8_t)(t & 1); o[p + 2] = (uint8_t)(s + 1); o[p + 3] = 1;
            o[p + 4] = 16; o[p + 5] = 0;                            /* 트랙의 섹터 수 */
            o[p + 14] = 0; o[p + 15] = 1;                           /* 데이터 길이 256 */
            memcpy(o + p + 16, data + (t * 16 + s) * 256u, 256);
            p += 16 + 256;
        }
    }
    o[0x1C] = (uint8_t)p; o[0x1D] = (uint8_t)(p >> 8); o[0x1E] = (uint8_t)(p >> 16); o[0x1F] = (uint8_t)(p >> 24);
    x1_disk_insert(&g_x1, d & 1, o, p, 1);
    return 1;
}
int x1b_disk_is_2hd(int d)                                                  /* 0.13.6: 드라이브 d 의 D88 형식: -1 = 디스크 없음, 1 = 2HD(미디어 종류 0x20, 또는 첫 트랙이 26섹터), 0 = 그 밖(2D) — turbo 의 DIP 자동 부팅 장치를 고를 때 */
{
    if (!g_on) return -1;
    const uint8_t *b = g_x1.disk[d & 1]; uint32_t n = g_x1.disk_len[d & 1];
    if (!b || n < 0x2B0 + 16) return -1;
    if (b[0x1B] == 0x20) return 1;
    uint32_t o = (uint32_t)b[0x20] | (uint32_t)b[0x21] << 8 | (uint32_t)b[0x22] << 16 | (uint32_t)b[0x23] << 24;
    if (o + 16 > n) return 0;
    return (b[o + 4] | (b[o + 5] << 8)) == 26 && b[o + 3] == 1;
}
void x1b_disk_eject(int d) { if (g_on) x1_disk_insert(&g_x1, d & 1, 0, 0, 0); }
int x1b_disk_dirty(int d) { return g_on && g_x1.disk_dirty[d & 1] && g_x1.disk[d & 1] != g_conv[d & 1]; }
void x1b_disk_clean(int d) { if (g_on) g_x1.disk_dirty[d & 1] = 0; }
int x1b_fdd_busy(void)
{
    return g_on && g_x1.fdc_motor && g_x1.fdc_last && g_x1.cpu.cycles >= g_x1.fdc_last - 1 && g_x1.cpu.cycles - (g_x1.fdc_last - 1) < 1000000u;
}

/* ------------------------------------------------------------------ 켜기·끄기·리셋 */
int x1b_on(void) { return g_on; }
int x1b_model(void) { return g_x1.model; }
void x1b_off(void) { g_on = 0; }
uint32_t x1b_frame_id(void) { return g_frame_id; }
static uint32_t g_tape_seen;                                        /* 마지막으로 프런트엔드에 알린 테이프 위치 (바이트). 다르면 프런트엔드가 감은 것 */
/* 빈 테이프(새로 만든 것)면 머리(TAPE, 8000 Hz)를 써 넣어 녹음할 수 있게 함 */
static void tape_prepare(SpcFront *m)
{
    if (m->tape && m->tape_size == 0 && m->tape_cap > 0x28) {
        memset(m->tape, 0, 0x28);
        memcpy(m->tape, "TAPE", 4);
        m->tape[0x1C] = 8000 & 255; m->tape[0x1D] = 8000 >> 8;
        m->tape[0x20] = 0; m->tape_size = 0x28;
    }
}
void x1b_tape_insert(SpcFront *m)
{
    tape_prepare(m);
    if (m->tape && m->tape_size > 0x28) m->tape_size = x1_tape_regen(m->tape, m->tape_size);   /* 아날로그 녹음 파형 정규화 (8000 Hz 는 그대로) */
    x1_tape_insert(&g_x1, m->tape, m->tape_size);
    x1_tape_set_cap(&g_x1, m->tape_cap);
    g_tape_seen = 0;
    m->tape_pos = 0;
}

static uint32_t rd32(const uint8_t *p) { return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24; }
uint32_t x1b_wav_to_tap(const uint8_t *d, uint32_t n, uint8_t *out, uint32_t max)
{
    if (n < 44 || memcmp(d, "RIFF", 4) || memcmp(d + 8, "WAVE", 4)) return 0;
    uint32_t pos = 12, dlen = 0, doff = 0, rate = 0;
    int ch = 0, bits = 0, fmt = 0;
    while (pos + 8 <= n) {
        uint32_t sz = rd32(d + pos + 4);
        if (!memcmp(d + pos, "fmt ", 4) && pos + 24 <= n) { fmt = d[pos + 8] | d[pos + 9] << 8; ch = d[pos + 10] | d[pos + 11] << 8; rate = rd32(d + pos + 12); bits = d[pos + 22] | d[pos + 23] << 8; }
        else if (!memcmp(d + pos, "data", 4)) { doff = pos + 8; dlen = sz; if (doff + dlen > n) dlen = n - doff; break; }
        pos += 8 + sz + (sz & 1);
    }
    if (fmt != 1 || ch < 1 || rate < 1000 || (bits != 8 && bits != 16) || !doff) return 0;
    uint32_t ba = (uint32_t)ch * (uint32_t)(bits / 8), frames = dlen / ba;
    uint64_t nbits = (uint64_t)frames * 8000u / rate;
    uint64_t nbytes = (nbits + 7) / 8;
    if (0x28 + nbytes > max || nbits < 64) return 0;
    memset(out, 0, 0x28 + (size_t)nbytes);
    memcpy(out, "TAPE", 4);
    out[0x1C] = 8000 & 255; out[0x1D] = 8000 >> 8;
    out[0x20] = (uint8_t)nbits; out[0x21] = (uint8_t)(nbits >> 8); out[0x22] = (uint8_t)(nbits >> 16); out[0x23] = (uint8_t)(nbits >> 24);
    int lvl = 0;
    int thr = bits == 16 ? 1638 : 6;                                /* 0 기준 약 5 % 의 이력 폭 */
    for (uint64_t k = 0; k < nbits; k++) {
        uint32_t i = (uint32_t)(k * rate / 8000u);
        const uint8_t *s = d + doff + (size_t)i * ba;
        int v = bits == 16 ? (int16_t)(s[0] | s[1] << 8) : (int)s[0] - 128;
        if (v > thr) lvl = 1; else if (v < -thr) lvl = 0;
        if (lvl) out[0x28 + (size_t)(k >> 3)] |= (uint8_t)(0x80 >> (k & 7));
    }
    return (uint32_t)(0x28 + nbytes);
}

/* ---- turbo 하드디스크: 플랫폼(512바이트 섹터)을 코어(256바이트 섹터)에 이어 줌 */
static int (*g_hd_rd)(int, uint32_t, uint8_t *), (*g_hd_wr)(int, uint32_t, const uint8_t *);
static uint8_t g_hd_c[512]; static int g_hd_cu = -1; static uint32_t g_hd_cl;
static int hd_io(void *u, int d, uint32_t lba, uint8_t *buf, int write)
{
    (void)u;
    uint32_t l2 = lba >> 1; int off = (int)(lba & 1) * 256;
    if (!g_hd_rd || !g_hd_wr) return -1;
    if (g_hd_cu != d || g_hd_cl != l2) { if (g_hd_rd(d, l2, g_hd_c)) { g_hd_cu = -1; return -1; } g_hd_cu = d; g_hd_cl = l2; }
    if (!write) { memcpy(buf, g_hd_c + off, 256); return 0; }
    memcpy(g_hd_c + off, buf, 256);
    return g_hd_wr(d, l2, g_hd_c);
}
int x1b_hd_attach(int unit, uint32_t secs512, int (*rd)(int, uint32_t, uint8_t *), int (*wr)(int, uint32_t, const uint8_t *))
{
    if (!g_on || g_x1.model != X1_MODEL_TURBO || unit < 0 || unit > 3 || !secs512) return 0;
    g_hd_rd = rd; g_hd_wr = wr; g_hd_cu = -1;
    x1_hd_attach(&g_x1, unit, secs512 * 2u, hd_io, 0);
    return 1;
}
void x1b_set_fm(int present) { if (g_on) x1_set_fm(&g_x1, present); }
int x1b_fm_present(void) { return g_on && g_x1.model == X1_MODEL_TURBO && g_x1.fm_present; }
void x1b_cart_insert(const uint8_t *data, uint32_t len) { if (g_on) x1_cart_insert(&g_x1, data, len); }
void x1b_hd_eject(int unit) { if (g_on) x1_hd_attach(&g_x1, unit, 0, hd_io, 0); g_hd_cu = -1; }
void x1b_hd_dip(int hd_boot) { if (g_on) g_x1.dip = hd_boot ? 0x0F : 0x01; }
void x1b_set_dip(int v) { if (g_on) g_x1.dip = (uint8_t)v; }                /* 0.13.5: DIP 값을 그대로 (bit1~3 = 자동 부팅 장치: 0 5" 2D, 2 5" 2HD, 7 SASI) */
int x1b_dip(void) { return g_on ? g_x1.dip : -1; }
void x1b_status(X1Status *s)
{
    memset(s, 0, sizeof *s);
    s->dip = -1;
    if (!g_on) return;
    const X1 *x = &g_x1;
    s->on = 1;
    s->turbo = x->model == X1_MODEL_TURBO;
    s->ipl_kb = (x->roms_loaded & 8) ? 32 : (x->roms_loaded & 1) ? 4 : 0;
    s->ank8 = (x->roms_loaded & 2) ? 1 : 0;
    s->ank16 = (x->roms_loaded & 4) ? 1 : 0;
    for (int i = 0; i < 4; i++) if (x->roms_loaded & (0x100 << i)) s->kanji++;
    s->rom_at_0000 = x->ram_bank == 0;
    if (s->turbo) {
        s->ex_bank_on = !(x->ex_bank & 0x10) && (x->ex_bank & 0xF) != 0;
        s->ex_bank = x->ex_bank & 0xF;
        s->ex_banks = (int)(sizeof x->exram / sizeof x->exram[0]);
        s->ex_kb = s->ex_banks * 64;
        s->dip = x->dip;
        s->fast_pcg = (x->scrn & 0x20) ? 1 : 0;
        for (int i = 0; i < 4; i++) s->hd[i] = (int)x->hd_secs[i];
    }
    s->cols = x->crtc[1];
    s->lines = (x->crtc[6]) * (x->crtc[9] + 1);
}
/* 시험용: 지금 X1 코어가 보고 있는 입력 (게임 키 E3 의 세 바이트, 조이스틱 1·2, 마지막 키 코드) */
int x1b_inputs(uint8_t gk[3], uint8_t *joy1, uint8_t *joy2, uint16_t *keycode)
{
    if (!g_on) return 0;
    for (int i = 0; i < 3; i++) gk[i] = g_x1.gamekey[i];
    *joy1 = g_x1.joy; *joy2 = x1_get_joy2(); *keycode = g_x1.key_code;
    return 1;
}
void x1b_nmi_reset(void) { if (g_on) x1_nmi_reset(&g_x1); }
void x1b_ipl_reset(void) { if (g_on) x1_ipl_reset(&g_x1); }
void x1b_cmt_cmd(int cmd) { if (g_on) x1_cmt_cmd(&g_x1, (uint8_t)cmd); }
int x1b_cmt_mode(void) { return g_on && g_x1.tape ? g_x1.cmt_cmd : 0; }   /* 지금 데이터 레코더 상태: 0 테이프 없음, 1 정지, 2 재생, 3~6 감는 중, 0A 녹음 */
int x1b_is_turbo(void) { return g_on && g_x1.model == X1_MODEL_TURBO; }
/* turbo 한자 ROM (kanji1~4.rom = which 3~6) 읽기 */
int x1b_kanji(int which, const uint8_t *d, uint32_t n) { return x1_load_rom(&g_x1, which, d, n); }
int x1b_setup(SpcFront *m, int model, const uint8_t *ipl, uint32_t ipl_n, const uint8_t *ank8, uint32_t a8_n, const uint8_t *ank16, uint32_t a16_n)
{
    x1_init(&g_x1, model ? X1_MODEL_TURBO : X1_MODEL_X1);
    if (!x1_load_rom(&g_x1, 0, ipl, ipl_n)) return 0;
    if (ank8 && a8_n) x1_load_rom(&g_x1, 1, ank8, a8_n);
    if (ank16 && a16_n) x1_load_rom(&g_x1, 2, ank16, a16_n);
    g_on = 1;
    m->spc_on = 3;                                                  /* 0 = 없음, 1 = SPC-1000, 2 = SPC-1500, 3 = X1 / X1 turbo */
    for (int i = 0; i < 8; i++) { m->rd[i] = g_x1.ram + i * 0x2000; m->wr[i] = g_x1.ram + i * 0x2000; }
    m->cpu.ctx = m;
    x1b_reset(m);
    return 1;
}

void x1b_reset(SpcFront *m)
{
    x1_reset(&g_x1);
    VDP *v = &m->vdp;
    memset(v->fb, 0, sizeof v->fb);
    v->lines = 192;
    v->reg[7] = 1;
    g_frame_id++;
}

/* ------------------------------------------------------------------ 키보드: 가상 매트릭스(눌림 = 0) → X1 키 코드 */
typedef struct { int8_t row, bit; uint8_t lo, hi; } KeyCh;
static const KeyCh kCh[] = {
    {1,7,'1','!'},{2,7,'2','@'},{3,7,'3','#'},{4,7,'4','$'},{5,7,'5','%'},{6,7,'6','^'},{7,7,'7','&'},{8,7,'8','*'},{9,7,'9','('},{9,3,'0',')'},
    {9,2,'-','_'},{1,0,'=','+'},
    {1,6,'q','Q'},{2,6,'w','W'},{3,6,'e','E'},{4,6,'r','R'},{5,6,'t','T'},{6,6,'y','Y'},{7,6,'u','U'},{8,6,'i','I'},{9,6,'o','O'},{7,3,'p','P'},
    {1,5,'a','A'},{2,5,'s','S'},{3,5,'d','D'},{4,5,'f','F'},{5,5,'g','G'},{6,5,'h','H'},{7,5,'j','J'},{8,5,'k','K'},{9,5,'l','L'},
    {2,2,'z','Z'},{6,3,'x','X'},{1,4,'c','C'},{2,4,'v','V'},{3,4,'b','B'},{4,4,'n','N'},{5,4,'m','M'},
    {6,2,'[','{'},{2,3,']','}'},{9,4,';',':'},{8,3,'\'','"'},{0,5,'\\','|'},{3,3,'`','~'},{6,4,',','<'},{7,4,'.','>'},{8,4,'/','?'},
    {1,2,' ',' '},{1,3,0x0D,0x0D},{3,0,0x08,0x08},{3,2,0x1B,0x1B},{4,2,0x09,0x09},{4,3,0x0B,0x0B},{4,0,0x7F,0x7F},
    {1,1,0x1C,0x1C},{2,1,0x1D,0x1D},{3,1,0x1E,0x1E},{4,1,0x1F,0x1F},                  /* → ← ↑ ↓ */
};
static const KeyCh kPad[] = {                                       /* 숫자패드 (행 10·11, 코드 bit8 = TEN) */
    {10,7,'7','7'},{10,6,'4','4'},{10,5,'1','1'},{10,4,'8','8'},{10,3,'2','2'},{10,2,'9','9'},{10,1,'6','6'},{10,0,'3','3'},
    {11,0,'0','0'},{11,1,'.','.'},{11,2,'-','-'},{11,3,'+','+'},{11,4,'*','*'},{11,5,'/','/'},{11,7,'5','5'},
};
static int pressed(const SpcFront *m, int r, int b) { return !(m->kbd[r] & (1u << b)); }

static uint16_t g_code;                                              /* 지금 X1 에 눌러 둔 키 코드 */
static uint8_t g_mods;
static uint8_t g_caps_toggle, g_caps_prev;

static void keys_to_x1(const SpcFront *m)
{
    uint8_t mods = 0;
    int shift = pressed(m, 0, 1), ctrl = pressed(m, 0, 2), graph = pressed(m, 0, 6);
    int caps = pressed(m, 2, 0);
    if (caps && !g_caps_prev) g_caps_toggle ^= 1;
    g_caps_prev = (uint8_t)caps;
    if (ctrl) mods |= 1;
    if (shift) mods |= 2;
    if (g_caps_toggle) mods |= 8;
    if (graph) mods |= 16;
    uint16_t code = 0;
    for (unsigned i = 0; i < sizeof kCh / sizeof kCh[0] && !code; i++) {
        if (!pressed(m, kCh[i].row, kCh[i].bit)) continue;
        uint8_t c = kCh[i].lo;
        if (c >= 'a' && c <= 'z') {
            if (ctrl) c = (uint8_t)(c & 0x1F);
            else if (shift ^ g_caps_toggle) c = kCh[i].hi;
        } else if (shift) c = kCh[i].hi;
        code = c;
    }
    for (unsigned i = 0; i < sizeof kPad / sizeof kPad[0] && !code; i++)
        if (pressed(m, kPad[i].row, kPad[i].bit)) code = (uint16_t)(0x100 | kPad[i].lo);
    for (int i = 0; i < 5 && !code; i++) if (pressed(m, 5 + i, 1)) code = (uint16_t)(0x171 + i + (shift ? 5 : 0));   /* F1~F5 (Shift = F6~F10) */
    for (int i = 0; i < 5 && !code; i++) if (pressed(m, 12, i)) code = (uint16_t)(0x176 + i);                        /* F6~F10 전용 키 (키 편집기에서 PC 키를 정함) */
    if (mods != g_mods) { g_mods = mods; x1_set_mods(&g_x1, mods); }
    if (code != g_code) {
        if (g_code) x1_key(&g_x1, g_code, 0);
        if (code) x1_key(&g_x1, code, 1);
        g_code = code;
    }
    {   /* E3 게임 키 (QWEADZXC · 숫자패드 · ESC 1 - + * TAB SPACE RET). 방향키도 숫자패드 8 2 4 6 으로 겹쳐 보냄 */
        uint8_t p0 = 0, p1 = 0, p2 = 0;
        static const int8_t q[8][2] = { {1,6},{2,6},{3,6},{1,5},{3,5},{2,2},{6,3},{1,4} };       /* Q W E A D Z X C → bit7..0 */
        for (int i = 0; i < 8; i++) if (pressed(m, q[i][0], q[i][1])) p0 |= (uint8_t)(0x80 >> i);
        for (int i = 0; i < 8; i++) if (pressed(m, 10, 7 - i)) p1 |= (uint8_t)(0x80 >> i);
        if (pressed(m, 3, 1)) p1 |= 0x10;                           /* ↑ = 8 */
        if (pressed(m, 4, 1)) p1 |= 0x08;                           /* ↓ = 2 */
        if (pressed(m, 2, 1)) p1 |= 0x40;                           /* ← = 4 */
        if (pressed(m, 1, 1)) p1 |= 0x02;                           /* → = 6 */
        if (pressed(m, 3, 2)) p2 |= 0x80;
        if (pressed(m, 1, 7)) p2 |= 0x40;
        if (pressed(m, 11, 2)) p2 |= 0x20;
        if (pressed(m, 11, 3)) p2 |= 0x10;
        if (pressed(m, 11, 4)) p2 |= 0x08;
        if (pressed(m, 4, 2)) p2 |= 0x04;
        if (pressed(m, 1, 2)) p2 |= 0x02;
        if (pressed(m, 1, 3)) p2 |= 0x01;
        g_x1.gamekey[0] = p0; g_x1.gamekey[1] = p1; g_x1.gamekey[2] = p2;
    }
}

/* ------------------------------------------------------------------ 한 프레임 */
static int g_keymode;                                                /* 조이스틱 → 키 입력: 0 끔, 1 방향키+Space·Enter, 2 숫자패드 8 2 4 6 + Space·Enter */
void x1b_set_keymode(int v) { g_keymode = v; }

void x1b_run_frame(SpcFront *m)
{
    uint8_t kbd_save[sizeof m->kbd];
    int injected = 0;
    if (g_keymode && (m->joy[0] | m->joy[1])) {                      /* 패드를 키보드로: 눌린 방향·버튼을 가상 키 매트릭스에 눌림(0)으로 겹침 */
        uint8_t j = (uint8_t)(m->joy[0] | m->joy[1]);
        static const int8_t cur[4][2] = { {3,1},{4,1},{2,1},{1,1} };   /* ↑ ↓ ← → */
        static const int8_t pad[4][2] = { {10,4},{10,3},{10,6},{10,1} };   /* 숫자패드 8 2 4 6 */
        memcpy(kbd_save, m->kbd, sizeof kbd_save);
        injected = 1;
        for (int d = 0; d < 4; d++) if (j & (1 << d)) { const int8_t *k = g_keymode == 2 ? pad[d] : cur[d]; ((SpcFront *)m)->kbd[k[0]] &= (uint8_t)~(1u << k[1]); }
        if (j & 16) m->kbd[1] &= (uint8_t)~(1u << 2);                  /* 버튼 1 = Space */
        if (j & 32) m->kbd[1] &= (uint8_t)~(1u << 3);                  /* 버튼 2 = Enter */
    }
    keys_to_x1(m);
    if (injected) memcpy(m->kbd, kbd_save, sizeof kbd_save);
    {   /* 조이스틱(비트 0 위 1 아래 2 왼쪽 3 오른쪽 4 A 5 B) → PSG 포트 A·B (눌림 = 1: 0 위 1 아래 2 왼쪽 3 오른쪽 5 단추1 6 단추2).
         * X1 은 단자가 둘: 조이스틱 1 = PSG R14, 조이스틱 2 = R15 */
        uint8_t out[2];
        for (int p = 0; p < 2; p++) {
            uint8_t j = m->joy[p], v = 0;
            if (j & 1)  v |= 0x01;
            if (j & 2)  v |= 0x02;
            if (j & 4)  v |= 0x04;
            if (j & 8)  v |= 0x08;
            if (j & 16) v |= 0x20;
            if (j & 32) v |= 0x40;
            out[p] = v;
        }
        g_x1.joy = out[0];
        x1_set_joy2(out[1]);
    }
    /* 카세트: 프런트엔드의 테이프 버퍼·위치(감기·위치 메뉴)와 맞춤 */
    if (m->tape != g_x1.tape) { tape_prepare(m); if (m->tape && m->tape_size > 0x28) m->tape_size = x1_tape_regen(m->tape, m->tape_size); x1_tape_insert(&g_x1, m->tape, m->tape_size); x1_tape_set_cap(&g_x1, m->tape_cap); g_tape_seen = 0; }
    else if (m->tape) g_x1.tape_len = m->tape_size;
    if (m->tape && m->tape_pos != g_tape_seen) x1_tape_set_pos(&g_x1, m->tape_pos > g_x1.tape_off ? (uint64_t)(m->tape_pos - g_x1.tape_off) * 8u : 0);
    g_x1.psg.vol_tone = (uint8_t)m->ch_vol[SPC_CH_PSG];
    g_x1.psg.buf_n = 0;
    x1_run_cycles(&g_x1, X1_FRAME_CYCLES);          /* 프런트엔드 박자(약 60 Hz)에 맞춰 일정한 T-state — CRTC 한 바퀴(약 62 Hz)와는 따로 (소리 샘플 수·속도가 맞게) */
    psg_sync(&g_x1.psg, g_x1.cpu.cycles);
    {   /* 소리 → 프런트엔드 믹서 (SPC-1500 다리와 같은 규칙) */
        int n = g_x1.psg.buf_n < PSG_FRAME_MAX ? g_x1.psg.buf_n : PSG_FRAME_MAX;
        int p = m->stereo ? m->pan[SPC_CH_PSG] : 0;
        if (p > 100) p = 100;
        if (p < -100) p = -100;
        int gl = 256 * (100 - (p > 0 ? p : 0)) / 100, gr = 256 * (100 + (p < 0 ? p : 0)) / 100;
        uint32_t peak = 0;
        int fm_seen = 0;
        for (int i = 0; i < n; i++) {
            int32_t v = g_x1.psg.buf[i] * 1196 / 1000;
            int32_t l = v * gl >> 8, r = v * gr >> 8;
            m->psg.buf[i] = (int16_t)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
            m->out_l[i] = (int16_t)(l > 32767 ? 32767 : l < -32768 ? -32768 : l);
            m->out_r[i] = (int16_t)(r > 32767 ? 32767 : r < -32768 ? -32768 : r);
            uint32_t a = (uint32_t)(v < 0 ? -v : v);
            if (a > peak) peak = a;
        }
        uint32_t fm_peak = 0;
        if (g_x1.fm_on && n > 0) {                                /* turbo FM 보드 (YM2151): 믹서의 OPP 칸(SPC_CH_SFG) — 음량·좌우·끄기·계기를 그 칸이 정함 */
            static int32_t fl[PSG_FRAME_MAX], fr[PSG_FRAME_MAX];
            memset(fl, 0, (size_t)n * sizeof fl[0]); memset(fr, 0, (size_t)n * sizeof fr[0]);
            int vol = m->ch_vol[SPC_CH_SFG]; if (vol < 0) vol = 0; if (vol > 200) vol = 200;
            x1_fm_render(&g_x1, n, fl, fr, 256 * vol / 200);         /* 칸 100 = 0.5 배 (MAME 도 0.50): OPM 출력은 여러 채널이면 ±32768 까지 가서 2 배로 했더니(0.12.0) 게임 59개 중 45개가 잘렸음 */
            int p2 = m->stereo ? m->pan[SPC_CH_SFG] : 0;
            if (p2 > 100) p2 = 100;
            if (p2 < -100) p2 = -100;
            int gl2 = 256 * (100 - (p2 > 0 ? p2 : 0)) / 100, gr2 = 256 * (100 + (p2 < 0 ? p2 : 0)) / 100;
            for (int i = 0; i < n; i++) {
                fl[i] = fl[i] * gl2 >> 8; fr[i] = fr[i] * gr2 >> 8;
                int32_t l = m->out_l[i] + fl[i], r = m->out_r[i] + fr[i], v = m->psg.buf[i] + (fl[i] + fr[i]) / 2;
                m->out_l[i] = (int16_t)(l > 32767 ? 32767 : l < -32768 ? -32768 : l);
                m->out_r[i] = (int16_t)(r > 32767 ? 32767 : r < -32768 ? -32768 : r);
                m->psg.buf[i] = (int16_t)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
                uint32_t al = (uint32_t)(fl[i] < 0 ? -fl[i] : fl[i]), ar = (uint32_t)(fr[i] < 0 ? -fr[i] : fr[i]);
                if (al > fm_peak) fm_peak = al;
                if (ar > fm_peak) fm_peak = ar;
            }
            fm_seen = fm_peak > 64;
        }
        m->psg.buf_n = n;
        for (int c = 0; c < SPC_CH_N; c++) m->lvl[c] = 0;
        m->psg.tone_seen = 0;
        if (g_x1.psg.tone_seen) { m->lvl[SPC_CH_PSG] = (uint16_t)(peak > 65535 ? 65535 : peak); m->psg.tone_seen = 1; }
        if (fm_seen) { m->lvl[SPC_CH_SFG] = (uint16_t)(fm_peak > 65535 ? 65535 : fm_peak); m->psg.tone_seen = 1; }
        m->chip_act = (g_x1.psg.tone_seen ? 1 : 0) | (fm_seen ? (1 << 6) : 0);   /* 활동 표시: PSG = 0 번 비트, OPP 칸 = 6 번 비트 (spc_ch_info 의 act_bit) */
        g_x1.psg.tone_seen = 0;
    }
    for (int l = 0; l < 13; l++) m->kbd_row_reads[l]++;          /* X1 은 키를 서브 CPU 가 읽으므로 "그 행을 읽었다" 를 프레임마다 센다 → 최소 눌림 프레임이 지나면 바로 뗌 (전에는 읽음이 0 이라 20프레임 동안 눌려 글자가 반복됐음) */
    m->tape_motor = g_x1.cmt_motor;
    if (m->tape && g_x1.tape_dirty) {        /* 녹음된 만큼 프런트엔드 테이프에 반영 (길이·샘플 수 머리) */
        g_x1.tape_dirty = 0;
        m->tape_size = g_x1.tape_len;
        m->tape_dirty = 1;
        if (m->tape_size >= 0x28 && !memcmp(m->tape, "TAPE", 4)) {
            uint32_t bits = (m->tape_size - 0x28) * 8u;
            m->tape[0x20] = (uint8_t)bits; m->tape[0x21] = (uint8_t)(bits >> 8); m->tape[0x22] = (uint8_t)(bits >> 16); m->tape[0x23] = (uint8_t)(bits >> 24);
        }
    }
    if (m->tape) { m->tape_pos = g_x1.tape_off + (uint32_t)(g_x1.tape_pos >> 3); g_tape_seen = m->tape_pos; }
    m->frame++;
    m->vdp.frame++;
    g_frame_id++;
}

void x1b_row(int y, uint32_t *line640) { x1_render_line(&g_x1, y, line640); }

/* ------------------------------------------------------------------ 상태 저장: ROM·훅(구조체 끝)을 뺀 앞부분. 디스크 이미지 포인터는 지금 것 그대로 */
int x1b_st_get(const void **p, uint32_t *n)
{
    if (!g_on) return 0;
    *p = &g_x1; *n = (uint32_t)X1_STATE_SIZE;
    return 1;
}
int x1b_st_put(SpcFront *m, const uint8_t *p, uint32_t n)
{
    if (!g_on || n != X1_STATE_SIZE) return 0;
    Z80 keep = g_x1.cpu;
    uint8_t *dk[4]; uint32_t dl[4]; uint8_t wp[4];
    for (int i = 0; i < 4; i++) { dk[i] = g_x1.disk[i]; dl[i] = g_x1.disk_len[i]; wp[i] = g_x1.disk_wp[i]; }
    memcpy(&g_x1, p, n);
    for (int i = 0; i < 4; i++) { g_x1.disk[i] = dk[i]; g_x1.disk_len[i] = dl[i]; g_x1.disk_wp[i] = wp[i]; }
    g_x1.cpu.ctx = keep.ctx; g_x1.cpu.rdp = keep.rdp; g_x1.cpu.wrp = keep.wrp;
    g_x1.cpu.mem_read = keep.mem_read; g_x1.cpu.mem_write = keep.mem_write;
    g_x1.cpu.io_read = keep.io_read; g_x1.cpu.io_write = keep.io_write;
    for (int i = 0; i < 8; i++) { m->rd[i] = g_x1.ram + i * 0x2000; m->wr[i] = g_x1.ram + i * 0x2000; }
    g_frame_id++;
    return 1;
}
static uint32_t fnv(uint32_t h, uint32_t v) { for (int i = 0; i < 4; i++) { h ^= (v >> (8 * i)) & 0xFF; h *= 16777619u; } return h; }
uint32_t x1b_st_ver(void)
{
    uint32_t h = 2166136261u;
#define FP(v) h = fnv(h, (uint32_t)(v))
    FP(0x1001); FP(sizeof(X1)); FP(X1_STATE_SIZE); FP(offsetof(X1, cpu)); FP(offsetof(X1, ram)); FP(offsetof(X1, gram)); FP(offsetof(X1, pcg));
    FP(offsetof(X1, crtc)); FP(offsetof(X1, psg)); FP(offsetof(X1, ctc)); FP(offsetof(X1, fdc_trk)); FP(offsetof(X1, frame_count)); FP(sizeof(Z80));
#undef FP
    return h | 1u;
}
