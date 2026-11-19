/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * machine.c - 기종 적재 (설계서 §5)
 * config.ini의 ROM 경로("Machines/X/a.rom" 또는 "Machines\X\a.rom", "Machines/Shared Roms/b.rom")는
 * USB 최상위 기준으로 먼저 찾고, 없으면 그 기종 폴더에서 파일 이름으로 찾는다.
 */
#include "machine.h"
#include "../src/spcbridge.h"
#include "../src/spcbridge15.h"
#include "../src/x1bridge.h"
#include <string.h>

#define ROM_POOL (1024u * 1024u)
static uint8_t rom_pools[2][ROM_POOL];      /* 번갈아 씀: 새 기종 적재가 실패해도 지금 기종은 그대로 */
static int pool_cur;
static char cfg[65536];

static void put(char *d, int max, const char *s)
{
    int k = (int)strlen(d);
    while (*s && k < max - 1) d[k++] = *s++;
    d[k] = 0;
}

uint8_t *machine_big;                   /* 3.4.0: 큰 펌웨어 롬 (FS-A1GT 4 MB 등) 자리, 플랫폼이 정함 */
uint32_t machine_big_size;
uint8_t *cart_big;                      /* 4.0.129: 2 MiB 넘는 카트리지 롬 (ASCII16-X·Yamanooto 8 MB) 자리 (NULL이면 못 씀) */
uint32_t cart_big_size;
int (*machine_rom_find)(const char *base, uint8_t *buf, uint32_t max, uint32_t *size);
void (*machine_rom_seen)(const char *base, const uint8_t *data, uint32_t size);


/* ---- x86spc: SPC 기종 (config.ini 에 "Type=SPC" 줄이 있음). 형식:
 *   Type=SPC / Model=SPC-1000 / Rom=spcall.rom / Font=MC6847.ROM (글꼴은 없어도 켬)  */
static int cfg_value(const char *c, uint32_t n, const char *key, char *out, int max)
{
    int kl = (int)strlen(key);
    for (uint32_t i = 0; i < n;) {
        uint32_t e = i;
        while (e < n && c[e] != '\n' && c[e] != '\r') e++;
        if ((int)(e - i) > kl && !strncmp(c + i, key, (size_t)kl) && c[i + kl] == '=') {
            int k = 0;
            for (uint32_t j = i + (uint32_t)kl + 1; j < e && k < max - 1; j++) out[k++] = c[j];
            while (k > 0 && (out[k - 1] == ' ' || out[k - 1] == '\t')) k--;
            out[k] = 0;
            return 1;
        }
        i = e;
        while (i < n && (c[i] == '\n' || c[i] == '\r')) i++;
    }
    return 0;
}
static int is_spc_cfg(const char *c, uint32_t n)
{
    char t[32];
    return cfg_value(c, n, "Type", t, sizeof t) && !strncmp(t, "SPC", 3);
}
/* Machines\<이름>\<파일> 에서 읽기: 먼저 그 기종 폴더, 없으면 Machines\Shared Roms. 성공 0 */
static int spc_read(MachineRead rd, const char *name, const char *file, uint8_t *buf, uint32_t max, uint32_t *size)
{
    char p[512] = "0:\\Machines\\";
    put(p, sizeof p, name); put(p, sizeof p, "\\"); put(p, sizeof p, file);
    if (!rd(p, buf, max, size)) return 0;
    char q[512] = "0:\\Machines\\Shared Roms\\";
    put(q, sizeof q, file);
    return rd(q, buf, max, size);
}
/* SPC-1500: config.ini 의 Rom=(IPL 32 KB) Basic=(32 KB) Font0~3=(영문·초성·중성·종성 각 8 KB). ROM 은 저작권 자료라 사용자가 기종 폴더에 둔다 */
static const char *const kS15Keys[6] = { "Rom", "Basic", "Font0", "Font1", "Font2", "Font3" };
static const char *const kS15Defs[6] = { "ipl.rom", "basic.rom", "ss150fnt.bin", "ss151fnt.bin", "ss152fnt.bin", "ss153fnt.bin" };
static int spc1500_names(const char *c, uint32_t n, char names[6][128])
{
    for (int i = 0; i < 6; i++) { names[i][0] = 0; cfg_value(c, n, kS15Keys[i], names[i], 128); if (!names[i][0]) { names[i][0] = 0; put(names[i], 128, kS15Defs[i]); } }
    return 0;
}
static int spc1500_machine_load(SpcFront *m, MachineRead rd, const char *name, MachineProfile *out, char *err, int errlen)
{
    char names[6][128];
    spc1500_names(cfg, (uint32_t)strlen(cfg), names);
    int np = !pool_cur;
    uint8_t *buf = rom_pools[np];
    uint8_t *ipl = buf, *basic = buf + 0x10000, *font = buf + 0x20000;
    uint32_t sz = 0;
    for (int i = 0; i < 6; i++) {
        uint8_t *dst = i == 0 ? ipl : i == 1 ? basic : font + (i - 2) * 0x2000;
        uint32_t want = i < 2 ? 32768u : 8192u;
        if (spc_read(rd, name, names[i], dst, want + 1, &sz)) { err[0] = 0; put(err, errlen, "missing ROM "); put(err, errlen, names[i]); return -1; }
        if (sz != want) { err[0] = 0; put(err, errlen, "bad ROM size "); put(err, errlen, names[i]); return -1; }
    }
    m->spc_on = 0;
    if (!s15b_setup(m, ipl, basic, font)) { err[0] = 0; put(err, errlen, "bad SPC-1500 ROM"); return -1; }
    {   char dc[8] = "";                            /* 디스크 카드 SD-1500A (선택): DiskCard=1 */
        cfg_value(cfg, (uint32_t)strlen(cfg), "DiskCard", dc, sizeof dc);
        if (dc[0] == '1') s15b_fdd_setup();
    }
    pool_cur = np;
    if (out) {
        static MachineProfile sp;
        memset(&sp, 0, sizeof sp);
        put(sp.id, sizeof sp.id, name); put(sp.model, sizeof sp.model, "SPC-1500"); put(sp.manufacturer, sizeof sp.manufacturer, "Samsung");
        sp.z80_hz = 4000000;
        *out = sp;
    }
    return 0;
}

