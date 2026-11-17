/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_vdptest.c - VDP-UNIT (TMS9928A 확장 카드) 시험 (docs/05_VDP-UNIT)
 *   확장 슬롯 포트 0xC800(VRAM)/0xC801(레지스터)로 그래픽 I 화면을 만들고 한 프레임 돌려
 *   (1) 그려진 점의 색, (2) 상태 레지스터 F 플래그(프레임마다 서고 읽으면 지워짐), (3) 비트 11 이 없으면 카드가 응답하지 않음을 확인한다.
 */
#include "../src/spc.h"
#include "../src/spcvdp.h"
#include <stdio.h>
#include <string.h>

static Spc s;
static VDP card;
static int fails;

#define CHECK(c, ...) do { if (!(c)) { fails++; printf("FAIL: " __VA_ARGS__); printf("\n"); } else printf("ok: " __VA_ARGS__), printf("\n"); } while (0)

static void out(uint16_t port, uint8_t v) { s.cpu.io_write(s.cpu.ctx, port, v); }
static uint8_t in(uint16_t port) { return s.cpu.io_read(s.cpu.ctx, port); }
static void reg(int r, uint8_t v) { out(0xC801, v); out(0xC801, (uint8_t)(0x80 | r)); }
static void vaddr(uint16_t a) { out(0xC801, (uint8_t)(a & 0xFF)); out(0xC801, (uint8_t)(0x40 | ((a >> 8) & 0x3F))); }


static void vfill(uint16_t a, uint8_t v, int n) { vaddr(a); for (int i = 0; i < n; i++) out(0xC800, v); }
static void frames(void) { spcm_run_frame(&s); spcm_run_frame(&s); }
#define PX(x, y) (card.fb[(y)][(x) * 2])                /* 256 폭 모드는 가로 2배 */

/* 모든 VRAM 과 레지스터를 깨끗이 */
static void clear_all(void)
{
    for (int r = 0; r < 8; r++) reg(r, 0);
    vfill(0x0000, 0, 0x4000);
}

static void test_graphics2(void)
{
    clear_all();
    reg(0, 0x02); reg(1, 0xC0); reg(2, 0x0E); reg(3, 0xFF); reg(4, 0x03); reg(7, 0x01);   /* 이름표 0x3800, 색표 0x2000, 무늬표 0x0000 (마스크 전부) */
    vaddr(0x0000); out(0xC800, 0xF0);                                  /* 첫 칸 위 줄 무늬: 왼쪽 4점 켬 */
    vaddr(0x2000); out(0xC800, 0x68);                                  /* 색: 앞 6(빨강) 뒤 8(밝은 빨강) */
    vaddr(0x0800); out(0xC800, 0xFF);                                  /* 가운데 3분의 1 의 글자 0 무늬 */
    vaddr(0x2800); out(0xC800, 0x4A);                                  /* 색: 앞 4 뒤 10 */
    vaddr(0x1000); out(0xC800, 0x0F);                                  /* 아래 3분의 1 의 글자 0: 오른쪽 4점 */
    vaddr(0x3000); out(0xC800, 0xB3);                                  /* 색 앞 11 뒤 3 */
    frames();
    CHECK(PX(0, 0) == 6 && PX(3, 0) == 6, "그래픽 II 위쪽 3분의 1: 켠 점 = 앞색 6 (실제 %d,%d)", PX(0, 0), PX(3, 0));
    CHECK(PX(4, 0) == 8 && PX(7, 0) == 8, "그래픽 II: 끈 점 = 뒷색 8 (실제 %d,%d)", PX(4, 0), PX(7, 0));
    CHECK(PX(0, 64) == 4 && PX(7, 64) == 4, "그래픽 II 가운데 3분의 1 은 따로 무늬·색 (실제 %d,%d)", PX(0, 64), PX(7, 64));
    CHECK(PX(0, 128) == 3 && PX(4, 128) == 11, "그래픽 II 아래 3분의 1 (실제 %d,%d)", PX(0, 128), PX(4, 128));
    CHECK(PX(8, 0) == 6 && PX(12, 0) == 8, "그래픽 II: 이름표가 같은 글자(0)면 옆 칸도 같은 무늬 (실제 %d,%d)", PX(8, 0), PX(12, 0));
}

