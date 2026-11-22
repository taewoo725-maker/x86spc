/* 만든이: KimTaeWoo */
/* msx2spc.c - MSX1 카세트(.cas, BLOAD 게임)를 SPC-1000 + VDP-UNIT 용 테이프(.cas)로 바꾸는 변환기 (Windows exe, 0.13.9)
 *   빌드: make msx2spc.exe  (x86_64-w64-mingw32-gcc, tools/msx2spc/Makefile.msx2spc 참고)
 *   사용: msx2spc 입력.cas [출력.cas] [-f 프레임] [-n 이름] [-p 프레임] [-k]
 *     -f  게임이 안정됐다고 보고 상태를 찍을 프레임 (기본 1500)      -p  그 프레임부터 30 프레임 스페이스 (시작 키를 눌러야 상태가 잡히는 게임)
 *     -n  SPC 테이프 이름 (LOAD 때 FOUND: 에 보임, 기본 = 파일 이름)  -k  포트 직접 접근 명령 자동 변환을 끔
 *   하는 일: ① MSX 흉내 하니스(msxsnap)로 게임을 돌려 상태(RAM·VRAM·VDP·PSG·CPU)를 찍음 (BLOAD 파일이 둘이면 둘째를 실행)
 *            ② 게임이 BIOS 없이 VDP·PSG·키보드 포트를 직접 쓰면 무작위 키로 12000 프레임 더 돌려 그 명령 목록을 모음
 *            ③ shim(대체 BIOS)과 함께 SPC-1000 테이프(.cas)로 만듦 — 포트 명령은 RST 호출로 바꿈 (README.txt B 방식)
 *   msxsnap 부분은 같은 exe 가 "--snap" 으로 자기 자신을 다시 불러 돌린다. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <windows.h>
#include "shim_data.h"

#define main msxsnap_main
#include "msxsnap.c"
#undef main

/* ---------- 테이프 만들기 (build_snap.py 의 C 판) ---------- */
static uint8_t *bits; static size_t nbits, capbits;
static void pb(int b) { if (nbits >= capbits) { capbits = capbits ? capbits * 2 : 1 << 20; bits = realloc(bits, capbits); } bits[nbits++] = (uint8_t)b; }
static void byte_bits(uint8_t *seg, size_t *n, int v) { seg[(*n)++] = 1; for (int k = 7; k >= 0; k--) seg[(*n)++] = (uint8_t)((v >> k) & 1); }
static void bits_block(const uint8_t *body, size_t len, int header) {
    int K = header ? 40 : 20; size_t lead = header ? 0x55F0 : 0x2AF8;
    for (size_t i = 0; i < lead; i++) pb(0);
    for (int i = 0; i < K; i++) pb(1);
    for (int i = 0; i < K; i++) pb(0);
    pb(1);
    size_t sn = 0, ones = 0; uint8_t *seg = malloc(len * 9 + 40);
    for (size_t i = 0; i < len; i++) { byte_bits(seg, &sn, body[i]); for (int k = 0; k < 8; k++) ones += (body[i] >> k) & 1; }
    byte_bits(seg, &sn, (int)(ones >> 8)); byte_bits(seg, &sn, (int)(ones & 255)); seg[sn++] = 1;
    for (size_t i = 0; i < sn; i++) pb(seg[i]);
    for (int i = 0; i < 256; i++) pb(0);
    for (size_t i = 0; i < sn; i++) pb(seg[i]);
    free(seg);
}
static void header_block(const char *name, unsigned length, unsigned addr, const uint8_t *code, size_t codelen, int idx) {
    uint8_t h[128]; memset(h, 0, sizeof h); h[0] = 1;
    size_t nl = strlen(name); if (nl > 16) nl = 16; memcpy(h + 1, name, nl);
    h[18] = (uint8_t)length; h[19] = (uint8_t)(length >> 8); h[20] = (uint8_t)addr; h[21] = (uint8_t)(addr >> 8); h[22] = (uint8_t)idx;
    h[0x40] = h[0x41] = h[0x42] = 8; memcpy(h + 0x4A, code, codelen);
    bits_block(h, 128, 1);
}