/* X1 / X1 turbo: config.ini 의 Model=X1 또는 X1turbo, Rom=(IPL 4 KB 또는 32 KB) Ank8=(2 KB) Ank16=(4 KB). ROM 은 저작권 자료라 사용자가 기종 폴더에 둔다 */
static int x1_machine_load(SpcFront *m, MachineRead rd, const char *name, MachineProfile *out, char *err, int errlen)
{
    char rf[128] = "", a8f[128] = "", a16f[128] = "", model[32] = "X1";
    cfg_value(cfg, (uint32_t)strlen(cfg), "Rom", rf, sizeof rf);
    cfg_value(cfg, (uint32_t)strlen(cfg), "Ank8", a8f, sizeof a8f);
    cfg_value(cfg, (uint32_t)strlen(cfg), "Ank16", a16f, sizeof a16f);
    cfg_value(cfg, (uint32_t)strlen(cfg), "Model", model, sizeof model);
    if (!rf[0]) put(rf, sizeof rf, "ipl.rom");
    if (!a8f[0]) put(a8f, sizeof a8f, "ank8.rom");
    if (!a16f[0]) put(a16f, sizeof a16f, "ank16.rom");
    int turbo = (model[2] == 't' || model[2] == 'T');
    int np = !pool_cur;
    uint8_t *buf = rom_pools[np];
    uint8_t *ipl = buf, *k8 = buf + 0x10000, *k16 = buf + 0x20000;
    uint32_t ni = 0, n8 = 0, n16 = 0;
    if (spc_read(rd, name, rf, ipl, 0x8001, &ni)) { err[0] = 0; put(err, errlen, "missing ROM "); put(err, errlen, rf); return -1; }
    if (ni != 0x1000 && ni != 0x8000) { err[0] = 0; put(err, errlen, "bad ROM size "); put(err, errlen, rf); return -1; }
    if (spc_read(rd, name, a8f, k8, 0x801, &n8)) n8 = 0;            /* ANK 글꼴은 없어도 켜짐 (글자만 비어 보임) */
    if (spc_read(rd, name, a16f, k16, 0x1001, &n16)) n16 = 0;
    m->spc_on = 0;
    s15b_off();
    if (!x1b_setup(m, turbo, ipl, ni, n8 ? k8 : 0, n8, n16 ? k16 : 0, n16)) { err[0] = 0; put(err, errlen, "bad X1 ROM"); return -1; }
    if (turbo) {                                                    /* 한자 ROM(kanji1~4.rom)은 있으면 씀 — 없어도 켜짐(한자만 안 보임) */
        static const char *const kn[4] = { "kanji1.rom", "kanji2.rom", "kanji3.rom", "kanji4.rom" };
        uint8_t *kb = buf + 0x30000;
        for (int i = 0; i < 4; i++) { uint32_t nk = 0; if (!spc_read(rd, name, kn[i], kb, 0x8001, &nk) && nk == 0x8000) x1b_kanji(3 + i, kb, nk); }
    }
    pool_cur = np;
    if (out) {
        static MachineProfile sp;
        memset(&sp, 0, sizeof sp);
        put(sp.id, sizeof sp.id, name); put(sp.model, sizeof sp.model, turbo ? "X1turbo" : "X1"); put(sp.manufacturer, sizeof sp.manufacturer, "Sharp");
        sp.z80_hz = 4000000;
        *out = sp;
    }
    return 0;
}

