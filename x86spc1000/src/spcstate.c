/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spcstate.c - 장치별 상태 저장 (spcstate.h 설명 참고). SPC-1000 용으로 줄인 판 (옛 MSX 판: removed_stage6/src/spcstate_old.c)
 *  - 덩이 "COR2" = MSX 구조체의 핵심 필드 표, 장치 덩이 CPU·VDP·PROF·PSG0, 그리고 SPC 본체(SPCM)·디스크 카드(SPCF)·VDP 카드(SPCV)
 *  - 장치 구조를 바꿀 때: 그 장치 줄의 판 번호를 올림 (길이만 바뀌어도 저절로 건너뜀). SPC* 덩이의 판은 구조체 배치 지문(spcbridge_st_ver)
 */
#include "spcstate.h"
#include "spcbridge.h"
#include <stddef.h>
#include <string.h>

#define DEV(t, f, v) { t, (uint32_t)offsetof(SpcFront, f), (uint32_t)sizeof(((SpcFront *)0)->f), v }
const SpcStDev spc_st_devs[] = {
    DEV("CPU ", cpu, 1), DEV("VDP ", vdp, 6), DEV("PROF", prof, 1), DEV("PSG0", psg, 1),
};
const int spc_st_ndevs = (int)(sizeof spc_st_devs / sizeof spc_st_devs[0]);
/* CORE 필드 표 — MSX 구조체에서 장치 덩이·포인터·설정·큰 버퍼를 뺀 필드. 덩이 "COR2" 에 필드마다 [이름 길이 u8][이름][크기 u32][내용].
 * 불러올 때 이름으로 맞춤: 크기가 같으면 덮고, 다르면 그 필드만 건너뜀, 파일에 없는 새 필드는 켠 상태 그대로. 새 필드를 MSX 에 더하면 여기에도 한 줄 */
#define CF(f) { #f, (uint32_t)offsetof(SpcFront, f), (uint32_t)sizeof(((SpcFront *)0)->f) }
const SpcStField spc_st_core[] = {
    CF(spc_on), CF(tape_pos), CF(tape_motor), CF(chip_act), CF(frame), CF(rtc_now),
};
const int spc_st_ncore = (int)(sizeof spc_st_core / sizeof spc_st_core[0]);
#define COR2_VER 1

uint32_t st_put(uint8_t *out, uint32_t max, const char tag[4], uint32_t ver, const void *data, uint32_t len)
{
    uint32_t pad = (4u - (len & 3u)) & 3u;
    if ((uint64_t)ST_CHUNK_HDR + len + pad > max) return 0;
    memcpy(out, tag, 4); memcpy(out + 4, &ver, 4); memcpy(out + 8, &len, 4);
    if (len) memcpy(out + ST_CHUNK_HDR, data, len);
    memset(out + ST_CHUNK_HDR + len, 0, pad);
    return ST_CHUNK_HDR + len + pad;
}

const uint8_t *st_find(const uint8_t *buf, uint32_t len, const char tag[4], uint32_t *ver, uint32_t *size)
{
    uint32_t p = 0;
    while (p + ST_CHUNK_HDR <= len) {
        uint32_t v, l;
        memcpy(&v, buf + p + 4, 4); memcpy(&l, buf + p + 8, 4);
        if (l > len - p - ST_CHUNK_HDR) return 0;           /* 잘린 파일 */
        if (!memcmp(buf + p, tag, 4)) { if (ver) *ver = v; if (size) *size = l; return buf + p + ST_CHUNK_HDR; }
        p += ST_CHUNK_HDR + l + ((4u - (l & 3u)) & 3u);
    }
    return 0;
}

/* COR2 덩이 내용 크기 */
static uint32_t cor2_size(void)
{
    uint32_t s = 0;
    for (int i = 0; i < spc_st_ncore; i++) s += 1u + (uint32_t)strlen(spc_st_core[i].name) + 4u + spc_st_core[i].size;
    return s;
}
static void cor2_write(SpcFront *m, uint8_t *o)
{
    for (int i = 0; i < spc_st_ncore; i++) {
        const SpcStField *f = &spc_st_core[i];
        uint8_t nl = (uint8_t)strlen(f->name);
        *o++ = nl; memcpy(o, f->name, nl); o += nl; memcpy(o, &f->size, 4); o += 4;
        memcpy(o, (uint8_t *)m + f->off, f->size); o += f->size;
    }
}
/* 기록을 하나씩: 돌려줌 1 = 하나 읽음, 0 = 끝, -1 = 깨짐 */
static int cor2_next(const uint8_t *p, uint32_t len, uint32_t *at, const char **name, uint32_t *nlen, const uint8_t **data, uint32_t *size)
{
    if (*at == len) return 0;
    if (*at + 1 > len) return -1;
    uint32_t nl = p[*at];
    if (!nl || *at + 1 + nl + 4 > len) return -1;
    uint32_t sz; memcpy(&sz, p + *at + 1 + nl, 4);
    if (sz > len - (*at + 1 + nl + 4)) return -1;
    *name = (const char *)p + *at + 1; *nlen = nl; *data = p + *at + 1 + nl + 4; *size = sz;
    *at += 1 + nl + 4 + sz;
    return 1;
}
static int cor2_valid(const uint8_t *p, uint32_t len)
{
    uint32_t at = 0, nl, sz; const char *nm; const uint8_t *d; int r, n = 0;
    while ((r = cor2_next(p, len, &at, &nm, &nl, &d, &sz)) == 1) n++;
    return r == 0 && n > 0;
}
static void skip_add(char *s, int max, const char *tag);
static void skip_name(char *s, int max, const char *name, uint32_t nl)
{
    if (!s || max < 8) return;
    int n = (int)strlen(s);
    if (n + 6 + (int)nl + 2 >= max) return;
    if (n) s[n++] = ',';
    memcpy(s + n, "CORE.", 5); n += 5; memcpy(s + n, name, nl); n += (int)nl;
    s[n] = 0;
}
/* 이름으로 맞춰 덮기 */
static void cor2_read(SpcFront *m, const uint8_t *p, uint32_t len, char *skipped, int skiplen)
{
    uint32_t at = 0, nl, sz; const char *nm; const uint8_t *d;
    while (cor2_next(p, len, &at, &nm, &nl, &d, &sz) == 1) {
        for (int i = 0; i < spc_st_ncore; i++) {
            const SpcStField *f = &spc_st_core[i];
            if (strlen(f->name) != nl || memcmp(f->name, nm, nl)) continue;
            if (sz == f->size) memcpy((uint8_t *)m + f->off, d, sz);
            else skip_name(skipped, skiplen, nm, nl);        /* 크기가 바뀐 필드: 켠 상태 그대로 */
            break;
        }                                                   /* 표에 없는 이름(없어진 필드)은 버림 */
    }
}