static const uint8_t PORTS_OK[] = { 0x98, 0x99, 0xA0, 0xA1, 0xA2, 0xA9, 0xAA };
static int port_ok(int p) { for (size_t i = 0; i < sizeof PORTS_OK; i++) if (PORTS_OK[i] == p) return 1; return 0; }
/* 2 바이트 명령 → 바꿀 2 바이트 (shim.asm RST 08/10/18/20). 없으면 0 */
static int patch_for(uint8_t a, uint8_t b, uint8_t *ra, uint8_t *rb) {
    static const struct { uint8_t a, b, ra, rb; } T[] = {
        { 0xD3, 0x98, 0xCF, 0x00 }, { 0xDB, 0x98, 0xD7, 0x00 }, { 0xD3, 0x99, 0xDF, 0x00 }, { 0xDB, 0x99, 0xE7, 0x00 },
        { 0xD3, 0xA0, 0xE7, 0x01 }, { 0xD3, 0xA1, 0xE7, 0x02 }, { 0xED, 0xA3, 0xE7, 0x03 }, { 0xED, 0x79, 0xE7, 0x04 }, { 0xED, 0x41, 0xE7, 0x05 },
        { 0xD3, 0xAA, 0xE7, 0x06 }, { 0xDB, 0xA2, 0xE7, 0x07 }, { 0xDB, 0xA9, 0xE7, 0x08 } };
    for (size_t i = 0; i < sizeof T / sizeof T[0]; i++) if (T[i].a == a && T[i].b == b) { *ra = T[i].ra; *rb = T[i].rb; return 1; }
    return 0;
}