static int spc_machine_load(SpcFront *m, MachineRead rd, const char *name, MachineProfile *out, char *err, int errlen)
{
    char romf[128] = "", fontf[128] = "", model[32] = "SPC-1000";
    cfg_value(cfg, (uint32_t)strlen(cfg), "Rom", romf, sizeof romf);
    cfg_value(cfg, (uint32_t)strlen(cfg), "Font", fontf, sizeof fontf);
    cfg_value(cfg, (uint32_t)strlen(cfg), "Model", model, sizeof model);
    if (!strncmp(model, "SPC-1500", 8)) return spc1500_machine_load(m, rd, name, out, err, errlen);
    if (!strncmp(model, "X1", 2)) return x1_machine_load(m, rd, name, out, err, errlen);
    if (!romf[0]) { err[0] = 0; put(err, errlen, "SPC config.ini: Rom= missing"); return -1; }
    int np = !pool_cur;
    uint8_t *buf = rom_pools[np];
    uint32_t rn = 0, fn = 0;
    if (spc_read(rd, name, romf, buf, 32768 + 1, &rn)) { err[0] = 0; put(err, errlen, "missing ROM "); put(err, errlen, romf); return -1; }
    static uint8_t font[1024];
    if (fontf[0] && spc_read(rd, name, fontf, font, sizeof font, &fn)) fn = 0;
    m->spc_on = 0;
    if (!spcbridge_setup(m, buf, rn, fn ? font : 0, fn)) { err[0] = 0; put(err, errlen, "bad SPC ROM size (need 32768)"); return -1; }
    pool_cur = np;
    {   /* 디스크 카드 (선택): FddRom=sd725a.bin (4096 바이트) */
        char fddf[128] = "";
        static uint8_t fddrom[4096 + 1];
        uint32_t dn = 0;
        cfg_value(cfg, (uint32_t)strlen(cfg), "FddRom", fddf, sizeof fddf);
        if (fddf[0] && !spc_read(rd, name, fddf, fddrom, sizeof fddrom, &dn)) spcbridge_fdd_setup(m, fddrom, dn);
        char vu[32] = "";                                   /* VDP-UNIT (TMS9928A 확장 카드): VdpUnit=TMS9928A (ROM 없음) */
        cfg_value(cfg, (uint32_t)strlen(cfg), "VdpUnit", vu, sizeof vu);
        if (vu[0] && strncmp(vu, "none", 4) && strcmp(vu, "0")) spcbridge_vdp_setup(m);
    }
    if (out) {
        static MachineProfile sp;
        memset(&sp, 0, sizeof sp);
        put(sp.id, sizeof sp.id, name); put(sp.model, sizeof sp.model, model); put(sp.manufacturer, sizeof sp.manufacturer, "Samsung");
        sp.z80_hz = 4000000;
        *out = sp;
    }
    return 0;
}

