/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* fe_ov.inc - 메뉴 막대 없이 그 자리에 여는 팝업 메뉴 (파일 → 미디어, RCtrl+RShift+D). fe.c가 포함한다. */

static void pop_open(const Menu *m, uint32_t x, uint32_t y, int ralign)
{
    input_init(&in); mq_head = mq_tail = 0;
    snap_valid = 0;
    bar_visible = 0; depth = 0; dialog = 0; menu_under = 0; popup_act = -1; ui_ret_valid = 0;
    pop_mode = 1; pop_x = x; pop_y = y; pop_ralign = ralign;
    last_menu_key = P.ms();
    open_level(m);
    menu_dirty = 1;
}
static void pop_media(void)                                              /* RCtrl+RShift+D, 파일 → 미디어 */
{
    pop_open(&m_media_spc, 8 * S, bar_h(), 0);
}