static int build_tape(const char *snapf, const char *sitesf, const char *name, const char *outf, int patch) {
    static uint8_t s[57 + 65536 + 16384 + 65536];
    FILE *f = fopen(snapf, "rb"); if (!f) return 1; size_t n = fread(s, 1, sizeof s, f); fclose(f);
    if (n < sizeof s || memcmp(s, "MXSN", 4)) { fprintf(stderr, "스냅샷이 이상함\n"); return 1; }
    uint16_t R[12]; memcpy(R, s + 4, 24);
    int iff1 = s[30]; uint8_t *vdp = s + 33, *psg = s + 41, *ram = s + 57, *vram = s + 57 + 65536, *written = s + 57 + 65536 + 16384;
    unsigned af = R[0], bc = R[1], de = R[2], hl = R[3], ix = R[4], iy = R[5], af2 = R[6], bc2 = R[7], de2 = R[8], hl2 = R[9], sp = R[10], pc = R[11];
    /* ---- 포트 직접 접근 명령 → RST */
    if (patch && sitesf) {
        static uint8_t seen[65536]; int np = 0, ns = 0; unsigned near_[512]; int nn = 0;
        FILE *g = fopen(sitesf, "r"); char ln[256];
        while (g && fgets(ln, sizeof ln, g)) {
            unsigned at, port, cnt; char dir[8];
            if (sscanf(ln, " PC=%x port=%x %7s x%u", &at, &port, dir, &cnt) != 4) continue;
            if (at >= 0xC000 || at < 0x4000 || seen[at] || !port_ok((int)port)) continue;
            seen[at] = 1; uint8_t ra, rb;
            if (!patch_for(ram[at], ram[at + 1], &ra, &rb) || (ram[at] != 0xED && ram[at + 1] != port)) { fprintf(stderr, "경고: %04X 의 %02X %02X 는 바꿀 수 없음 (포트 %02X)\n", at, ram[at], ram[at + 1], port); continue; }
            ram[at] = ra; ram[at + 1] = rb; np++; if (nn < 512) near_[nn++] = at;
        }
        if (g) fclose(g);
        for (unsigned at = 0x4000; at < 0xC000 && nn; at++) {         /* 안 지나간 같은 모양 명령: 기록된 명령 0x300 바이트 안이면 같이 */
            if (!written[at] || seen[at]) continue; uint8_t ra, rb;
            if (!patch_for(ram[at], ram[at + 1], &ra, &rb)) continue;
            if (ram[at] != 0xED && !port_ok(ram[at + 1])) continue;
            int nearf = 0; for (int i = 0; i < nn; i++) { int d = (int)at - (int)near_[i]; if (d < 0) d = -d; if (d < 0x300) { nearf = 1; break; } }
            if (!nearf) continue;
            ram[at] = ra; ram[at + 1] = rb; ns++;
        }
        printf("포트 명령 %d 곳(+정적 %d 곳)을 RST 로 바꿈\n", np, ns);
    }
    /* ---- 올릴 RAM 조각 */
    static uint8_t cover[65536]; for (unsigned a = 0x4000; a < 65536; a++) cover[a] = written[a];
    for (unsigned a = 0xFD9A; a < 0xFFCA; a++) cover[a] = 1;
    struct { unsigned a, n; } ch[64]; int nch = 0;
    for (unsigned a = 0x4000; a < 65536;) {
        if (!cover[a]) { a++; continue; }
        unsigned b = a; while (b < 65536 && cover[b]) b++;
        while (a < b) { unsigned m = b - a > 4096 ? 4096 : b - a; if (nch >= 60) { fprintf(stderr, "RAM 조각이 너무 많음\n"); return 1; } ch[nch].a = a; ch[nch].n = m; nch++; a += m; }
    }
    for (int i = 0; i < nch; i++) if (ch[i].a < 0xD600 && ch[i].a + ch[i].n > 0xD000) { fprintf(stderr, "게임 RAM 이 shim 스테이징(D000~D5FF)과 겹침: %04X+%u (이 게임은 못 바꿈)\n", ch[i].a, ch[i].n); return 1; }
    /* ---- shim 에 상태표 */
    uint8_t shim[0x600]; memcpy(shim, SHIM, sizeof shim);
    uint16_t sr[10] = { (uint16_t)af2, (uint16_t)bc2, (uint16_t)de2, (uint16_t)hl2, (uint16_t)ix, (uint16_t)iy, (uint16_t)bc, (uint16_t)de, (uint16_t)hl, (uint16_t)af };
    memcpy(shim + SH_STREG, sr, 20); shim[SH_STSP] = (uint8_t)sp; shim[SH_STSP + 1] = (uint8_t)(sp >> 8); shim[SH_STPC] = (uint8_t)pc; shim[SH_STPC + 1] = (uint8_t)(pc >> 8);
    memcpy(shim + SH_STVDP, vdp, 8); memcpy(shim + SH_STPSG, psg, 14); shim[SH_EIPATCH] = iff1 ? 0xFB : 0x00;
    /* ---- 부트 코드 (헤더 0x4A, 번지 13E0) */
    uint8_t code[64]; size_t cl = 0; int npairs = 4 + nch;
    static const uint8_t c1[] = { 0xCD, 0x27, 0x00, 0xCD, 0x2A, 0x00 };
    memcpy(code + cl, c1, sizeof c1); cl += sizeof c1; code[cl++] = 0x06; code[cl++] = (uint8_t)npairs;
    static const uint8_t c2[] = { 0xC5, 0xCD, 0x27, 0x00, 0xCD, 0x2A, 0x00, 0xCD, 0x00, 0xD1, 0xC1, 0x10, 0xF3 };
    memcpy(code + cl, c2, sizeof c2); cl += sizeof c2;
    static const uint8_t c3[] = { 0xF3, 0x21, 0x00, 0xD0, 0x11, 0x00, 0x00, 0x01, 0x00, 0x06, 0xED, 0xB0, 0xC3 };
    memcpy(code + cl, c3, sizeof c3); cl += sizeof c3; code[cl++] = (uint8_t)SH_START2; code[cl++] = (uint8_t)(SH_START2 >> 8);
    static const uint8_t jp[] = { 0xC3, 0xD6, 0x13 };
    header_block(name, 3, 0x1462, code, cl, 0xFF); bits_block(jp, 3, 0);
    header_block("SHIM", 0x600, 0xD000, code, cl, 0xFF); bits_block(shim, 0x600, 0);
    for (int k = 0; k < 4; k++) { char nm[8]; sprintf(nm, "VRAM%d", k); header_block(nm, 0x1000, 0xD800, code, cl, k); bits_block(vram + k * 0x1000, 0x1000, 0); }
    for (int i = 0; i < nch; i++) { char nm[16]; sprintf(nm, "R%04X", ch[i].a); header_block(nm, ch[i].n, ch[i].a, code, cl, 0xFF); bits_block(ram + ch[i].a, ch[i].n, 0); }
    for (int i = 0; i < 2000; i++) pb(0);
    while (nbits % 8) pb(0);
    FILE *o = fopen(outf, "wb"); if (!o) { fprintf(stderr, "출력 파일을 못 만듦: %s\n", outf); return 1; }
    fwrite("SPC-1000.CASfmt\0", 1, 16, o);
    for (size_t k = 0; k < nbits; k += 8) { int v = 0; for (int j = 0; j < 8; j++) v = (v << 1) | bits[k + j]; fputc(v, o); }
    fclose(o);
    printf("RAM %u 바이트(%d 조각) + VRAM 16384 + shim 1536 → %s (%.0f KB)\n", ({ unsigned t = 0; for (int i = 0; i < nch; i++) t += ch[i].n; t; }), nch, outf, nbits / 8 / 1024.0);
    printf("복원: PC=%04X SP=%04X iff1=%d  VDP %02X %02X %02X %02X %02X %02X %02X %02X\n", pc, sp, iff1, vdp[0], vdp[1], vdp[2], vdp[3], vdp[4], vdp[5], vdp[6], vdp[7]);
    return 0;
}