int machine_load(SpcFront *m, MachineRead rd, const char *name, MachineProfile *out, char *err, int errlen)
{
    char path[512] = "0:\\Machines\\";
    put(path, sizeof path, name);
    put(path, sizeof path, "\\config.ini");
    uint32_t n = 0;
    if (rd(path, (uint8_t *)cfg, sizeof cfg - 1, &n) || !n) {
        err[0] = 0; put(err, errlen, "missing "); put(err, errlen, path + 2);
        return -1;
    }
    if (n > sizeof cfg - 1) n = sizeof cfg - 1;
    cfg[n] = 0;
    if (is_spc_cfg(cfg, n)) return spc_machine_load(m, rd, name, out, err, errlen);   /* x86spc */
    err[0] = 0; put(err, errlen, "not an SPC machine (config.ini needs Type=SPC)");
    return -1;
}

/* 기종을 켤 수 있는지 미리 검사 (요구 4). 기종은 바꾸지 않는다.
 * 반환: 0 켤 수 있음, 1 BIOS 파일 없음(miss에 파일 경로), 2 아직 지원하지 않는 VDP, 3 config.ini 없음·오류 */
int machine_check(MachineRead rd, const char *name, char *miss, int misslen)
{
    static char ccfg[16384];
    static uint8_t probe[16];                          /* 있는지만 보면 되므로 앞 16바이트만 (2.11: 전에는 64 KiB씩 읽어 느렸음) */
    char path[512] = "0:\\Machines\\";
    put(path, sizeof path, name);
    put(path, sizeof path, "\\config.ini");
    uint32_t n = 0;
    miss[0] = 0;
    if (rd(path, (uint8_t *)ccfg, sizeof ccfg - 1, &n) || !n) { put(miss, misslen, "config.ini"); return 3; }
    if (n > sizeof ccfg - 1) n = sizeof ccfg - 1;
    ccfg[n] = 0;
    if (is_spc_cfg(ccfg, n)) {                          /* x86spc: ROM 파일이 있는지만 본다 */
        char romf[128] = "";
        uint32_t sz = 0;
        char model[32] = "";
        cfg_value(ccfg, n, "Model", model, sizeof model);
        if (!strncmp(model, "X1", 2)) {                        /* X1: IPL ROM 하나만 있으면 켤 수 있음 (ANK 글꼴은 없어도 됨) */
            char rf[128] = "ipl.rom";
            cfg_value(ccfg, n, "Rom", rf, sizeof rf);
            if (spc_read(rd, name, rf, probe, sizeof probe, &sz)) { put(miss, misslen, rf); return 1; }
            return 0;
        }
        if (!strncmp(model, "SPC-1500", 8)) {                  /* ROM 6개가 모두 있어야 켤 수 있음 */
            char names[6][128];
            spc1500_names(ccfg, n, names);
            for (int i = 0; i < 6; i++) if (spc_read(rd, name, names[i], probe, sizeof probe, &sz)) { put(miss, misslen, names[i]); return 1; }
            return 0;
        }
        cfg_value(ccfg, n, "Rom", romf, sizeof romf);
        if (!romf[0] || spc_read(rd, name, romf, probe, sizeof probe, &sz)) { put(miss, misslen, romf[0] ? romf : "Rom="); return 1; }
        return 0;
    }
    put(miss, misslen, "Type=SPC");
    return 3;
}

/* 4.0.28: 처음 켤 기종 고르기 — 기존 PC(DPC-200 롬이 있는 USB)는 그대로 DPC-200, 롬이 없으면 C-BIOS */
const char *machine_default_name(MachineRead rd)
{
    (void)rd;
    return FALLBACK_MACHINE;                           /* 4.0.34: 아무 상태도 없을 때 기본은 늘 MSX - C-BIOS */                           /* C-BIOS는 내장본이 있으므로 항상 켤 수 있음 */
}