static void test_graphics2_mask(void)
{
    /* 실제 TMS9918A: R#4 아래 2비트·R#3 아래 7비트는 3분의 1 번호에 걸리는 마스크 (BASIC 의 "반쪽 화면" 방식). R#4=0x00, R#3=0x00 면 세 부분이 같은 무늬표·색표를 씀 */
    clear_all();
    reg(0, 0x02); reg(1, 0xC0); reg(2, 0x0E); reg(3, 0x00); reg(4, 0x00); reg(7, 0x01);
    vaddr(0x0000); out(0xC800, 0xF0);
    vaddr(0x0000); out(0xC800, 0xF0);
    frames();
    CHECK(PX(0, 0) == PX(0, 64) && PX(0, 0) == PX(0, 128), "그래픽 II 마스크: 세 부분이 같은 표를 씀 (실제 %d,%d,%d)", PX(0, 0), PX(0, 64), PX(0, 128));
}

static void test_multicolor(void)
{
    clear_all();
    reg(0, 0x00); reg(1, 0xCA - 0x02); reg(2, 0x05); reg(4, 0x00); reg(7, 0x01);   /* R1 = 0xC8: M2(멀티컬러) */
    /* 이름표 0x1400: 칸 (0,0) = 글자 0. 무늬 0x0000: 글자 0 의 바이트 0 = 0x2F (왼쪽 4x4 = 2, 오른쪽 4x4 = 15), 바이트 1 = 0x7A */
    vaddr(0x0000); out(0xC800, 0x2F); out(0xC800, 0x7A);
    vaddr(0x1400); out(0xC800, 0x00);
    frames();
    CHECK(PX(0, 0) == 2 && PX(3, 3) == 2, "멀티컬러: 왼쪽 4x4 블록 = 2 (실제 %d,%d)", PX(0, 0), PX(3, 3));
    CHECK(PX(4, 0) == 15 && PX(7, 3) == 15, "멀티컬러: 오른쪽 4x4 블록 = 15 (실제 %d,%d)", PX(4, 0), PX(7, 3));
    CHECK(PX(0, 4) == 7 && PX(4, 7) == 10, "멀티컬러: 아래 4줄은 다음 바이트 (실제 %d,%d)", PX(0, 4), PX(4, 7));
}

static void sprite_setup(void)
{
    clear_all();
    reg(0, 0x00); reg(1, 0xC0); reg(2, 0x05); reg(3, 0x20); reg(4, 0x00); reg(5, 0x36); reg(6, 0x07); reg(7, 0x04);   /* 그래픽 I + 스프라이트(표 0x1B00, 무늬 0x3800) */
    vfill(0x3800, 0xFF, 8);                                            /* 스프라이트 무늬 0 = 꽉 찬 8x8 */
    vaddr(0x1B00); out(0xC800, 0xD0);                                  /* 목록 끝 */
}

static void test_sprites(void)
{
    sprite_setup();
    vaddr(0x1B00); out(0xC800, 39); out(0xC800, 100); out(0xC800, 0); out(0xC800, 9);   /* Y=39 → 화면 줄 40, X=100, 색 9 */
    out(0xC800, 0xD0);
    frames();
    CHECK(PX(100, 40) == 9 && PX(107, 47) == 9, "스프라이트: (100,40)~(107,47) = 색 9 (실제 %d,%d)", PX(100, 40), PX(107, 47));
    CHECK(PX(99, 40) == 4 && PX(108, 40) == 4 && PX(100, 39) == 4 && PX(100, 48) == 4, "스프라이트 가장자리 밖 = 바탕색 4 (실제 %d,%d,%d,%d)", PX(99, 40), PX(108, 40), PX(100, 39), PX(100, 48));

    /* 확대(R1 비트 0): 16x16 으로 */
    reg(1, 0xC1); frames();
    CHECK(PX(115, 55) == 9 && PX(116, 56) == 4, "확대 스프라이트 8x8 → 16x16 (실제 %d,%d)", PX(115, 55), PX(116, 56));
    /* 16x16 크기(R1 비트 1): 무늬 0~3 이 4분할 (0 = 왼쪽 위, 1 = 왼쪽 아래, 2 = 오른쪽 위, 3 = 오른쪽 아래) */
    vfill(0x3800, 0xFF, 32); reg(1, 0xC2); frames();
    CHECK(PX(100, 40) == 9 && PX(115, 55) == 9 && PX(116, 56) == 4, "16x16 스프라이트 (실제 %d,%d,%d)", PX(100, 40), PX(115, 55), PX(116, 56));
    /* 앞 칸(Early Clock, 색 비트 7): 왼쪽으로 32 점 */
    reg(1, 0xC0);
    vaddr(0x1B00); out(0xC800, 39); out(0xC800, 100); out(0xC800, 0); out(0xC800, 0x89); out(0xC800, 0xD0);
    frames();
    CHECK(PX(68, 40) == 9 && PX(100, 40) == 4, "Early Clock: 32 점 왼쪽 (실제 %d,%d)", PX(68, 40), PX(100, 40));
    /* 겹침 우선: 번호가 작은 스프라이트가 앞 */
    vaddr(0x1B00);
    out(0xC800, 39); out(0xC800, 100); out(0xC800, 0); out(0xC800, 5);
    out(0xC800, 39); out(0xC800, 104); out(0xC800, 0); out(0xC800, 6);
    out(0xC800, 0xD0);
    (void)in(0xC801); frames();
    CHECK(PX(104, 41) == 5 && PX(108, 41) == 6, "겹침: 번호 작은 스프라이트(5)가 앞, 뒤쪽(6)은 비어져 나온 곳만 (실제 %d,%d)", PX(104, 41), PX(108, 41));
    uint8_t st = in(0xC801);
    CHECK(st & 0x20, "충돌 플래그(상태 비트 5) 섬 (상태 %02X)", st);
    CHECK(!(in(0xC801) & 0x20), "상태를 읽으면 충돌 플래그 지워짐");
}