static int count_bload(const char *path) {          /* .cas 안의 BLOAD 파일(D0 x10 머리) 수 */
    FILE *f = fopen(path, "rb"); if (!f) return -1;
    static uint8_t b[1 << 20]; size_t n = fread(b, 1, sizeof b, f); fclose(f); int c = 0;
    for (size_t i = 0; i + 18 <= n; i += 8) if (!memcmp(b + i, HDR, 8)) { int ok = 1; for (int k = 0; k < 10; k++) if (b[i + 8 + k] != 0xD0) ok = 0; c += ok; }
    return c;
}
static void putenv_s(const char *k, const char *v) { char b[64]; snprintf(b, sizeof b, "%s=%s", k, v ? v : ""); _putenv(b); }

int main(int argc, char **argv) {
    if (argc > 1 && !strcmp(argv[1], "--snap")) return msxsnap_main(argc - 1, argv + 1);
    const char *in = 0, *out = 0, *nm = 0; int frames = 1500, press = -1, patch = 1;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "-f") && i + 1 < argc) frames = atoi(argv[++i]);
        else if (!strcmp(argv[i], "-p") && i + 1 < argc) press = atoi(argv[++i]);
        else if (!strcmp(argv[i], "-n") && i + 1 < argc) nm = argv[++i];
        else if (!strcmp(argv[i], "-k")) patch = 0;
        else if (!in) in = argv[i]; else if (!out) out = argv[i];
    }
    if (!in) { fprintf(stderr, "사용: msx2spc 입력.cas [출력.cas] [-f 프레임(1500)] [-p 스페이스 프레임] [-n 이름] [-k]\n  MSX1 카세트(BLOAD) 게임을 SPC-1000 + VDP-UNIT 용 테이프로 바꿉니다.\n"); return 2; }
    char outb[1024], nameb[32], tmp[1024], snap[1100], sites1[1100], sites2[1100], cmd[4096], exe[1024];
    if (!out) { snprintf(outb, sizeof outb, "%s", in); char *dot = strrchr(outb, '.'); char *sl = strrchr(outb, '\\'); if (dot && (!sl || dot > sl)) *dot = 0; strcat(outb, "_spc.cas"); out = outb; }
    if (!nm) { const char *b = strrchr(in, '\\'); const char *b2 = strrchr(in, '/'); if (b2 > b) b = b2; b = b ? b + 1 : in; int k = 0; for (; *b && k < 8; b++) if ((*b >= 'A' && *b <= 'Z') || (*b >= 'a' && *b <= 'z') || (*b >= '0' && *b <= '9')) nameb[k++] = (char)((*b >= 'a' && *b <= 'z') ? *b - 32 : *b); nameb[k] = 0; if (!k) strcpy(nameb, "MSXGAME"); nm = nameb; }
    int nb = count_bload(in); if (nb < 1) { fprintf(stderr, "BLOAD 파일을 못 찾음 (MSX1 카세트 BLOAD 게임이 아님?): %s\n", in); return 1; }
    const char *two = nb >= 2 ? " B" : "";
    snprintf(tmp, sizeof tmp, "%s", getenv("TEMP") ? getenv("TEMP") : "."); snprintf(snap, sizeof snap, "%s\\msx2spc_a.snap", tmp); snprintf(sites1, sizeof sites1, "%s\\msx2spc_a.txt", tmp); snprintf(sites2, sizeof sites2, "%s\\msx2spc_b.txt", tmp);
    GetModuleFileNameA(NULL, exe, sizeof exe);
    printf("BLOAD 파일 %d 개%s. 게임을 %d 프레임 돌려 상태를 찍는 중...\n", nb, nb >= 2 ? " (둘째를 실행)" : "", frames);
    char fr[16]; snprintf(fr, sizeof fr, "%d", frames); char pr[16]; snprintf(pr, sizeof pr, "%d", press);
    putenv_s("RANDKEY", ""); putenv_s("PRESS", press >= 0 ? pr : "");
    snprintf(cmd, sizeof cmd, "\"\"%s\" --snap \"%s\" %s \"%s\"%s > \"%s\" 2>\"%s.err\"\"", exe, in, fr, snap, two, sites1, sites1);
    if (system(cmd) != 0) { fprintf(stderr, "상태를 못 찍음 — 게임이 안정되지 않음. -f 로 프레임을 늘리거나 -p 로 시작 키를 눌러 보세요.\n"); return 1; }
    int direct = 0;                                        /* 게임이 BIOS 없이 포트를 직접 쓰는가 */
    { FILE *g = fopen(sites1, "r"); char ln[256]; unsigned at, port, cnt; char d[8]; while (g && fgets(ln, sizeof ln, g)) if (sscanf(ln, " PC=%x port=%x %7s x%u", &at, &port, d, &cnt) == 4 && at >= 0x4000 && at < 0xC000 && port_ok((int)port)) direct++; if (g) fclose(g); }
    const char *use = sites1;
    if (direct && patch) {
        printf("게임이 포트를 직접 씀(%d 곳) — 무작위 키로 12000 프레임 더 돌려 명령을 더 모으는 중...\n", direct);
        putenv_s("PRESS", ""); putenv_s("RANDKEY", "300");
        snprintf(cmd, sizeof cmd, "\"\"%s\" --snap \"%s\" 12000 \"%s.b\"%s > \"%s\" 2>nul\"", exe, in, snap, two, sites2);
        system(cmd); putenv_s("RANDKEY", "");
        snprintf(cmd, sizeof cmd, "copy /b \"%s\"+\"%s\" \"%s.all\" >nul", sites1, sites2, sites1); system(cmd);
        char all[1200]; snprintf(all, sizeof all, "%s.all", sites1); strcpy(sites1, all); use = sites1;
    }
    int rc = build_tape(snap, patch ? use : NULL, nm, out, patch);
    remove(snap); remove(sites2);
    if (!rc) printf("완료: %s  (SPC-1000 에서 LOAD 로 읽기, VDP-UNIT 필요)\n", out);
    return rc;
}
