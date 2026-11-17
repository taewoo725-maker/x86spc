/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * sttest.c - 상태 저장 시험 (src/spcstate.c, SPC-1000 판): 저장 → 기계를 바꿔 놓고 → 불러오기 → 같은 상태로 돌아오는지,
 * 모르는 덩이·빠진 덩이·판이 다른 덩이를 안전하게 다루는지, 필드 표가 구조체 안에 들어 있는지.
 */
#include "../src/spcstate.h"
#include "../src/spcbridge.h"
#include "../host/spc_host.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int fails, checks;
#define CHECK(c, ...) do { checks++; if (!(c)) { fails++; printf("FAIL: " __VA_ARGS__); printf("\n"); } } while (0)

static SpcFront m;
static uint8_t buf[4u << 20], buf2[4u << 20];

static void frames(int n) { for (int i = 0; i < n; i++) spc_run_frame(&m); }

int main(void)
{
    char err[160];
    if (spc_host_init(&m, "machines/SPC-1000", err, sizeof err)) { printf("init: %s\n", err); return 1; }
    spc_reset(&m);
    frames(30);

    /* 필드 표 */
    for (int i = 0; i < spc_st_ncore; i++)
        CHECK(spc_st_core[i].off + spc_st_core[i].size <= sizeof(SpcFront), "core field %s inside MSX", spc_st_core[i].name);
    for (int i = 0; i < spc_st_ndevs; i++)
        CHECK(spc_st_devs[i].off + spc_st_devs[i].size <= sizeof(SpcFront), "dev %.4s inside MSX", spc_st_devs[i].tag);

    /* 저장 → 검사 */
    uint32_t n = spc_st_save(&m, buf, sizeof buf);
    CHECK(n > 0, "save");
    CHECK(spc_st_check(buf, n) == 0, "check");
    const void *sp; uint32_t sn;
    CHECK(spcbridge_st_get(&m, 0, &sp, &sn) && sn > 65536, "SPCM chunk available");
    static uint8_t snap[1u << 20];
    memcpy(snap, sp, sn);
    uint64_t fr = m.frame;

    /* 기계를 바꿔 놓고 불러오기 */
    spc_reset(&m);
    frames(80);
    char sk[96];
    CHECK(spc_st_load(&m, buf, n, sk, sizeof sk) == 0 && !sk[0], "load (skipped '%s')", sk);
    spcbridge_st_get(&m, 0, &sp, &sn);
    CHECK(!memcmp(snap, sp, sn), "SPCM identical after load");
    CHECK(m.frame == fr, "frame counter restored");
    CHECK(m.cpu.io_read != 0 && m.cpu.mem_read != 0, "Z80 callbacks kept");
    frames(5);                                              /* 불러온 뒤에도 돈다 */

    /* 모르는 덩이는 건너뜀 */
    uint32_t k = st_put(buf2, sizeof buf2, "ZZZZ", 1, "hello", 5);
    memcpy(buf2 + k, buf, n);
    CHECK(spc_st_load(&m, buf2, k + n, sk, sizeof sk) == 0 && !sk[0], "unknown chunk ignored (skipped '%s')", sk);

    /* 판이 다른 SPCM 은 그 덩이만 건너뜀 (켠 상태 그대로) */
    memcpy(buf2, buf, n);
    { uint32_t v, s2; const uint8_t *p = st_find(buf2, n, "SPCM", &v, &s2); uint32_t bad = v ^ 1u; memcpy((uint8_t *)p - 8, &bad, 4); }
    CHECK(spc_st_load(&m, buf2, n, sk, sizeof sk) == 0 && !strcmp(sk, "SPCM"), "SPCM version mismatch skipped ('%s')", sk);

    /* 빠진 PSG0 덩이 */
    { uint32_t v, s2; const uint8_t *p = st_find(buf, n, "PSG0", &v, &s2);
      memcpy(buf2, buf, n); memcpy((uint8_t *)buf2 + ((const uint8_t *)p - buf) - 12, "PSGX", 4); }
    CHECK(spc_st_load(&m, buf2, n, sk, sizeof sk) == 0 && !strcmp(sk, "PSG0"), "missing PSG0 skipped ('%s')", sk);

    /* 깨진 파일 */
    CHECK(spc_st_check(buf, 8) != 0, "truncated rejected");
    memcpy(buf2, buf, n); memcpy(buf2, "XXXX", 4);
    CHECK(spc_st_check(buf2, n) != 0, "COR2 missing rejected");

    /* VDP-UNIT 꽂기/빼기 (화면 창 스위치): 프로필에 있는 카드를 빼면 상태 덩이도 화면도 본체로 돌아가고, 다시 꽂으면 새 카드 */
    {
        extern void spcbridge_card_demo(void);
        CHECK(!spcbridge_vdp_exists(), "host harness starts without a card");
        spcbridge_vdp_setup(&m);                                /* 프로필의 VdpUnit= 이 하는 일 (호스트 시험 틀은 카드를 안 붙임) */
        spc_reset(&m);
        CHECK(spcbridge_vdp_exists() && spcbridge_vdp_present(&m), "VDP-UNIT present from profile");
        CHECK(spcbridge_st_get(&m, 2, &sp, &sn) && sn > 0, "SPCV chunk while plugged");
        spcbridge_card_demo();                                  /* 카드에 화면을 만들고 */
        frames(2);
        CHECK(spcbridge_card_shown(), "card screen shown while plugged");
        spcbridge_vdp_user(0);
        CHECK(!spcbridge_vdp_present(&m) && spcbridge_vdp_exists(), "unplugged (still exists in profile)");
        CHECK(!spcbridge_st_get(&m, 2, &sp, &sn), "no SPCV chunk when unplugged");
        frames(2);
        CHECK(!spcbridge_card_shown(), "screen back to MC6847 when unplugged");
        uint32_t n2 = spc_st_save(&m, buf, sizeof buf);          /* 뺀 채로 저장해도 불러와도 멀쩡 */
        CHECK(n2 > 0 && spc_st_check(buf, n2) == 0 && spc_st_load(&m, buf, n2, sk, sizeof sk) == 0, "save/load while unplugged (skipped '%s')", sk);
        frames(3);
        spcbridge_vdp_user(1);
        CHECK(spcbridge_vdp_present(&m) && spcbridge_st_get(&m, 2, &sp, &sn), "replugged");
        frames(3);
        CHECK(!spcbridge_card_shown(), "fresh card is blank (no screen until the program turns it on)");
    }

    /* SPC-1500 다리: ROM 이 있으면 켜서 돌리고, 상태 저장 → 바꿔 놓고 → 불러오기 동일, SPC-1000 으로 되돌아와도 멀쩡 (ROM 없으면 건너뜀) */
    {
        static uint8_t ipl[32768], bas[32768], fnt[32768];
        FILE *f0 = fopen("machines/SPC-1500/ipl.rom", "rb"), *f1 = fopen("machines/SPC-1500/basic.rom", "rb");
        int have = f0 && f1 && fread(ipl, 1, sizeof ipl, f0) == sizeof ipl && fread(bas, 1, sizeof bas, f1) == sizeof bas;
        if (f0) fclose(f0);
        if (f1) fclose(f1);
        const char *fn[4] = { "ss150fnt.bin", "ss151fnt.bin", "ss152fnt.bin", "ss153fnt.bin" };
        for (int i = 0; have && i < 4; i++) {
            char p[96]; snprintf(p, sizeof p, "machines/SPC-1500/%s", fn[i]);
            FILE *ff = fopen(p, "rb");
            if (!ff || fread(fnt + 0x2000 * i, 1, 0x2000, ff) != 0x2000) have = 0;
            if (ff) fclose(ff);
        }
        if (!have) printf("SKIP: SPC-1500 bridge test (ROM 없음)\n");
        else {
            extern int s15b_setup(SpcFront *, const uint8_t *, const uint8_t *, const uint8_t *);
            extern void s15b_row(int, uint32_t *);
            extern uint32_t s15b_st_ver(void);
            memset(&m, 0, sizeof m);
            CHECK(s15b_setup(&m, ipl, bas, fnt) && m.spc_on == 2, "SPC-1500 bridge setup");
            spc_reset(&m);
            frames(300);
            const void *sp15; uint32_t sn15;
            CHECK(spcbridge_st_get(&m, 0, &sp15, &sn15) && sn15 > 100000 && sn15 < 500000, "SPC-1500 state chunk size %u (ROM excluded)", sn15);
            CHECK(spcbridge_st_ver(0) == s15b_st_ver(), "SPC-1500 state version is its own");
            CHECK(!spcbridge_st_get(&m, 1, &sp15, &sn15) && !spcbridge_st_get(&m, 2, &sp15, &sn15), "SPC-1500 without DiskCard has no disk/VDP chunks");
            uint32_t n15 = spc_st_save(&m, buf, sizeof buf);
            CHECK(n15 > 0 && spc_st_check(buf, n15) == 0, "SPC-1500 save");
            spcbridge_st_get(&m, 0, &sp15, &sn15);
            static uint8_t snap15[400000];
            memcpy(snap15, sp15, sn15);
            uint32_t row[640], row2[640];
            s15b_row(100, row);
            frames(400);                                        /* 메뉴에서 다른 상태로 */
            CHECK(spc_st_load(&m, buf, n15, sk, sizeof sk) == 0 && !sk[0], "SPC-1500 load (skipped '%s')", sk);
            spcbridge_st_get(&m, 0, &sp15, &sn15);
            CHECK(!memcmp(snap15, sp15, sn15), "SPC-1500 state identical after load");
            s15b_row(100, row2);
            CHECK(!memcmp(row, row2, sizeof row), "SPC-1500 screen row identical after load");
            frames(5);
            /* 디스크 카드(SD-1500A): 붙이면 상태 덩이 1 이 생기고, 저장 → 불러오기 멀쩡 */
            {
                extern void s15b_fdd_setup(void);
                static uint8_t dk[327680];
                memset(dk, 0xE5, sizeof dk);
                s15b_fdd_setup();
                CHECK(spcbridge_fdd_present(&m), "SD-1500A present after DiskCard");
                CHECK(spcbridge_disk_insert(&m, 0, dk, sizeof dk, 0), "SD-1500A disk insert");
                const void *sf; uint32_t sfn;
                CHECK(spcbridge_st_get(&m, 1, &sf, &sfn) && sfn > 1000, "SD-1500A state chunk (%u)", sfn);
                uint32_t nd = spc_st_save(&m, buf, sizeof buf);
                frames(10);
                CHECK(nd > 0 && spc_st_check(buf, nd) == 0 && spc_st_load(&m, buf, nd, sk, sizeof sk) == 0 && !sk[0], "SD-1500A save/load (skipped '%s')", sk);
                frames(3);
                spcbridge_disk_eject(&m, 0);
            }
            /* 카세트: 테이프를 꽂고 모터를 켜면 위치가 앞으로 가고, 그 상태를 저장 → 되감고 불러오면 위치가 돌아옴 */
            {
                static uint8_t tp[2000];
                memcpy(tp, "SPC-1000.CASfmt", 15); memset(tp + 16, 0xAA, sizeof tp - 16);
                m.tape = tp; m.tape_size = sizeof tp; m.tape_cap = sizeof tp;
                spcbridge_tape_insert(&m);
                CHECK(m.tape_pos == 0, "SPC-1500 tape inserted at start");
                extern void s15b_motor_for_test(int);
                s15b_motor_for_test(1);
                frames(30);
                uint32_t p1 = m.tape_pos;
                CHECK(p1 > 16, "SPC-1500 tape advances with motor on (pos %u)", p1);
                uint32_t nt = spc_st_save(&m, buf, sizeof buf);
                frames(30);
                CHECK(m.tape_pos > p1, "SPC-1500 tape keeps advancing");
                CHECK(spc_st_load(&m, buf, nt, sk, sizeof sk) == 0 && !sk[0] && m.tape_pos == p1, "SPC-1500 tape position restored by state load (%u vs %u)", m.tape_pos, p1);
                s15b_motor_for_test(0);
                m.tape = 0; m.tape_size = 0;
                frames(2);
            }
            /* 다시 SPC-1000 으로: 1500 상태는 건너뛰고(판 지문이 다름) 1000 은 정상 */
            CHECK(spc_host_init(&m, "machines/SPC-1000", err, sizeof err) == 0 && m.spc_on == 1, "back to SPC-1000");
            spc_reset(&m);
            frames(60);
            CHECK(spc_st_load(&m, buf, n15, sk, sizeof sk) == 0 && !strcmp(sk, "SPCM"), "SPC-1500 state skipped on SPC-1000 ('%s')", sk);
            frames(5);
        }
    }

    printf("sttest: %d/%d passed\n", checks - fails, checks);
    return fails ? 1 : 0;
}