static void test_fifth(void)
{
    sprite_setup();
    vaddr(0x1B00);
    for (int i = 0; i < 5; i++) { out(0xC800, 79); out(0xC800, (uint8_t)(20 + i * 30)); out(0xC800, 0); out(0xC800, (uint8_t)(2 + i)); }
    out(0xC800, 0xD0);
    (void)in(0xC801); frames();
    uint8_t st = in(0xC801);
    CHECK((st & 0x40) && (st & 0x1F) == 4, "5번째 스프라이트: 상태 비트 6 + 번호 4 (상태 %02X)", st);
    CHECK(PX(20 + 4 * 30, 80) == 4, "한 줄 5개째 스프라이트는 그려지지 않음 (실제 %d)", PX(20 + 4 * 30, 80));
    CHECK(PX(20, 80) == 2 && PX(20 + 3 * 30, 80) == 5, "앞 4개는 그려짐 (실제 %d,%d)", PX(20, 80), PX(20 + 3 * 30, 80));
}

int main(void)
{
    static uint8_t rom[32768];
    spcm_init(&s, SPC_MODEL_1000);
    spcm_load_rom(&s, rom, sizeof rom);            /* 전부 NOP: CPU 는 그냥 돌기만 함 */
    spcvdp_attach(&s, &card);
    spcm_reset(&s);
    spcvdp_reset(&card);

    /* 그래픽 I: 이름표 0x1400, 색표 0x0800, 무늬표 0x0000, 바탕색 4 (파랑) */
    reg(0, 0x00); reg(1, 0xC0); reg(2, 0x05); reg(3, 0x20); reg(4, 0x00); reg(7, 0x04);
    vaddr(0x0008); for (int i = 0; i < 8; i++) out(0xC800, 0xFF);          /* 글자 1 = 꽉 찬 사각 */
    vaddr(0x0800); out(0xC800, 0xF4);                                      /* 글자 0~7: 앞 15(흰) 뒤 4(파랑) */
    vaddr(0x1400); out(0xC800, 0x01);                                      /* 왼쪽 위 칸 = 글자 1 */

    spcm_run_frame(&s);
    spcm_run_frame(&s);

    CHECK(card.fb[0][0] == 15 || card.fb[0][1] == 15, "왼쪽 위 점 = 흰색(15) (실제 %d,%d)", card.fb[0][0], card.fb[0][1]);
    CHECK(card.fb[0][32] == 4, "다른 칸 = 바탕색 파랑(4) (실제 %d)", card.fb[0][32]);
    CHECK(card.fb[100][300] == 4, "빈 곳 = 바탕색(4) (실제 %d)", card.fb[100][300]);

    uint8_t st1 = in(0xC801), st2 = in(0xC801);
    spcm_run_frame(&s);
    uint8_t st3 = in(0xC801);
    CHECK((st1 | st3) & 0x80 && !(st2 & 0x80), "F 플래그: 서 있다가 읽으면 지워지고 프레임마다 다시 섬 (%02X %02X %02X)", st1, st2, st3);

    /* VRAM 읽기: 주소 설정(읽기) 후 데이터 포트 */
    vaddr(0x0000); out(0xC801, 0x08); out(0xC801, 0x00);                   /* 읽기 주소 0x0008 */
    CHECK(in(0xC800) == 0xFF, "VRAM 읽기 0x0008 = FF");

    /* 비트 11 이 없으면 카드는 응답하지 않음 (FDD 쪽으로 감, 카드 없음 = FF) */
    CHECK(in(0xC001) == 0xFF && in(0xC000) == 0xFF, "비트 11 없는 0xC000/0xC001 = 열린 버스(FF)");

    test_graphics2();
    test_graphics2_mask();
    test_multicolor();
    test_sprites();
    test_fifth();

    printf(fails ? "FAIL (%d)\n" : "PASS\n", fails);
    return fails ? 1 : 0;
}
