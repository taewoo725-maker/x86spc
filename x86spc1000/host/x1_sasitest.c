/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1_sasitest.c - X1 turbo SASI 하드디스크 시험: I/O 포트(0FD0~0FD3)로 폴링 드라이버(LD-hdd sasi_poll.asm)와 같은 순서를 흉내 내어
 * 선택 → 명령 → 데이터 → 상태 → 메시지 단계, WRITE6/READ6, 요청 센스, 범위 밖 주소, 길이 0 = 256 섹터, 없는 드라이브, VHD 꼬리를 확인한다.
 */
#include "../src/x1.h"
#include <stdio.h>
#include <string.h>
#include <stdlib.h>

static X1 x;
static int fails;
#define CHECK(c, msg) do { if (!(c)) { printf("FAIL: %s\n", msg); fails++; } } while (0)
static uint8_t in(uint16_t p) { return x.cpu.io_read(&x, p); }
static void out(uint16_t p, uint8_t v) { x.cpu.io_write(&x, p, v); }
static int open_bus(int id_mask)                            /* 선택 → BSY → 선택 해제 → 명령 단계(0B) */
{
    out(0x0FD3, (uint8_t)id_mask);
    if ((in(0x0FD1) & 0x1F) != 0x02) return 0;
    out(0x0FD1, 0);
    return (in(0x0FD1) & 0x1F) == 0x0B;
}
static int cmd6(int op, int lun, uint32_t lba, int nb)
{
    uint8_t c[6] = { (uint8_t)op, (uint8_t)((lun << 5) | ((lba >> 16) & 0x1F)), (uint8_t)(lba >> 8), (uint8_t)lba, (uint8_t)nb, 0 };
    for (int i = 0; i < 6; i++) { if (!(in(0x0FD1) & 1)) return 0; out(0x0FD0, c[i]); }
    return 1;
}
static int close_bus(int *st)                               /* 상태·메시지 읽기 → 버스 비움 */
{
    if ((in(0x0FD1) & 0x1F) != 0x0F) return 0;
    *st = in(0x0FD0);
    if ((in(0x0FD1) & 0x1F) != 0x1F) return 0;
    if (in(0x0FD0) != 0) return 0;
    return (in(0x0FD1) & 0x1F) == 0x00;
}

int main(void)
{
    enum { SECS = 4096 };
    static uint8_t img[SECS * 256 + 512];
    x1_init(&x, X1_MODEL_TURBO);
    memcpy(img + SECS * 256, "conectix", 8);                   /* 고정 VHD 꼬리 */
    CHECK(x1_hd_insert(&x, 0, img, sizeof img), "이미지 꽂기");
    CHECK(x.hd_secs[0] == SECS, "VHD 꼬리 512바이트를 뺀 섹터 수");

    CHECK(open_bus(0x01), "ID0 선택·명령 단계");
    CHECK(cmd6(0x0A, 0, 5, 2), "WRITE6 명령");
    CHECK((in(0x0FD1) & 0x1F) == 0x03, "데이터 출력 단계 상태 0x03");
    for (int i = 0; i < 512; i++) out(0x0FD0, (uint8_t)(i * 7 + 3));
    int st = 99; CHECK(close_bus(&st) && st == 0, "WRITE6 끝 상태 0");
    CHECK(memcmp(img + 5 * 256, "\x03\x0A\x11", 3) == 0 && img[5 * 256 + 511] == (uint8_t)(511 * 7 + 3), "쓴 내용이 이미지에 들어감");

    CHECK(open_bus(0x01), "다시 선택");
    CHECK(cmd6(0x08, 0, 5, 2), "READ6 명령");
    CHECK((in(0x0FD1) & 0x1F) == 0x07, "데이터 입력 단계 상태 0x07");
    int ok = 1; for (int i = 0; i < 512; i++) if (in(0x0FD0) != (uint8_t)(i * 7 + 3)) ok = 0;
    CHECK(ok, "읽은 내용이 쓴 것과 같음");
    CHECK(close_bus(&st) && st == 0, "READ6 끝 상태 0");

    CHECK(open_bus(0x01) && cmd6(0x08, 0, SECS - 1, 2), "범위 밖 READ6 명령");
    CHECK((in(0x0FD1) & 0x1F) == 0x0F, "범위 밖이면 바로 상태 단계");
    CHECK(close_bus(&st) && st == 0x02, "확인 필요(0x02)");
    CHECK(open_bus(0x01) && cmd6(0x03, 0, 0, 4), "요청 센스 명령");
    uint8_t sense[4]; for (int i = 0; i < 4; i++) sense[i] = in(0x0FD0);
    CHECK(sense[0] == 0x21 && sense[2] == (uint8_t)((SECS - 1) >> 8) && sense[3] == (uint8_t)(SECS - 1), "센스 코드 0x21 + 마지막 섹터 번호");
    CHECK(close_bus(&st) && st == 0, "센스 끝");

    CHECK(open_bus(0x01) && cmd6(0x08, 0, 0, 0), "길이 0 READ6");
    int n = 0; while ((in(0x0FD1) & 0x1F) == 0x07 && n < 70000) { in(0x0FD0); n++; }
    CHECK(n == 256 * 256 && close_bus(&st), "길이 0 = 256 섹터 (65536 바이트)");

    CHECK(open_bus(0x01) && cmd6(0x00, 0, 0, 0) && close_bus(&st) && st == 0, "TEST UNIT READY 성공");
    CHECK(open_bus(0x01) && cmd6(0x00, 1, 0, 0) && close_bus(&st) && st == 0x02, "없는 LUN1 은 준비 안 됨(0x02)");
    out(0x0FD3, 0x02);
    CHECK((in(0x0FD1) & 0x1F) == 0x00, "없는 ID1 은 BSY 가 안 섬(시간 초과)");
    out(0x0FD2, 0);
    CHECK((in(0x0FD1) & 0x1F) == 0x00, "버스 리셋");

    if (!fails) puts("PASS: X1 SASI 하드디스크");
    return fails ? 1 : 0;
}
