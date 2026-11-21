/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* fe_sysview.inc - 시스템 보기 창 (dialog 21): 탭 0 = 성능 (CPU·메모리·화면 등), 탭 1 = X1 장치 상태 (ROM·EMM 등, X1·X1 turbo 만).
 * 보기만 하는 창이다. 성능 값은 fe_sysperf.inc 가 읽고, X1 장치 값은 x1b_status() 가 준다. */

/* X1 장치 상태: 줄 = 이름 (왼쪽) + 값 (오른쪽, 상태색). 머리글 = C_ACC */
static uint32_t xd_y;
static void xd_head(uint32_t x, uint32_t w, const char *t)
{
    xd_y += 6 * S;
    text_clip(x, xd_y, t, C_ACC, 0xFF, w);
    xd_y += LH + 4 * S;
}
static void xd_row(uint32_t x, uint32_t w, uint32_t vx, const char *label, const char *value, uint8_t vc)
{
    text_clip(x + 12 * S, xd_y, label, C_MUTED, 0xFF, vx - x - 20 * S);
    text_clip(vx, xd_y, value, vc, 0xFF, x + w - vx);
    xd_y += LH + 2 * S;
}
static void draw_x1dev(uint32_t bx, uint32_t bw, uint32_t top, uint32_t bottom)
{
    X1Status s; x1b_status(&s);
    uint32_t pad = 14 * S, X = bx + pad, W = bw - 2 * pad, VX = X + W * 36 / 100;
    char v[96];
    (void)bottom;
    xd_y = top;
    if (!s.on) { text_clip(X, xd_y, "X1 기종이 아닙니다", C_MUTED, 0xFF, W); return; }

    xd_head(X, W, "ROM 슬롯 (machines 폴더의 파일)");
    copy_str(v, sizeof v, s.ipl_kb ? (s.ipl_kb == 32 ? "올라옴 - 32 KB (turbo IPL)" : "올라옴 - 4 KB (X1 IPL)") : "없음");
    xd_row(X, W, VX, s.turbo ? "TURBO ROM (ipl.rom)" : "X1 ROM (ipl.rom)", v, s.ipl_kb ? C_OK : C_BAD);
    if (s.turbo && s.ipl_kb == 4) xd_row(X, W, VX, "", "turbo 전용 게임에는 32 KB IPL 이 필요합니다", C_WARN);
    xd_row(X, W, VX, "ANK 8x8 (ank8.rom)", s.ank8 ? "올라옴" : "없음 - 글자가 비어 보입니다", s.ank8 ? C_OK : C_BAD);
    xd_row(X, W, VX, "ANK 8x16 (ank16.rom)", s.ank16 ? "올라옴" : "없음 - 400줄 글자는 8x8 를 두 배로 씁니다", s.ank16 ? C_OK : C_WARN);
    if (s.turbo) {
        v[0] = 0; num_append(v, sizeof v, (uint32_t)s.kanji, 0, ' '); str_append(v, sizeof v, " / 4 (kanji1~4.rom)");
        xd_row(X, W, VX, "KNJ 16x16 한자 ROM", v, s.kanji == 4 ? C_OK : s.kanji ? C_WARN : C_MUTED);
    } else xd_row(X, W, VX, "KNJ 16x16 한자 ROM", "X1 turbo 전용", C_FAINT);

    xd_head(X, W, "메모리");
    xd_row(X, W, VX, "0000h ~ 7FFFh", s.rom_at_0000 ? "IPL ROM" : "RAM", C_TEXT);
    if (s.turbo) {
        v[0] = 0; num_append(v, sizeof v, (uint32_t)s.ex_kb, 0, ' '); str_append(v, sizeof v, " KB (뱅크 1~"); num_append(v, sizeof v, (uint32_t)s.ex_banks, 0, ' '); str_append(v, sizeof v, " x 64 KB)");
        xd_row(X, W, VX, "EMM 확장 RAM", v, C_OK);
        if (s.ex_bank_on) { v[0] = 0; str_append(v, sizeof v, "뱅크 "); num_append(v, sizeof v, (uint32_t)s.ex_bank, 0, ' '); str_append(v, sizeof v, " 사용 중 (0000h~7FFFh)"); }
        else copy_str(v, sizeof v, "선택 안 함 (기본 RAM)");
        xd_row(X, W, VX, "EMM 뱅크 (I/O 0B00h)", v, s.ex_bank_on ? C_ACC : C_MUTED);
    } else xd_row(X, W, VX, "EMM 확장 RAM", "X1 turbo 전용", C_FAINT);

    xd_head(X, W, "화면·부팅");
    v[0] = 0; num_append(v, sizeof v, (uint32_t)s.cols, 0, ' '); str_append(v, sizeof v, "열 x "); num_append(v, sizeof v, (uint32_t)s.lines, 0, ' '); str_append(v, sizeof v, "줄 (CRTC)");
    xd_row(X, W, VX, "표시", v, C_TEXT);
    if (s.turbo) {
        xd_row(X, W, VX, "PCG 갱신", s.fast_pcg ? "고속 (HBLANK 중에도)" : "표준 (VBLANK 중에만)", C_TEXT);
        /* 값 0·1·7 만 코드·MAME 로 확인된 것 (0 = 5" 2D, 1 = 2DD, 7 = SASI 하드디스크). 나머지 번호는 장치 이름을 확인 못 함 */
        static const char *const boot[8] = { "5\"·3\" 2D", "2DD", 0, 0, 0, 0, 0, "SASI 하드디스크" };
        int bn = (s.dip >> 1) & 7;
        v[0] = 0;
        if (boot[bn]) str_append(v, sizeof v, boot[bn]);
        else { str_append(v, sizeof v, "장치 번호 "); num_append(v, sizeof v, (uint32_t)bn, 0, ' '); str_append(v, sizeof v, " (이름 미확인)"); }
        str_append(v, sizeof v, "  (DIP 1FF0h = ");
        { static const char hx[] = "0123456789ABCDEF"; char h[3] = { hx[(s.dip >> 4) & 15], hx[s.dip & 15], 0 }; str_append(v, sizeof v, h); }
        str_append(v, sizeof v, "h)");
        xd_row(X, W, VX, "자동 부팅 장치", v, C_TEXT);
        v[0] = 0; for (int i = 0; i < 4; i++) { if (i) str_append(v, sizeof v, "  "); str_append(v, sizeof v, "HD"); num_append(v, sizeof v, (uint32_t)i, 0, ' '); str_append(v, sizeof v, s.hd[i] ? " 있음" : " -"); }
        xd_row(X, W, VX, "SASI 하드디스크", v, C_TEXT);
    }
}

