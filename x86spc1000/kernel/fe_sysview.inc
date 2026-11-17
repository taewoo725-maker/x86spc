/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* fe_sysview.inc - 시스템 보기 창 (dialog 21): 성능 (CPU·메모리·화면 등) 만 보여 준다.
 * 보기만 하는 창이다. 값은 fe_sysperf.inc 가 읽는다. */

static void draw_sysview(void)
{
    UiRect o;
    char chip[48]; chip[0] = 0; num_append(chip, sizeof chip, D.w, 0, ' '); str_append(chip, sizeof chip, "x"); num_append(chip, sizeof chip, D.h, 0, ' ');
    UiRect b0 = ui_full_card("시스템 보기", "성능", chip, &o);
    uint32_t ptop = b0.y + 12 * S, pbot = dlg_cmd_y() - 8 * S;
    if (P.sys_sample && sp_have) draw_sysperf(b0.x, b0.w, ptop, pbot);
    else text_clip(b0.x + 24 * S, ptop, "이 환경에서는 성능 수치를 읽을 수 없습니다", C_MUTED, 0xFF, b0.w - 48 * S);
    ui_cmdbar(o.x + S, dlg_cmd_y(), o.w - 2 * S, "↑/↓ 항목   Esc 닫기");
}
static void sysview_open(void)
{
    open_dialog(21);
    sv_tab = 0; sv_perf_sel = 0; sp_reset(); sysperf_tick(P.ms());      /* 처음 값만 읽어 둠 */
}
static void sysview_key(int key)
{
    if (key == 0x01) { dialog_back(); return; }
    if (key == 0xC8 && sv_perf_sel > 0) { sv_perf_sel--; menu_dirty = 1; }
    else if (key == 0xD0 && sv_perf_sel < 2) { sv_perf_sel++; menu_dirty = 1; }
}