static void skip_add(char *s, int max, const char *tag)
{
    if (!s || max < 8) return;
    int n = (int)strlen(s);
    if (n + 6 >= max) return;
    if (n) s[n++] = ',';
    for (int i = 0; i < 4 && tag[i] != ' '; i++) s[n++] = tag[i];
    s[n] = 0;
}

uint32_t spc_st_save(SpcFront *m, uint8_t *out, uint32_t max)
{
    uint32_t len = 0, k, cs = cor2_size();
    if (ST_CHUNK_HDR + cs + 4 > max) return 0;
    memcpy(out, "COR2", 4); { uint32_t v = COR2_VER; memcpy(out + 4, &v, 4); } memcpy(out + 8, &cs, 4);
    cor2_write(m, out + ST_CHUNK_HDR);
    len = ST_CHUNK_HDR + cs; while (len & 3u) out[len++] = 0;
    for (int i = 0; i < spc_st_ndevs; i++) {
        const SpcStDev *d = &spc_st_devs[i];
        if (!(k = st_put(out + len, max - len, d->tag, d->ver, (uint8_t *)m + d->off, d->size))) return 0;
        len += k;
    }
    if (m->spc_on) {                                        /* 본체(SPCM)·디스크 카드(SPCF)·VDP 카드(SPCV) 통째 (판 = 구조체 배치 지문) */
        static const char tg[3][4] = { { 'S', 'P', 'C', 'M' }, { 'S', 'P', 'C', 'F' }, { 'S', 'P', 'C', 'V' } };
        for (int w = 0; w < 3; w++) {
            const void *sp; uint32_t sn;
            if (!spcbridge_st_get(m, w, &sp, &sn)) continue;
            if (!(k = st_put(out + len, max - len, tg[w], spcbridge_st_ver(w), sp, sn))) return 0;
            len += k;
        }
    }
    return len;
}

int spc_st_check(const uint8_t *buf, uint32_t len)
{
    uint32_t v, s;
    const uint8_t *c2 = st_find(buf, len, "COR2", &v, &s);   /* 필드 표 — 판만 맞으면 됨 (필드는 이름으로 맞춤) */
    if (!c2 || v != COR2_VER || !cor2_valid(c2, s)) return -1;
    return 0;
}

int spc_st_load(SpcFront *m, const uint8_t *buf, uint32_t len, char *skipped, int skiplen)
{
    if (skipped && skiplen) skipped[0] = 0;
    uint32_t v, s;
    if (spc_st_check(buf, len)) return -1;
    uint32_t core_len = 0;
    const uint8_t *cor2 = st_find(buf, len, "COR2", &v, &core_len);
    /* 지금 기계의 포인터·설정을 잡아 둠 */
    Z80 cpu = m->cpu;
    uint8_t *tape = m->tape; uint32_t tape_size = m->tape_size, tape_cap = m->tape_cap;
    int ch_vol[SPC_CH_N]; memcpy(ch_vol, m->ch_vol, sizeof ch_vol);
    cor2_read(m, cor2, core_len, skipped, skiplen);
    for (int i = 0; i < spc_st_ndevs; i++) {
        const SpcStDev *d = &spc_st_devs[i];
        const uint8_t *p = st_find(buf, len, d->tag, &v, &s);
        if (p && v == d->ver && s == d->size) memcpy((uint8_t *)m + d->off, p, d->size);
        else skip_add(skipped, skiplen, d->tag);
    }
    /* 포인터·설정 되살리기 */
    m->cpu.ctx = cpu.ctx;
    m->cpu.mem_read = cpu.mem_read; m->cpu.mem_write = cpu.mem_write;
    m->cpu.io_read = cpu.io_read; m->cpu.io_write = cpu.io_write;
    if (!tape) { m->tape = 0; m->tape_size = 0; m->tape_pos = 0; }
    else { m->tape = tape; m->tape_size = tape_size; m->tape_cap = tape_cap; if (m->tape_pos > m->tape_size) m->tape_pos = 0; }
    m->tape_dirty = 0;
    memcpy(m->ch_vol, ch_vol, sizeof ch_vol);
    if (m->spc_on) {
        static const char tg[3][5] = { "SPCM", "SPCF", "SPCV" };
        for (int w = 0; w < 3; w++) {
            const void *sp; uint32_t sn;
            if (!spcbridge_st_get(m, w, &sp, &sn)) continue;
            const uint8_t *p = st_find(buf, len, tg[w], &v, &s);
            if (!p) spcbridge_st_missing(m, w);
            else if (v != spcbridge_st_ver(w) || !spcbridge_st_put(m, w, p, s)) skip_add(skipped, skiplen, tg[w]);
        }
    }
    return 0;
}