static void draw_sysview(void)
{
    UiRect o;
    char chip[48]; chip[0] = 0; num_append(chip, sizeof chip, D.w, 0, ' '); str_append(chip, sizeof chip, "x"); num_append(chip, sizeof chip, D.h, 0, ' ');
    int x1 = M && M->spc_on == 3;
    if (!x1) sv_tab = 0;
    UiRect b0 = ui_full_card("시스템 보기", sv_tab == 1 ? "X1 장치 상태 (ROM · EMM)" : "성능", chip, &o);
    uint32_t ptop = b0.y + 12 * S, pbot = dlg_cmd_y() - 8 * S;
    if (sv_tab == 1) draw_x1dev(b0.x, b0.w, ptop, pbot);
    else if (P.sys_sample && sp_have) draw_sysperf(b0.x, b0.w, ptop, pbot);
    else text_clip(b0.x + 24 * S, ptop, "이 환경에서는 성능 수치를 읽을 수 없습니다", C_MUTED, 0xFF, b0.w - 48 * S);
    ui_cmdbar(o.x + S, dlg_cmd_y(), o.w - 2 * S, x1 ? "↑/↓ 항목   ←/→ 성능 · X1 장치   Esc 닫기" : "↑/↓ 항목   Esc 닫기");
}
static void sysview_open(void)
{
    open_dialog(21);
    sv_tab = 0; sv_perf_sel = 0; sp_reset(); sysperf_tick(P.ms());      /* 처음 값만 읽어 둠 */
}
static void sysview_open_x1(void)
{
    sysview_open();
    if (M && M->spc_on == 3) sv_tab = 1;
}
static void sysview_key(int key)
{
    if (key == 0x01) { dialog_back(); return; }
    if ((key == 0xCB || key == 0xCD || key == 0x0F) && M && M->spc_on == 3) { sv_tab ^= 1; menu_dirty = 1; return; }   /* ←/→/Tab: 성능 ↔ X1 장치 */
    if (sv_tab == 1) return;
    if (key == 0xC8 && sv_perf_sel > 0) { sv_perf_sel--; menu_dirty = 1; }
    else if (key == 0xD0 && sv_perf_sel < 2) { sv_perf_sel++; menu_dirty = 1; }
}
