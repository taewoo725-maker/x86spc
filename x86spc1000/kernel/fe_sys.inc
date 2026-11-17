/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* fe_sys.inc - 3.0.2 도움말 → 시스템 → 이미지 만들기 (대화 창 11), 도움말 (대화 창 12).
 * fe.c 안에 포함되어 그 정적 함수·변수를 쓴다. 이미지 형식은 dskimg.c, 도움말 본문은 help.h */

/* ================================================================== */
/* 도움말                                                               */
/* ================================================================== */
static int help_sel, help_scroll, help_total;
static const StrId help_topic[HELP_TOPICS] = { S_HT_START, S_HT_KEYS, S_HT_MOUSE, S_HT_ROM, S_HT_MEDIA, S_HT_IMAGE, S_HT_MACHINE,
                                               S_HT_STATE, S_HT_AV, S_HT_JOY, S_HT_USB, S_HT_SHORTCUTS, S_HT_TROUBLE };
static char help_sc[12288];                             /* 단축키 주제 본문 (열 때 지금 단축키 표로 만듦) */

static void help_build_shortcuts(void)
{
    help_sc[0] = 0;
    sc_ensure();
    for (int i = 0; i < sc_n; i++) {
        if (sc_def[i].action == A_NOT_YET || !sc_tab[i].vk) continue;
        char a[128], k[64];
        action_name(sc_def[i].action, a, sizeof a);
        combo_name(sc_tab[i].vk, sc_tab[i].mods, k, sizeof k);
        str_append(help_sc, sizeof help_sc, "- [");
        str_append(help_sc, sizeof help_sc, k);
        str_append(help_sc, sizeof help_sc, "]  ");
        str_append(help_sc, sizeof help_sc, a);
        str_append(help_sc, sizeof help_sc, "\n");
    }
}
static const char *help_text(int t)
{
    if (t == HELP_SHORTCUTS) return help_sc;
    return lang == 0 ? help_ko[t] : help_en[t];
}

/* 본문 그리기 (draw = 0이면 높이만). 위에서 scroll 점만큼 올려, [top, bottom) 안에만 그림 */
static uint32_t help_render(uint32_t X, uint32_t W, uint32_t top, uint32_t bottom, int scroll, const char *s, int draw)
{
    int32_t y = (int32_t)top - scroll;
    uint32_t lh = LH + 6 * S, ch = LH + 2 * S;
    while (*s) {
        const char *e = s;
        while (*e && *e != '\n') e++;
        char line[1200];
        int len = (int)(e - s) < (int)sizeof line - 1 ? (int)(e - s) : (int)sizeof line - 1;
        memcpy(line, s, (size_t)len); line[len] = 0;
        s = *e ? e + 1 : e;
        if (!len) { y += (int32_t)(lh / 2); continue; }
        if (line[0] == '#' && line[1] == ' ') {          /* 소제목 */
            y += (int32_t)(6 * S);
            if (draw && y >= (int32_t)top && y + (int32_t)(SLH + 12 * S) <= (int32_t)bottom) ui_section(X, (uint32_t)y, W, line + 2);
            y += (int32_t)(SLH + 12 * S);
            continue;
        }
        int bullet = line[0] == '-' && line[1] == ' ';
        const char *p = bullet ? line + 2 : line;
        uint32_t indent = bullet ? 22 * S : 4 * S, x = X + indent;
        if (bullet && draw && y >= (int32_t)top && y + (int32_t)lh <= (int32_t)bottom)
            ui_rrect(X + 8 * S, (uint32_t)y + LH / 2 - 2 * S, 5 * S, 5 * S, 2 * S, C_ACC);
        while (*p) {                                    /* 낱말·[키] 단위로 줄 바꿈 */
            char word[128]; int wl = 0, chip = 0;
            if (*p == '[') {
                const char *q = p + 1;
                while (*q && *q != ']' && wl < 120) word[wl++] = *q++;
                if (*q == ']') { chip = 1; p = q + 1; } else { wl = 0; }
            }
            if (!chip) {
                while (*p && *p != ' ' && *p != '[' && wl < 120) word[wl++] = *p++;
                if (!wl && *p == '[') word[wl++] = *p++;
            }
            word[wl] = 0;
            uint32_t ww = chip ? ui_sw(word) + 12 * S : text_w(word);
            if (x + ww > X + W && x > X + indent) { x = X + indent; y += (int32_t)lh; }
            if (draw && y >= (int32_t)top && y + (int32_t)lh <= (int32_t)bottom) {
                if (chip) ui_keychip(x, (uint32_t)y - (ch - LH) / 2 + S, ch, word, 0);
                else text_f(F, S, x, (uint32_t)y, word, C_TEXT, 0xFF, 0, 1);
            }
            x += ww;
            if (*p == ' ') { x += text_w(" "); while (*p == ' ') p++; }
        }
        y += (int32_t)lh;
    }
    return (uint32_t)(y + scroll - (int32_t)top);
}

static void open_help(void)
{
    help_build_shortcuts();
    help_scroll = 0;
    open_dialog(12);
}

static void draw_help(void)
{
    UiRect o;
    char sub[64] = "x86spc1000 ";
    str_append(sub, sizeof sub, MSXEMU_VERSION);
    UiRect b = ui_full_card(T(S_HELP_TITLE), sub, 0, &o);
    uint32_t pad = 14 * S, top = b.y + 12 * S, bottom = dlg_cmd_y() - 8 * S;
    uint32_t lw = b.w * 26 / 100, LX = b.x + pad, rh = list_rh();
    /* 왼쪽: 주제 */
    for (int i = 0; i < HELP_TOPICS; i++) {
        uint32_t y = top + (uint32_t)i * rh;
        if (y + rh > bottom) break;
        int sel = i == help_sel;
        ui_list_row_bg(LX, y, lw, rh, sel, 0, 1);
        text_clip(LX + 12 * S, ui_ty(y, rh), T(help_topic[i]), sel ? 15 : C_TEXT, 0xFF, lw - 20 * S);
        hit_add(hc_sel, (intptr_t)&help_sel, i, 1, 0x1C, LX, y, lw, rh);
    }
    fe_fill(LX + lw + 12 * S, top, S, bottom - top, C_LINE);
    /* 오른쪽: 본문 */
    uint32_t TX = LX + lw + 30 * S, TW = b.x + b.w - pad - TX - 10 * S;
    const char *s = help_text(help_sel);
    help_total = (int)help_render(TX, TW, top, bottom, 0, s, 0);
    int maxs = help_total > (int)(bottom - top) ? help_total - (int)(bottom - top) : 0;
    if (help_scroll > maxs) help_scroll = maxs;
    if (help_scroll < 0) help_scroll = 0;
    text_clip(TX, top, T(help_topic[help_sel]), C_ACC, 0xFF, TW);
    uint32_t t2 = top + LH + 14 * S;
    help_render(TX, TW, t2, bottom, help_scroll, s, 1);
    if (maxs) ui_sbar(b.x + b.w - pad - 4 * S, t2, bottom - t2, &help_scroll, 0, (int)(bottom - t2), maxs + (int)(bottom - t2));   /* 3.4.4: 끌기 (픽셀 단위) */
    ui_cmdbar(o.x + S, dlg_cmd_y(), o.w - 2 * S, T(S_HELP_KEYS));
}

static void help_key(int key)
{
    menu_dirty = 1;
    int page = (int)(D.h / 2);
    switch (key) {
    case 0x01: dialog_back(); return;
    case 0xC8: if (help_sel > 0) { help_sel--; help_scroll = 0; } return;
    case 0xD0: case 0x0F: if (help_sel < HELP_TOPICS - 1) { help_sel++; help_scroll = 0; } return;
    case 0xC9: help_scroll -= page; return;
    case 0xD1: case 0x39: help_scroll += page; return;
    case 0xC7: help_scroll = 0; return;
    case 0xCF: help_scroll = 1 << 20; return;
    case 0xCB: help_scroll -= (int)(LH * 2); return;
    case 0xCD: help_scroll += (int)(LH * 2); return;
    }
}

static uint8_t *dc_pv_mem(void) { return P.scratch + P.scratch_size - (24u << 20); }   /* 파일 미리보기·편집이 쓰는 작업 자리 (예전 디스크 복사 도구에 있던 것) */

/* ================================================================== */
/* 진단 (3.0.2): 탭 USB · 키보드 · 소리 · 마우스 (소리 진단을 합침)        */
/* ================================================================== */
static int diag_tab;
#define DG_TABS 12                                       /* 6 = 화면 (4.0.29: 작은 화면에서 USB 탭 아래 줄이 잘려 따로 뺌) */
#define DG_SW 10
#define DG_LAN 11                                       /* 8.0.130 유선 네트워크 탭 (WiFi 탭 바로 뒤) */
#define DG_SUM 9                                        /* 요약 탭 (보이는 차례는 맨 앞) */
static const uint8_t dg_order[DG_TABS] = { DG_SUM, 0, 1, 2, 3, 4, 5, 6, 7, DG_LAN, 8, DG_SW };   /* 화면 차례 → 탭 번호 */
static int dg_pos(int id) { for (int i = 0; i < DG_TABS; i++) if (dg_order[i] == id) return i; return 0; }
/* 5.2.26 진단 판정 (kernel/diag.c): 1초마다 다시 — 요약 탭·각 탭 맨 위 판정 줄·DIAG.TXT 가 같이 씀 */
static int diag_pc_sel = -1;                            /* -1 자동, 0~ 시험 PC 번호 (기본 표 + TESTPC.TXT), 그 밖 = 목록에 없음 (ini DiagPC) */
static DiagSum dg_sum[DA_N];
static char dg_sl[160][64];
static int dg_sn, dg_pc_i = -1, dg_pc_isauto;
static uint32_t dg_sum_at;
static uint32_t gap_show_pub(void);
static int dg_upc_done;
static void dg_upc_load(void)                           /* 사용자가 더한 시험 PC (USB TESTPC.TXT) — 처음 한 번 */
{
    if (dg_upc_done || !P.read_file) return;
    dg_upc_done = 1;
    static uint8_t tb[8192]; uint32_t n = 0;
    if (!P.read_file(DIAG_TESTPC_PATH, tb, sizeof tb - 1, &n) && n) diag_pc_user_load((const char *)tb, (int)n);
}
/* 8.0.22: 화면 맞추기 시점(줄)을 시험 PC 번호마다 ini(VsyncLinesPC<번호>)에 저장 — USB 하나를 여러 PC 에서 쓰므로 PC 마다 따로.
 * Lenovo V14(AMD): 기본 -94 에서 아래쪽 흐르는 글씨가 비뚤게 보였고 -126 에서 똑바로 (마스터님 확인 2026-10-30) */
static void dg_refresh(int force);
static int vs_pc_num(void)
{
    dg_refresh(0);
    const DiagPc *pc = dg_pc_i >= 0 ? diag_pc(dg_pc_i) : 0;
    return pc && pc->pc >= 0 && pc->pc < VS_PC_N ? pc->pc : -1;
}
static void vs_pc_store(int v)
{
    int n = vs_pc_num();
    if (n < 0) return;
    vs_pc_lines[n] = v; settings_changed();
}
static void vs_pc_apply(void)
{
    int n = vs_pc_num();
    if (n >= 0 && vs_pc_lines[n] != 0x7FFF && P.vs_adj) P.vs_adj(vs_pc_lines[n], 1);
}
static void dg_refresh(int force)
{
    if (!force && dg_sum_at && P.ms() - dg_sum_at < 1000) return;
    dg_sn = P.info ? P.info(dg_sl, 160) : 0;
    DiagCtx c = { snd_status, wc_status, vs_status, usb_status, machine_name, measured_speed, measured_busy, (int)gap_show_pub() };
    diag_judge(&c, dg_sl, dg_sn, dg_sum);
    dg_upc_load();
    if (diag_pc_sel < 0) { dg_pc_i = diag_pc_auto(dg_sl, dg_sn); dg_pc_isauto = 1; }
    else { dg_pc_i = diag_pc_sel < diag_pc_count() ? diag_pc_sel : -1; dg_pc_isauto = 0; }
    diag_expect(diag_pc(dg_pc_i), dg_sl, dg_sn, dg_sum);
    dg_sum_at = P.ms() | 1;
}
static const char *dg_area_name(int a)
{
    static const char *const an[3][DA_N] = {
        { "시스템", "화면", "소리", "키보드", "마우스", "터치패드", "조이스틱", "USB", "네트워크", "속도" },
        { "System", "Video", "Sound", "Keyboard", "Mouse", "Touchpad", "Joystick", "USB", "Network", "Speed" },
        { "システム", "画面", "サウンド", "キーボード", "マウス", "タッチパッド", "ジョイスティック", "USB", "ネットワーク", "速度" } };
    return an[lang == 0 ? 0 : lang == 2 ? 2 : 1][a];
}
static const char *dg_state_name(int st)
{
    static const char *const sn[3][5] = { { "정보", "정상", "주의", "실패", "진단 안 됨" }, { "info", "OK", "warn", "FAIL", "not diagnosed" }, { "情報", "正常", "要チェック", "失敗", "診断できず" } };
    return sn[lang == 0 ? 0 : lang == 2 ? 2 : 1][st];
}
static uint8_t dg_state_col(int st) { return st == DS_OK ? C_OK : st == DS_WARN ? C_WARN : st == DS_FAIL ? C_BAD : st == DS_NA ? C_BAD : C_MUTED; }
/* 판정 한 줄 (점 · 영역 · 상태 · [이유] 설명). 돌려줌: 높이 */
static uint32_t dg_verdict_row(uint32_t x, uint32_t y, uint32_t w, int a)
{
    uint32_t rh = LH + 10 * S, kw = w / 5, sw = w / 7;
    const DiagSum *d = &dg_sum[a];
    uint8_t col = dg_state_col(d->st);
    ui_rrect(x, y + (rh - LH / 2) / 2, LH / 2, LH / 2, LH / 4, col);
    text_clip(x + LH, ui_ty(y, rh), dg_area_name(a), C_TEXT, 0xFF, kw - LH);
    text_clip(x + kw, ui_ty(y, rh), dg_state_name(d->st), col, 0xFF, sw);
    char v[140] = "";
    if (d->why[0]) { str_append(v, sizeof v, "["); str_append(v, sizeof v, d->why); str_append(v, sizeof v, "] "); }
    str_append(v, sizeof v, d->text);
    small_ell(x + kw + sw, y + (rh - SLH) / 2, v, C_TEXT, 0xFF, w - kw - sw);
    return rh;
}                                    /* 0 USB 1 키보드 2 소리 3 마우스 4 조이스틱 5 터치패드 */
static int dg_jpad;                                     /* 3.8.1: 시험 중인 조이스틱 번호 */
static PadView dg_pv, dg_pv_prev;
static int dg_pv_ok = -1, dg_pv_ok_prev = -2;
static uint32_t dg_jbtn_seen;                           /* 한 번이라도 눌린 버튼 */
static int dg_jmin_x, dg_jmax_x, dg_jmin_y, dg_jmax_y;  /* 본 축 값의 범위 (범위를 못 읽는 장치용) */
static int dg_key = -1, dg_key_mods;
static uint32_t dg_key_n;
static int dg_mx, dg_my, dg_btn, dg_wheel;
static uint32_t dg_events, dg_last_ev;

static int gpu_sel = -1;                                   /* 4.0.58: 0 = AMD, 1 = Intel (Video 탭 V 키) */
volatile uint32_t fe_frame_count;                       /* fe_frame 이 끝날 때마다 +1 (플랫폼 멈춤 감시) */

/* 멈췄다가 다시 돈 경우 (HANG.TXT 는 다음 멈춤이 덮어씀) — 멈춘 길이를 LOG\STALL.TXT 에 모아 둠 (최대 4번) */
static char stall_buf[4][2600]; static int stall_n, stall_due;
static void stall_note(uint32_t ms)
{
    int k = stall_n < 4 ? stall_n : 3;
    char *b = stall_buf[k]; int q = 0;
#define SP(str) do { const char *s_ = (str); while (*s_ && q < (int)sizeof stall_buf[0] - 1) b[q++] = *s_++; } while (0)
    char nb[16]; { int m = 0; uint32_t v = ms; char t[12]; int tn = 0; do { t[tn++] = (char)('0' + v % 10); v /= 10; } while (v); while (tn) nb[m++] = t[--tn]; nb[m] = 0; }
    SP("== stall "); SP(nb); SP(" ms (frames stopped, then resumed) ==\r\n");
    b[q] = 0;
    b[q] = 0;
#undef SP
    if (stall_n < 4) stall_n++;
    stall_due = 1;
}
static void stall_flush(void)
{
    if (!stall_due || !P.write_file) return;
    stall_due = 0;
    if (!log_stall) return;
    static char ob[4 * 2600 + 200]; int q = 0;
    const char *h = "#LOG 1\r\n#prog=x86spc1000 ver=" MSXEMU_VERSION "\r\n#what=frames stopped >1 s then resumed (how long)\r\n";
    while (*h) ob[q++] = *h++;
    for (int i = 0; i < stall_n; i++) for (const char *c = stall_buf[i]; *c && q < (int)sizeof ob - 1; c++) ob[q++] = *c;
    if (P.create) { P.create("0:\\LOG", 1); P.create("0:\\LOG\\STALL.TXT", 0); }
    P.write_file("0:\\LOG\\STALL.TXT", (const uint8_t *)ob, (uint32_t)q);
}
static uint32_t dg_t_info, dg_t_snd, dg_save_due;   /* dg_save_due: 이 시각에 DIAG.TXT 다시 저장 (0 = 없음) */                 /* 진단 창 그리기에서 P.info·P.sound_diag 가 걸린 ms (최대) */
static void dg_sw_line(char *hb, int max);               /* 8.0.129 (아래 스위치 표 뒤) */
static void diag_save_now(void)                      /* 4.0.37 → 5.2.26: LOG\DIAG.TXT = 공용 로그 규약 머리 + 영역 요약(SUM) + 영역별 줄 + 소리 코덱 + 멈춤 추적 */
{
    static char hb[24000];
    if (!P.diag_save || !log_diag) return;
    dg_refresh(1);
    DiagCtx c = { snd_status, wc_status, vs_status, usb_status, machine_name, measured_speed, measured_busy, (int)gap_show };
    int q = diag_format(hb, sizeof hb - 9000, MSXEMU_VERSION_FULL " (" MSXEMU_BUILD ")", &c, dg_sl, dg_sn, dg_sum, diag_pc(dg_pc_i), dg_pc_isauto);
    hb[q] = 0;
    str_append(hb, sizeof hb, "== PERF ==\r\nspeed ");
    num_append(hb, sizeof hb, (uint32_t)measured_speed, 0, ' ');
    str_append(hb, sizeof hb, " %  busy ");
    num_append(hb, sizeof hb, (uint32_t)measured_busy, 0, ' ');
    str_append(hb, sizeof hb, " %  frame gap max ");
    num_append(hb, sizeof hb, gap_show, 0, ' ');
    str_append(hb, sizeof hb, " ms\r\n");
    { char pt[160]; pf_text(pt, sizeof pt, 0); str_append(hb, sizeof hb, "time share "); str_append(hb, sizeof hb, pt); str_append(hb, sizeof hb, "\r\n"); pf_text(pt, sizeof pt, 1); str_append(hb, sizeof hb, "worst/s "); str_append(hb, sizeof hb, pt); str_append(hb, sizeof hb, "\r\n"); }
    { char mt[768]; mt[0] = 0;   /* 8.0.1 다른 코어 시험 결과 (8.0.25: 512 → 768) */
      if (P.mp_text) P.mp_text(mt, sizeof mt);
      str_append(hb, sizeof hb, "mp test "); str_append(hb, sizeof hb, mt[0] ? mt : "-"); str_append(hb, sizeof hb, "\r\n"); }
    { int ct = 0, ce = 0, has = P.cpu_cores ? P.cpu_cores(&ct, &ce) : -1;   /* 5.3.56: CPU 코어 수 (읽기 전용 조회) */
      str_append(hb, sizeof hb, "cpu cores ");
      if (has > 0) { num_append(hb, sizeof hb, (uint32_t)ct, 0, ' '); str_append(hb, sizeof hb, " enabled "); num_append(hb, sizeof hb, (uint32_t)ce, 0, ' '); str_append(hb, sizeof hb, "  MP Services yes\r\n"); }
      else str_append(hb, sizeof hb, has == 0 ? "? MP Services no\r\n" : "? (legacy build)\r\n"); }
    { char cw[480]; cw[0] = 0; if (P.cpu_why) P.cpu_why(cw, sizeof cw);   /* 8.0.4 */
      str_append(hb, sizeof hb, "cpu why "); str_append(hb, sizeof hb, cw[0] ? cw : "-"); str_append(hb, sizeof hb, "\r\n"); }
    str_append(hb, sizeof hb, "acpi mode "); str_append(hb, sizeof hb, acpi_mode ? (acpi_line[0] ? acpi_line : "requested") : "off (ini AcpiMode=1)"); str_append(hb, sizeof hb, "\r\n");   /* 5.2.162 */
    str_append(hb, sizeof hb, "video "); str_append(hb, sizeof hb, wc_status);
    str_append(hb, sizeof hb, "\r\nvsync "); str_append(hb, sizeof hb, vs_status[0] ? vs_status : "-");
    str_append(hb, sizeof hb, "\r\n== EMU ==\r\nmachine "); str_append(hb, sizeof hb, machine_name);
    str_append(hb, sizeof hb, "\r\nsound "); str_append(hb, sizeof hb, snd_status);
    str_append(hb, sizeof hb, "  volume "); num_append(hb, sizeof hb, (uint32_t)volume, 0, ' '); str_append(hb, sizeof hb, muted ? " % mute" : " %");
    str_append(hb, sizeof hb, "\r\nROM DB msxromdb "); str_append(hb, sizeof hb, romdb_len ? "OK" : "-");
    str_append(hb, sizeof hb, " msxsysromdb "); str_append(hb, sizeof hb, sysdb_len ? "OK" : "-");
    str_append(hb, sizeof hb, "\r\ndiag draw ms: info "); num_append(hb, sizeof hb, dg_t_info, 0, ' ');
    str_append(hb, sizeof hb, "  sound_diag "); num_append(hb, sizeof hb, dg_t_snd, 0, ' ');
    str_append(hb, sizeof hb, "\r\n== SND codec ==\r\n");
    if (P.sound_diag) {
        static char cl[40][64];
        uint32_t t0 = P.ms();
        int n = P.sound_diag(cl, 40);
        uint32_t dt = P.ms() - t0;
        for (int i = 0; i < n; i++) { str_append(hb, sizeof hb, cl[i]); str_append(hb, sizeof hb, "\r\n"); }
        str_append(hb, sizeof hb, "(sound_diag "); num_append(hb, sizeof hb, dt, 0, ' '); str_append(hb, sizeof hb, " ms)\r\n");
    }
    {   /* 8.0.95 V9968 카트리지 (두 번째 VDP) — 점검용. 이 줄들은 스위치 LogDiag(LOG\DIAG.TXT)가 켜져 있을 때만 파일에 들어간다 */
        str_append(hb, sizeof hb, "== V9968 cart ==\r\nswitch LogDiag="); str_append(hb, sizeof hb, log_diag ? "1" : "0");
        dg_sw_line(hb, sizeof hb);                                 /* 8.0.129: 스위치 표 그대로 (LogDiag 는 위 줄) */
        str_append(hb, sizeof hb, " VhdProgress="); str_append(hb, sizeof hb, vhd_progress_on ? "1" : "0");
        str_append(hb, sizeof hb, " SndLatSafe="); str_append(hb, sizeof hb, snd_lat_safe ? "1" : "0");
        str_append(hb, sizeof hb, " Resume="); str_append(hb, sizeof hb, resume_on ? "1" : "0");
        str_append(hb, sizeof hb, " Resume2="); str_append(hb, sizeof hb, resume2_on ? "1" : "0");
        str_append(hb, sizeof hb, "  VideoSource(ini)="); num_append(hb, sizeof hb, (uint32_t)(vsrc_pref + 1), 0, ' ');
        str_append(hb, sizeof hb, "\r\ncart ");
        if (!M || !0) str_append(hb, sizeof hb, "none (ports 88h-8Bh/8Ch float FFh)\r\n");
        else {
            const VDP *v = 0;
            str_append(hb, sizeof hb, "inserted  ports 88h-8Bh VDP, 8Ch lock  mem "); num_append(hb, sizeof hb, (uint32_t)(sizeof(VDP) >> 10), 0, ' ');
            str_append(hb, sizeof hb, " KiB\r\nshown "); str_append(hb, sizeof hb, msx_vsrc[vsrc_cur].key);
            str_append(hb, sizeof hb, "  display "); str_append(hb, sizeof hb, (v->reg[1] & 0x40) ? "on" : "off");
            str_append(hb, sizeof hb, "  lines "); num_append(hb, sizeof hb, (uint32_t)v->lines, 0, ' ');
            str_append(hb, sizeof hb, "  R0 "); hex_append(hb, sizeof hb, v->reg[0], 2);
            str_append(hb, sizeof hb, " R1 "); hex_append(hb, sizeof hb, v->reg[1], 2);
            str_append(hb, sizeof hb, " R20 "); hex_append(hb, sizeof hb, v->reg[20], 2);
            str_append(hb, sizeof hb, " R21 "); hex_append(hb, sizeof hb, v->reg[21], 2);
            str_append(hb, sizeof hb, "\r\nvram mask "); hex_append(hb, sizeof hb, v->vram_mask, 5);
            str_append(hb, sizeof hb, "  EPAL "); str_append(hb, sizeof hb, vdp_epal(v) ? "on" : "off");
            str_append(hb, sizeof hb, "  EVR "); str_append(hb, sizeof hb, vdp_evr(v) ? "on" : "off");
            str_append(hb, sizeof hb, "  lock "); str_append(hb, sizeof hb, v->lock_ext ? "1" : "0");
            str_append(hb, sizeof hb, "  frames "); num_append(hb, sizeof hb, (uint32_t)v->frame, 0, ' ');
            str_append(hb, sizeof hb, "\r\n");
        }
    }
    P.diag_save(hb);
}

static void open_diag(int tab)
{
   
    diag_save_now();
    diag_tab = tab;
    dg_key = -1; dg_key_n = 0;
    dg_mx = dg_my = dg_wheel = 0; dg_events = 0;
    dg_jpad = 0; dg_jbtn_seen = 0; dg_pv_ok_prev = -2;
    open_dialog(2);
}

/* 마우스 탭에서 받은 움직임 (mouse_frame이 부름) */
static void dg_feed(int dx, int dy, int dz, int b)
{
    if (dx || dy || dz || b != dg_btn) { dg_events++; dg_last_ev = P.ms(); menu_dirty = 1; }
    dg_mx += dx; dg_my += dy; dg_wheel += dz; dg_btn = b;
}
static int dg_mouse_test(void) { return dialog == 2 && diag_tab == 3; }
static int diag_kbd_tab(void) { return diag_tab == 1; }
static int dg_joy_tab(void) { return dialog == 2 && diag_tab == 4; }
/* 조이스틱 탭: 한 프레임마다 보고를 읽어 바뀌면 다시 그림 (3.8.1) */
static void dg_joy_poll(void)
{
    if (!dg_joy_tab() || !P.pad_view) return;
    char nm[32];
    dg_pv_ok = P.pad_view(dg_jpad, &dg_pv, nm, sizeof nm);
    if (dg_pv_ok < 0 && dg_jpad) { dg_jpad = 0; dg_pv_ok = P.pad_view(0, &dg_pv, nm, sizeof nm); }
    if (dg_pv_ok != dg_pv_ok_prev || memcmp(&dg_pv, &dg_pv_prev, sizeof dg_pv)) { menu_dirty = 1; dg_pv_ok_prev = dg_pv_ok; dg_pv_prev = dg_pv; }
    if (dg_pv_ok > 0) dg_jbtn_seen |= dg_pv.btn;
}

/* 3.8.8 터치패드 탭: 입력 보고가 계속 바뀌므로 0.15초마다 다시 그림 */
static uint32_t dg_tp_t;
static void dg_tp_poll(void)
{
    if (dialog != 2 || diag_tab != 5 || !P.ms) return;
    uint32_t t = P.ms();
    if (t - dg_tp_t >= 150) { dg_tp_t = t; menu_dirty = 1; }
}

static int dg_has(const char *s, const char *w)
{
    for (; *s; s++) {
        int i = 0;
        while (w[i] && lower_c(s[i]) == w[i]) i++;
        if (!w[i]) return 1;
    }
    return 0;
}
/* 플랫폼 정보 줄을 탭으로 나눔 */
static int dg_col_page;                           /* Color 탭 0 = 개요, 1~ = 화면 가득 한 색 */
static int dg_vs_off;                             /* 4.0.34: Video 탭 줄 스크롤 */
static int dg_kind(const char *l)                       /* 분류는 kernel/diag.c 한 곳 (옛 탭 번호로 바꿈: 0 USB 1 키보드 2 소리 3 마우스 4 화면·시스템 5 터치패드 7 무선) */
{
    static const int8_t map[DA_N] = { 4, 4, 2, 1, 3, 5, 1, 0, 7, 4 };   /* SYS VID SND KBD MOUSE TP PAD USB NET PERF */
    return map[diag_area_of(l)];
}
/* 3.4.4: 진단 마우스 탭의 플랫폼 줄(영문)을 한국어·일본어로. 분류(dg_kind)는 영문으로 한 뒤 그릴 때만 바꾼다. 긴 말부터 */
static const char *const dg_tr_tab[][3] = {
    { "PS/2 mouse: on (wheel)", "PS/2 마우스: 켜짐 (휠)", "PS/2マウス: オン (ホイール)" },
    { "PS/2 mouse: none", "PS/2 마우스: 없음", "PS/2マウス: なし" },
    { "PS/2 mouse: on", "PS/2 마우스: 켜짐", "PS/2マウス: オン" },
    { "PS/2 mouse: ", "PS/2 마우스: ", "PS/2マウス: " },
    { "USB mouse via firmware pointer", "USB 마우스 (펌웨어 포인터)", "USBマウス (ファームウェアポインタ)" },
    { "USB mouse (boot) if", "USB 마우스 (부트) 인터페이스 ", "USBマウス (ブート) IF " },
    { "USB mouse if", "USB 마우스 인터페이스 ", "USBマウス IF " },
    { " via firmware driver", " (펌웨어 드라이버)", " (ファームウェアドライバ)" },
    { "USB mice: ", "USB 마우스 수: ", "USBマウス数: " },
    { "Logitech DJ if", "Logitech DJ 인터페이스 ", "Logitech DJ IF " },
    { " no mouse paired", " 짝지은 마우스 없음", " ペアのマウスなし" },
    { " -> mouse (firmware)", " → 마우스 (펌웨어)", " → マウス (ファームウェア)" },
    { " -> not a mouse", " → 마우스 아님", " → マウスではない" },
    { " -> keyboard", " → 키보드", " → キーボード" },
    { " -> mouse", " → 마우스", " → マウス" },
    { " -> ", " → ", " → " },
    { ", mouse reports ", ", 마우스 보고 ", ", マウス報告 " },
    { "  mouse last:", "  마지막 보고:", "  最後の報告:" },
    { "  packets ", "  받은 묶음 ", "  受信パケット " },
    { ", init step ", ", 초기화 단계 ", ", 初期化段階 " },
    { " MB, bytes ", " MB, 바이트 ", " MB, バイト " },
    { ", bytes ", ", 바이트 ", ", バイト " },
    { ", memory ", ", 메모리 ", ", メモリ " },
    { ", sync err ", ", 동기 오류 ", ", 同期エラー " },
    { ", error", ", 오류", ", エラー" },
    { " (boot ", " (부트 ", " (ブート " },
    { " paired ", " 짝 ", " ペア " },
    { " asking", " 묻는 중", " 問い合わせ中" },
    { " DJ on", " DJ 켜짐", " DJ オン" },
    { " iface ", " 인터페이스 ", " IF " },
    { " wheel", " 휠", " ホイール" },
    { " sync", " 동기", " 同期" },
    { " res ", " 해상도 ", " 解像度 " },
    { " mouse ", " 마우스 ", " マウス " },
};
static const char *dg_tr(const char *in, char *out, int max)
{
    int col = lang == 0 ? 1 : lang == 2 ? 2 : 0;
    if (!col) return in;
    int k = 0;
    while (*in && k < max - 1) {
        int hit = 0;
        for (unsigned i = 0; i < sizeof dg_tr_tab / sizeof dg_tr_tab[0] && !hit; i++) {
            const char *e = dg_tr_tab[i][0];
            int n = 0;
            while (e[n] && in[n] == e[n]) n++;
            if (e[n]) continue;
            for (const char *t = dg_tr_tab[i][col]; *t && k < max - 1; t++) out[k++] = *t;
            in += n; hit = 1;
        }
        if (!hit) out[k++] = *in++;
    }
    out[k] = 0;
    return out;
}
static int dg_small;                                    /* 1 = 장치 줄을 작은 글꼴로 (줄이 많은 탭) */
static uint32_t dg_lines(uint32_t x, uint32_t y, uint32_t w, uint32_t bottom, int kind, const char *title)
{
    static char lines[80][64];
    int n = P.info ? P.info(lines, 80) : 0, any = 0;
    for (int i = 0; i < n && y + LH < bottom; i++) {
        if (!lines[i][0] || dg_kind(lines[i]) != kind) continue;
        if (!any) { y += 6 * S + ui_section(x, y + 6 * S, w, title); any = 1; }
        char tr[192];
        const char *l = kind == 3 ? dg_tr(lines[i], tr, sizeof tr) : lines[i];   /* 3.4.4: 마우스 줄은 한국어·일본어로 */
        if (dg_small) { small_ell(x + 4 * S, y, l, C_TEXT, 0xFF, w - 8 * S); y += SLH + 6 * S; }
        else y += info_line(x, y, w, 0, l, C_TEXT);
    }
    return y;
}

/* 색 시험 탭. 컬러 바 시험 화면: ① MSX 팔레트 16색(0~15) 막대 ② 표준 컬러 바 7색 (75 %) + 역순 띠 ③ 회색 계단·어두운/밝은 끝 ④ RGB 그러데이션.
 * Enter·화면 누르기 = 화면 가득 한 색 (흰·검정·회색·빨강·초록·파랑·청록·자홍·노랑) */
#define DG_COL_PAGES 10
static void dg_fill(uint32_t x, uint32_t y, uint32_t w, uint32_t h, uint32_t r, uint32_t g, uint32_t b);
static uint8_t dg_pal[224][3]; static int dg_pal_n, dg_pal_used;
static void dg_color_full(void)
{
    static const uint8_t fc[DG_COL_PAGES - 1][3] = { {255,255,255}, {0,0,0}, {128,128,128}, {255,0,0}, {0,255,0}, {0,0,255}, {0,255,255}, {255,0,255}, {255,255,0} };
    const uint8_t *c = fc[dg_col_page - 1];
    dg_pal_n = 0;
    dg_fill(0, 0, D.w, D.h, c[0], c[1], c[2]);
    if (D.bpp == 1 && P.dac_set) { P.dac_set(16, dg_pal_n, &dg_pal[0][0]); dg_pal_used = 1; }
    hit_add(hc_key, 0x1C, 0, 0, 0x1C, 0, 0, D.w, D.h);          /* 화면을 누르면 다음 색 (Enter) */
}
/* 8비트(팔레트) 화면: 시험 화면에 쓰는 색을 DAC 16~239 에 직접 올려서 근사색(6x7x5) 없이 정확히 보이게 한다 (5.0.85) */
static void dg_fill(uint32_t x, uint32_t y, uint32_t w, uint32_t h, uint32_t r, uint32_t g, uint32_t b)
{
    if (D.bpp != 1 || !P.dac_set) { fe_fill_rgb(x, y, w, h, r, g, b); return; }
    int k = -1;
    for (int i = 0; i < dg_pal_n; i++) if (dg_pal[i][0] == r && dg_pal[i][1] == g && dg_pal[i][2] == b) { k = i; break; }
    if (k < 0 && dg_pal_n < 224) { k = dg_pal_n++; dg_pal[k][0] = (uint8_t)r; dg_pal[k][1] = (uint8_t)g; dg_pal[k][2] = (uint8_t)b; }
    if (k < 0) k = 223;
    fill_any(x, y, w, h, (uint8_t)(16 + k), 0);
}
static void dg_color_restore(void)
{
    if (dg_pal_used && P.dac_set) { dg_pal_used = 0; P.dac_set(-1, 0, 0); }
}
static void dg_color_overview(uint32_t x, uint32_t y, uint32_t w, uint32_t bottom)
{
    static const uint8_t bar[7][3] = { {191,191,191}, {191,191,0}, {0,191,191}, {0,191,0}, {191,0,191}, {191,0,0}, {0,0,191} };      /* 표준 75 % 컬러 바: 회·노·청록·초록·자홍·빨강·파랑 */
    static const uint8_t rev[7][3] = { {0,0,191}, {19,19,19}, {191,0,191}, {19,19,19}, {0,191,191}, {19,19,19}, {191,191,191} };    /* 역순 띠 */
    if (D.bpp != 1) dg_pal_n = 0;
    text_clip(x, y, "Color bars: MSX 16 colors (0-15) / standard / gray.  Enter or tap: full-screen colors   Tab: next tab   Esc: close", D.bpp == 1 ? 15 : C_MUTED, 0xFF, w);
    y += LH + 6 * S;
    if (bottom <= y + 40 * S) return;
    uint32_t H = bottom - y, h1 = H * 40 / 100, h2 = H * 8 / 100, h3 = H * 12 / 100, h4 = H * 14 / 100, h5 = H * 12 / 100, gap = 3 * S;
    hit_add(hc_key, 0x1C, 0, 0, 0x1C, x, y, w, H);               /* 누르면 전체 화면 색 */
    for (int i = 0; i < 16; i++) {                              /* ① MSX 팔레트 0~15: 8비트 화면은 DAC 0~15 그대로(MSX 화면과 같은 색) */
        uint32_t x0 = x + (uint32_t)i * w / 16, x1 = x + (uint32_t)(i + 1) * w / 16;
        if (D.bpp == 1) fill_msx(x0, y, x1 - x0, h1, (uint8_t)i); else fe_fill_rgb(x0, y, x1 - x0, h1, mon_rgb[i][0], mon_rgb[i][1], mon_rgb[i][2]);
        char t[8] = ""; num_append(t, sizeof t, (uint32_t)i, 0, ' ');
        uint32_t lum = ((uint32_t)mon_rgb[i][0] * 30 + (uint32_t)mon_rgb[i][1] * 59 + (uint32_t)mon_rgb[i][2] * 11) / 100;
        small_ell(x0 + 3 * S, y + h1 - SLH - 3 * S, t, lum > 110 ? 1 : 15, 0xFF, x1 - x0 - 4 * S);
    }
    y += h1 + gap;
    for (int i = 0; i < 7; i++) {                               /* ② 표준 컬러 바 (위 MSX 막대와 밝기·색감 비교) + 역순 띠 */
        uint32_t x0 = x + (uint32_t)i * w / 7, x1 = x + (uint32_t)(i + 1) * w / 7;
        dg_fill(x0, y, x1 - x0, h2 + h3, bar[i][0], bar[i][1], bar[i][2]);
        dg_fill(x0, y + h2 + h3 - h3 / 2, x1 - x0, h3 / 2, rev[i][0], rev[i][1], rev[i][2]);
    }
    y += h2 + h3 + gap;
    for (int i = 0; i < 16; i++) {                              /* ③ 위: 회색 0~255 (17씩), 아래 왼쪽: 어두운 끝 0~15, 아래 오른쪽: 밝은 끝 240~255 (뭉개지면 출력 범위·감마 문제) */
        uint32_t x0 = x + (uint32_t)i * w / 16, x1 = x + (uint32_t)(i + 1) * w / 16, v = (uint32_t)i * 17;
        uint32_t lx0 = x + (uint32_t)i * (w / 2) / 16, lx1 = x + (uint32_t)(i + 1) * (w / 2) / 16, hx0 = x + w / 2 + (uint32_t)i * (w / 2) / 16, hx1 = x + w / 2 + (uint32_t)(i + 1) * (w / 2) / 16;
        uint32_t lo = (uint32_t)i, hi = 240 + (uint32_t)i;
        dg_fill(x0, y, x1 - x0, h4 / 2, v, v, v);
        dg_fill(lx0, y + h4 / 2, lx1 - lx0, h4 - h4 / 2, lo, lo, lo);
        dg_fill(hx0, y + h4 / 2, hx1 - hx0, h4 - h4 / 2, hi, hi, hi);
    }
    y += h4 + gap;
    {                                                           /* ④ RGB 그러데이션 (줄무늬가 보이면 색 깊이가 낮음). 8비트 화면은 48단계 */
        uint32_t bh = h5 / 3, n = D.bpp == 1 ? 48 : w / (4 * S);
        if (bh && n > 1) for (uint32_t i = 0; i < n; i++) {
            uint32_t v = i * 255 / (n - 1), x0 = x + i * w / n, x1 = x + (i + 1) * w / n;
            dg_fill(x0, y, x1 - x0, bh, v, 0, 0);
            dg_fill(x0, y + bh, x1 - x0, bh, 0, v, 0);
            dg_fill(x0, y + 2 * bh, x1 - x0, bh, 0, 0, v);
        }
    }
    if (D.bpp == 1 && P.dac_set && dg_pal_n) {                  /* 모은 색을 DAC 에 올림 */
        P.dac_set(16, dg_pal_n, &dg_pal[0][0]); dg_pal_used = 1;
    }
}

static uint32_t dg_pc_dd_x, dg_pc_dd_y, dg_pc_dd_w;
static void dg_pc_dd_open(void)                          /* 시험 PC 풀다운 — 자동 · 표의 PC들 · 목록에 없음 */
{
    int n = 0;
    copy_str(dd_txt[n++], sizeof dd_txt[0], lang == 1 ? "Auto (detect from SMBIOS / GPU)" : lang == 2 ? "自動 (SMBIOS・GPU で判別)" : "자동 (SMBIOS·영상칩으로 찾기)");
    dg_upc_load();
    int cnt = diag_pc_count();
    for (int i = 0; i < cnt && n < DD_MAX - 2; i++) {
        const DiagPc *pc = diag_pc(i); char v[64] = "";
        { str_append(v, sizeof v, "#"); num_append(v, sizeof v, (uint32_t)pc->pc, 0, ' '); str_append(v, sizeof v, " "); }
        str_append(v, sizeof v, pc->name);
        if (diag_pc_is_user(i)) str_append(v, sizeof v, lang == 1 ? "  (added)" : lang == 2 ? "  (追加)" : "  (추가함)");
        copy_str(dd_txt[n++], sizeof dd_txt[0], v);
    }
    copy_str(dd_txt[n++], sizeof dd_txt[0], lang == 1 ? "Not in list" : lang == 2 ? "リストにない" : "목록에 없음");
    copy_str(dd_txt[n++], sizeof dd_txt[0], lang == 1 ? "+ Add this PC as a test PC (TESTPC.TXT)" : lang == 2 ? "+ このPCをテストPCに追加 (TESTPC.TXT)" : "+ 이 PC를 시험 PC로 추가 (TESTPC.TXT)");
    dd_n = n; dd_sel = diag_pc_sel + 1; if (dd_sel < 0 || dd_sel >= n) dd_sel = 0;
    dd_top = dd_sel >= 10 ? dd_sel - 9 : 0; dd_cur = dd_sel; dd_id = 4000; dd_on = 1; menu_dirty = 1;
   
}
static void dg_pc_apply(int i)
{
    int cnt = diag_pc_count();
    if (i == cnt + 2) {                                   /* + 이 PC 추가: 지금 판정을 기준으로 TESTPC.TXT 에 씀 */
        dg_refresh(1);
        DiagSum raw[DA_N]; DiagCtx c = { snd_status, wc_status, vs_status, usb_status, machine_name, measured_speed, measured_busy, (int)gap_show_pub() };
        diag_judge(&c, dg_sl, dg_sn, raw);                /* 예상을 반영하기 전 판정 */
        int k = diag_pc_user_add(dg_sl, dg_sn, raw, MSXEMU_VERSION);
        static char tb[8192]; int tl = k >= 0 ? diag_pc_user_save(tb, sizeof tb) : 0;
        int bad = k < 0 || !P.write_file;
        if (!bad) { if (P.create) P.create(DIAG_TESTPC_PATH, 0); bad = P.write_file(DIAG_TESTPC_PATH, (const uint8_t *)tb, (uint32_t)tl) != 0; }
        if (k >= 0) diag_pc_sel = k;
        toast(bad ? (lang == 1 ? "Could not add this PC (no SMBIOS / GPU id, or USB write failed)" : lang == 2 ? "このPCを追加できません" : "이 PC를 추가하지 못했습니다 (SMBIOS·영상칩 없음 또는 USB 쓰기 실패)")
                  : (lang == 1 ? "Added to USB TESTPC.TXT" : lang == 2 ? "USB TESTPC.TXT に追加しました" : "USB TESTPC.TXT 에 추가했습니다"), 0);
        dg_refresh(1); menu_dirty = 1; settings_changed(); dg_save_due = P.ms() + 500;
        return;
    }
    diag_pc_sel = i - 1;                                  /* 0 자동, 1.. 표, cnt+1 = 목록에 없음 */
    dg_refresh(1); menu_dirty = 1; settings_changed(); dg_save_due = P.ms() + 1500;
}
static void hc_dgpc(const UiHit *h, int ev) { (void)h; if (ev == 1) dg_pc_dd_open(); }

/* 8.0.30: 스위치 탭 — 진단용으로 USB 에 쓰는 파일마다 켜기/끄기. 새 진단 저장을 만들면 이 표에 한 줄 더하고 fe.c 의 log_* 와 ini(Log*) 도 같이 */
typedef struct { int *flag; const char *key; const char *file; const char *ko, *en; } DgSw;   /* 8.0.129: key = ini/X86SPC.SW 이름 */
static const DgSw dg_sw[] = {
    { &log_diag, "LogDiag", "LOG\\DIAG.TXT", "진단 화면 내용을 통째로 저장 (켠 10초 뒤·설정 바꾼 뒤·1분마다, 연주 중엔 미룸). 문제가 생기면 이것부터 보내 주세요", "Whole diagnostic screen saved (10 s after boot, after changes, every minute; deferred while playing). Send this first when something is wrong" },
    { &log_area[LA_USB], "LogUsb", "LOG\\USB.TXT", "USB 장치가 인식·연결·끊김으로 바뀔 때만 한 줄 적음 (연주 중엔 안 씀)", "One line only when a USB device is found, connected or lost (not written while playing)" },
    { &log_area[LA_KBD], "LogKey", "LOG\\KEY_X<판>.TXT", "키를 누르고 화면이 반응하기까지 걸린 시간 (키가 늦게 먹을 때 원인 찾기, 메뉴 열었을 때 씀)", "Time from key press to screen response (for slow keys; written while a menu is open)" },
    { &log_area[LA_SND], "LogSnd", "LOG\\SNDLOG.TXT · SNDGLITCH.TXT · HDA_SEL.TXT", "소리 잡음·크기 넘침·무음, 소리가 끊긴 순간, 소리 출력 장치를 고른 과정 (소리 문제 원인 찾기)", "Sound noise, clipping, silence, the moment sound broke up, and how the output device was chosen" },
    { &log_area[LA_MOUSE], "LogMouse", "LOG\\MOUSE.TXT", "마우스가 인식되는지·움직임이 들어오는지가 바뀔 때만 한 줄 적음", "One line only when mouse detection or movement input changes" },
    { &log_area[LA_JOY], "LogJoy", "LOG\\JOY.TXT", "조이스틱·게임패드가 인식되는지·입력이 들어오는지가 바뀔 때만 한 줄 적음", "One line only when joystick/gamepad detection or input changes" },
    { &log_area[LA_TP], "LogTouchpad", "LOG\\TOUCHPAD.TXT", "터치패드가 인식되는지·움직임이 들어오는지가 바뀔 때만 한 줄 적음", "One line only when touchpad detection or movement input changes" },
    { &log_area[LA_VID], "LogVideo", "LOG\\STALL.TXT", "화면(프레임)이 1초 넘게 멈췄을 때 얼마나 멈췄는지 적음 (화면이 순간 멈출 때 원인 찾기)", "How long the screen froze when frames stopped for over 1 s" },
    { &log_area[LA_WIFI], "LogWifi", "LOG\\WIFI.TXT · WIFI_X<판>.TXT · NET_X<판>.TXT", "무선랜 칩이 인식·시작·연결되는 과정과 상태 변화 (무선이 안 잡힐 때 원인 찾기)", "Wi-Fi chip detection, start-up, connection steps and state changes" },
    { &log_area[LA_LAN], "LogLan", "LOG\\LAN.TXT · NET_X<판>.TXT", "유선랜 카드 인식·연결 상태가 바뀔 때 한 줄 + 네트워크 동작 기록", "Wired LAN card detection/link changes plus network activity" },
    { &log_area[LA_COLOR], "LogColor", "LOG\\COLOR.TXT", "화면 색 깊이가 바뀔 때만 한 줄 적음 (색이 이상하게 보일 때 원인 찾기)", "One line only when the display colour depth changes" },
    { &log_area[LA_BOOT], "LogBoot", "LOG\\BOOT_X<판>.TXT · DRV_X · *_HDMI · LASTHANG · HANG", "켤 때 PC 이름·장치, 영상 드라이버가 켜졌나, 지난번 멈춘 위치, 멈춘 순간 (부팅이 이상하거나 멈출 때)", "At boot: PC and devices, video driver state, last hang position, hang moment" },
    { &log_crumb, "LogCmdTrail", "LOG\\CRUMB.TXT", "USB·영상·소리 명령을 한 줄씩 계속 이어 적음 (PC가 갑자기 꺼져도 마지막 명령이 남음). 위 USB·화면·소리 스위치도 켜야 함", "Every USB/video/sound command, line by line (last command survives a sudden power-off). The USB/video/sound switch above must also be on" },
};
#define DG_SWN ((int)(sizeof dg_sw / sizeof dg_sw[0]))
static void dg_sw_line(char *hb, int max) { for (int i = 1; i < DG_SWN; i++) { str_append(hb, max, " "); str_append(hb, max, dg_sw[i].key); str_append(hb, max, "="); str_append(hb, max, *dg_sw[i].flag ? "1" : "0"); } }
static int dg_sw_sel, dg_sw_off;                    /* dg_sw_off: 스위치 탭 첫 줄 (8.0.95 스크롤) */
static void dg_sw_toggle(int i) { if (i < 0 || i >= DG_SWN) return; *dg_sw[i].flag = !*dg_sw[i].flag; dg_sw_sel = i; settings_changed(); settings_flush(); dg_sw_file_save(); full_redraw(); }   /* 8.0.58: 별도 파일에도(X86SPC.SW). 8.0.52: 바꾸는 순간 바로 저장 (창이 열려 있는 동안·연주 중엔 저장을 미루므로, 닫기 전에 끄면 사라지던 것) */
static void hc_dgsw(const UiHit *h, int ev) { if (ev == 1) dg_sw_toggle((int)h->a); }

static void draw_diag(void)
{
   
    if (diag_tab == 8 && dg_col_page > 0) { dg_color_full(); return; }
    if (diag_tab == 8 && D.bpp == 1 && P.dac_set) {      /* 8비트 화면: 장식 색과 시험 색이 DAC 를 나눠 쓸 수 없어 화면 전체를 시험 화면으로 (Tab 다음 탭, Esc 닫기) */
        dg_pal_n = 0;
        dg_fill(0, 0, D.w, D.h, 0, 0, 0);
        dg_color_overview(D.w / 40, 10 * S, D.w - D.w / 20, D.h - 10 * S);
        hit_add(hc_key, 0x1C, 0, 0, 0x1C, 0, 0, D.w, D.h);
        return;
    }
    if (diag_tab != 8) dg_color_restore();
    UiRect o;
    UiRect b = ui_full_card(T(S_DIAG_TITLE), "x86spc1000 " MSXEMU_VERSION_FULL " (" MSXEMU_BUILD ")", machine_name, &o);
    const char *tn[DG_TABS] = { T(S_DG_TAB_USB), T(S_DG_TAB_KBD), T(S_DG_TAB_SND), T(S_DG_TAB_MOUSE), T(S_DG_TAB_JOY), T(S_DG_TAB_TP), "Video", "WiFi", "Color", lang == 1 ? "Summary" : lang == 2 ? "要約" : "요약", lang == 1 ? "Switch" : lang == 2 ? "スイッチ" : "스위치", "LAN" };
    const char *tl[DG_TABS]; for (int i = 0; i < DG_TABS; i++) tl[i] = tn[dg_order[i]];
    ui_tabs(b.x, b.y + 4 * S, b.w, tl, DG_TABS, dg_pos(diag_tab), 1);
    uint32_t pad = 24 * S, x = b.x + pad, w = b.w - 2 * pad, y = b.y + 4 * S + ui_tabs_h() + 14 * S, bottom = dlg_cmd_y() - 8 * S;
    dg_small = diag_tab == 0 || diag_tab == 3 || diag_tab == 5;
    {   /* 탭의 영역 판정 한 줄 (요약 탭과 같은 판정) */
        static const int8_t tab_area[DG_TABS] = { DA_USB, DA_KBD, DA_SND, DA_MOUSE, DA_PAD, DA_TP, DA_VID, DA_NET, -1, -1, -1, DA_NET };
        if (tab_area[diag_tab] >= 0) { dg_refresh(0); y += dg_verdict_row(x, y, w, tab_area[diag_tab]) + 4 * S; }
    }
    switch (diag_tab) {
    case 0: {                                           /* USB: 붙은 장치 모두, 그다음 시스템 */
        ui_rrect(x, y, w, LH + 14 * S, 6 * S, C_HEAD);
        text_clip(x + 12 * S, ui_ty(y, LH + 14 * S), T(S_DIAG_HINT), C_WARN, 0xFF, w - 24 * S);
        y += LH + 20 * S;
        uint32_t sys_h = SLH + 12 * S + 8 * (LH + 6 * S) + 12 * S;
        y = dg_lines(x, y, w, bottom > sys_h ? bottom - sys_h : bottom, 0, T(S_DG_USBDEV));
        y += 10 * S;
        y += ui_section(x, y, w, T(S_DG_SYSTEM));
        char t[64] = "";
        num_append(t, sizeof t, (uint32_t)measured_speed, 0, ' '); str_append(t, sizeof t, " %   busy ");
        num_append(t, sizeof t, (uint32_t)measured_busy, 0, ' '); str_append(t, sizeof t, " %");
        y += info_line(x, y, w, "speed", t, C_TEXT);
        char t3[32] = ""; num_append(t3, sizeof t3, gap_show, 0, ' '); str_append(t3, sizeof t3, " ms");
        y += info_line(x, y, w, "frame gap max", t3, gap_show > 40 ? C_WARN : C_TEXT);
        { char pt[160]; pf_text(pt, sizeof pt, 0); y += info_line(x, y, w, "time share", pt, C_TEXT); pf_text(pt, sizeof pt, 1); y += info_line(x, y, w, "worst/s", pt, C_TEXT); }
        y += info_line(x, y, w, "video", wc_status, C_TEXT);
        if (usb_status[0]) y += info_line(x, y, w, "usb", usb_status, C_TEXT);
        char t2[96] = "msxromdb.xml ";
        str_append(t2, sizeof t2, romdb_len ? "OK" : "-"); str_append(t2, sizeof t2, "   msxsysromdb.xml "); str_append(t2, sizeof t2, sysdb_len ? "OK" : "-");
        y += info_line(x, y, w, "ROM DB", t2, romdb_len && sysdb_len ? C_OK : C_WARN);
        {   /* 플랫폼의 시스템 줄 (부팅 방식·화면·드라이브) */
            static char sl[80][64];
            int sn = P.info ? P.info(sl, 80) : 0;
            for (int i = 0; i < sn && y + SLH < bottom; i++) if (sl[i][0] && dg_kind(sl[i]) == 4) { small_ell(x + 4 * S, y, sl[i], C_TEXT, 0xFF, w - 8 * S); y += SLH + 6 * S; }   /* 4.0.34: 줄이 많아 작은 글꼴 */
        }
        break;
    }
    case 1: {                                           /* 키보드: 누른 키 보기 */
        y += ui_section(x, y, w, T(S_DG_K_LAST));
        uint32_t ch = LH * 2;
        if (dg_key >= 0) {
            char nm[48] = "";
            int vk = key_vk(dg_key);
            if (vk) combo_name(vk, dg_key_mods, nm, sizeof nm); else copy_str(nm, sizeof nm, "?");
            uint32_t cw = text_f(F, S * 2, 0, 0, nm, 0, 0, 0, 0) + 40 * S;
            ui_rrect(x, y, cw, ch, 8 * S, C_ACC2);
            text_f(F, S * 2, x + 20 * S, y + (ch - (uint32_t)F->height * S * 2) / 2, nm, 15, 0xFF, 0, 1);
            char sc[48] = "scan ";
            static const char hx[] = "0123456789ABCDEF";
            if (dg_key >= 0x80) str_append(sc, sizeof sc, "E0 ");
            char h2[3] = { hx[(dg_key & 0x7F) >> 4], hx[dg_key & 15], 0 };
            str_append(sc, sizeof sc, h2);
            str_append(sc, sizeof sc, "   #"); num_append(sc, sizeof sc, dg_key_n, 0, ' ');
            text_clip(x + cw + 20 * S, y + (ch - LH) / 2, sc, C_MUTED, 0xFF, w - cw - 20 * S);
        } else {
            ui_rrect(x, y, w, ch, 8 * S, C_HEAD);
            text_clip(x + 20 * S, y + (ch - LH) / 2, T(S_DG_K_NOTE), C_WARN, 0xFF, w - 40 * S);
        }
        y += ch + 12 * S;
        if (dg_key >= 0) { small_ell(x, y, T(S_DG_K_NOTE), C_MUTED, 0xFF, w); y += SLH + 8 * S; }
        dg_lines(x, y, w, bottom, 1, T(S_DG_DEVICES));
        break;
    }
    case 2: {                                           /* 소리 (2.8.1 소리 진단) */
        int tone = (int32_t)(tone_until - P.ms()) > 0;
        char t[64] = "";
        num_append(t, sizeof t, (uint32_t)volume, 0, ' ');
        str_append(t, sizeof t, muted ? " % (mute)" : " %");
        if (tone) str_append(t, sizeof t, "   TEST TONE");
        y += info_line(x, y, w, "volume", t, muted ? C_WARN : tone ? C_OK : C_TEXT);
        uint32_t bw = w / 2, k = bw * (uint32_t)volume / 100;
        ui_rrect(x + w / 4, y, bw, 4 * S, 2 * S, C_LINE);
        if (k) ui_rrect(x + w / 4, y, k, 4 * S, 2 * S, tone ? C_OK : C_ACC);
        y += 16 * S;
        y += info_line(x, y, w, "sound", snd_status, C_TEXT);
        {   /* 3.0.4: 누를 수 있는 단추 두 개 — 시험음, 소리 장치 다시 찾기 */
            uint32_t bh = LH + 22 * S, bx = x, gap = 16 * S;
            const char *lab[2] = { tone ? T(S_DG_S_PLAYING) : T(S_DG_S_TONE), T(S_DG_S_RESCAN) };
            const char *key[2] = { "T", "R" };
            static const int sc[2] = { 0x14, 0x13 };
            y += 6 * S;
            for (int i = 0; i < 2; i++) {
                uint32_t kw = text_w(key[i]) + 16 * S, lw = text_w(lab[i]);
                if (i == 0) { uint32_t a = text_w(T(S_DG_S_TONE)), b2 = text_w(T(S_DG_S_PLAYING)); lw = a > b2 ? a : b2; }
                uint32_t bw = kw + lw + 50 * S;
                int hot = i == 0 && tone;
                ui_rrect(bx, y, bw, bh, 8 * S, hot ? C_OK : C_ACC2);
                ui_rrect(bx + 12 * S, y + (bh - LH - 4 * S) / 2, kw, LH + 4 * S, 4 * S, hot ? 15 : C_CHIP);
                text_clip(bx + 20 * S, ui_ty(y, bh), key[i], hot ? C_OK : C_TEXT, 0xFF, 0);
                text_clip(bx + kw + 26 * S, ui_ty(y, bh), lab[i], 15, 0xFF, 0);
                hit_add(hc_key, sc[i], 0, 0, sc[i], bx, y, bw, bh);
                bx += bw + gap;
            }
            y += bh + 14 * S;
        }
        uint32_t sb = bottom - SLH - 12 * S;
        uint32_t t0 = P.ms();
       
        y = dg_lines(x, y, w, sb, 2, "HD Audio");
        uint32_t t1 = P.ms();
       
        static char lines[40][64];
        static int snd_n; static uint32_t snd_at;          /* 코덱 진단은 0.5초마다만 (매 프레임 코덱 명령 수십 개를 보내지 않게) */
        if (!snd_at || P.ms() - snd_at >= 500) { snd_n = P.sound_diag ? P.sound_diag(lines, 40) : 0; snd_at = P.ms() | 1; }
        int n = snd_n;
        uint32_t t2 = P.ms();
       
        if (t1 - t0 > dg_t_info) dg_t_info = t1 - t0;
        if (t2 - t1 > dg_t_snd) dg_t_snd = t2 - t1;
        if (n) y += 6 * S + ui_section(x, y + 6 * S, w, "Codec");
        for (int i = 0; i < n && y + LH < sb; i++) y += info_line(x, y, w, 0, lines[i], C_TEXT);
        small_ell(x, bottom - SLH - 4 * S, T(S_SOUND_DIAG_NOTE), C_WARN, 0xFF, w);
       
        break;
    }
    case 3: {                                           /* 마우스: 연결·신호·시험 칸 */
        int conn = mouse_count > 0;
        uint32_t rh = LH + 16 * S;
        ui_rrect(x, y, w, rh, 6 * S, C_HEAD);
        ui_rrect(x + 12 * S, y + (rh - LH / 2) / 2, LH / 2, LH / 2, LH / 4, conn ? C_OK : C_BAD);
        char st[96] = "";
        str_append(st, sizeof st, T(S_DG_STATE)); str_append(st, sizeof st, ": ");
        str_append(st, sizeof st, T(conn ? S_DG_M_CONN : S_DG_M_NONE));
        if (conn && mouse_name[0]) { str_append(st, sizeof st, "  ·  "); str_append(st, sizeof st, mouse_name); }
        text_clip(x + 24 * S + LH / 2, ui_ty(y, rh), st, C_TEXT, 0xFF, w - LH - 40 * S);
        y += rh + 8 * S;
        int live = dg_events && P.ms() - dg_last_ev < 1500;
        ui_rrect(x, y, w, rh, 6 * S, C_HEAD);
        ui_rrect(x + 12 * S, y + (rh - LH / 2) / 2, LH / 2, LH / 2, LH / 4, live ? C_OK : dg_events ? C_ACC : C_FAINT);
        char sg[96] = "";
        str_append(sg, sizeof sg, T(S_DG_M_SIG)); str_append(sg, sizeof sg, ": ");
        str_append(sg, sizeof sg, T(dg_events ? S_DG_M_GOT : S_DG_M_WAIT));
        if (dg_events) { str_append(sg, sizeof sg, "  ("); num_append(sg, sizeof sg, dg_events, 0, ' '); str_append(sg, sizeof sg, ")"); }
        text_clip(x + 24 * S + LH / 2, ui_ty(y, rh), sg, C_TEXT, 0xFF, w - LH - 40 * S);
        y += rh + 8 * S;
        if (P.mouse_driver) {                           /* 3.0.4: USB 마우스를 읽는 길 */
            char dv[160] = "";
            str_append(dv, sizeof dv, T(S_DG_M_DRV)); str_append(dv, sizeof dv, ": ");
            str_append(dv, sizeof dv, T(mouse_own == 2 ? S_DG_M_DRV_SYNC : mouse_own ? S_DG_M_DRV_OWN : S_DG_M_DRV_FW));
            small_ell(x + 12 * S, y, dv, C_MUTED, 0xFF, w - 24 * S);
            y += SLH + 10 * S;
        }
        /* 시험 칸: 점이 마우스를 따라감, 버튼 L M R, 휠 */
        uint32_t bh = (bottom - y) / 3, bw = w / 2;
        if (bh > 160 * S) bh = 160 * S;
        if (bh < LH * 3) bh = LH * 3;
        y += ui_section(x, y, w, T(S_DG_M_TEST));
        ui_rframe(x, y, bw, bh, 8 * S, C_LINE, C_FIELD);
        int hw = (int)bw / 2 - (int)(8 * S), hh = (int)bh / 2 - (int)(8 * S);
        if (dg_mx > hw) dg_mx = hw;
        if (dg_mx < -hw) dg_mx = -hw;
        if (dg_my > hh) dg_my = hh;
        if (dg_my < -hh) dg_my = -hh;
        fe_fill(x + bw / 2, y + 6 * S, S, bh - 12 * S, C_LINE);
        fe_fill(x + 6 * S, y + bh / 2, bw - 12 * S, S, C_LINE);
        uint32_t dd = 10 * S, cx = (uint32_t)((int)(x + bw / 2) + dg_mx), cy = (uint32_t)((int)(y + bh / 2) + dg_my);
        ui_rrect(cx - dd / 2, cy - dd / 2, dd, dd, dd / 2, live ? C_OK : C_WARN);
        uint32_t px = x + bw + 24 * S, py = y + 4 * S;
        text_f(SF, 1, px, py, T(S_DG_M_BTN), C_MUTED, 0xFF, 0, 1);
        py += SLH + 8 * S;
        static const char *const bn[3] = { "L", "M", "R" };
        static const int bb[3] = { 1, 4, 2 };
        for (int i = 0; i < 3; i++) {
            uint32_t kw = LH * 2;
            ui_rrect(px + (uint32_t)i * (kw + 10 * S), py, kw, kw, 8 * S, (dg_btn & bb[i]) ? C_OK : C_CHIP);
            text_clip(px + (uint32_t)i * (kw + 10 * S) + (kw - text_w(bn[i])) / 2, py + (kw - LH) / 2, bn[i], (dg_btn & bb[i]) ? 15 : C_TEXT, 0xFF, 0);
        }
        py += LH * 2 + 16 * S;
        text_f(SF, 1, px, py, T(S_DG_M_WHEEL), C_MUTED, 0xFF, 0, 1);
        py += SLH + 8 * S;
        char wv[24] = "";
        if (dg_wheel < 0) str_append(wv, sizeof wv, "-");
        num_append(wv, sizeof wv, (uint32_t)(dg_wheel < 0 ? -dg_wheel : dg_wheel), 0, ' ');
        text_clip(px, py, wv, C_TEXT, 0xFF, 0);
        y += bh + 8 * S;
        y = dg_lines(x, y, w, bottom - SLH * 2 - 16 * S, 3, T(S_DG_DEVICES));
        small_ell(x, bottom - SLH * 2 - 10 * S, T(S_DG_M_NOTE), C_WARN, 0xFF, w);
        {   /* 레거시 부팅 안내 */
            static char l1[2][64];
            if (P.info && P.info(l1, 1) > 0 && dg_has(l1[0], "legacy")) small_ell(x, bottom - SLH - 4 * S, T(S_DG_M_LEGACY), C_MUTED, 0xFF, w);
        }
        break;
    }
    case 4: {                                           /* 3.8.1 조이스틱: 축 · 방향 스위치 · 버튼 · MSX로 들어가는 값 */
        char nm[32] = "";
        int n_pad = P.pad_view ? P.pad_view(dg_jpad, &dg_pv, nm, sizeof nm) : -1;
        if (n_pad < 0) {
            ui_rrect(x, y, w, LH + 14 * S, 6 * S, C_HEAD);
            text_clip(x + 12 * S, ui_ty(y, LH + 14 * S), T(S_DG_J_NONE), C_WARN, 0xFF, w - 24 * S);
            break;
        }
        char ttl[64] = "";
        str_append(ttl, sizeof ttl, nm); str_append(ttl, sizeof ttl, " #"); num_append(ttl, sizeof ttl, (uint32_t)dg_jpad + 1, 0, ' ');
        y += ui_section(x, y, w, ttl);
        if (n_pad == 0) { small_ell(x + 4 * S, y, T(S_DG_J_WAIT), C_MUTED, 0xFF, w - 8 * S); y += SLH + 8 * S; }
        const PadView *v = &dg_pv;
        uint32_t sq = w / 3;
        if (sq > bottom - y - (SLH + 8 * S)) sq = bottom - y - (SLH + 8 * S);
        if (sq < LH * 4) sq = LH * 4;
        /* 왼쪽: 축 시험 칸 */
        ui_rframe(x, y, sq, sq, 8 * S, C_LINE, C_FIELD);
        fe_fill(x + sq / 2, y + 6 * S, S, sq - 12 * S, C_LINE);
        fe_fill(x + 6 * S, y + sq / 2, sq - 12 * S, S, C_LINE);
        if (n_pad > 0) {
            if (v->x < dg_jmin_x) dg_jmin_x = v->x;
            if (v->x > dg_jmax_x) dg_jmax_x = v->x;
            if (v->y < dg_jmin_y) dg_jmin_y = v->y;
            if (v->y > dg_jmax_y) dg_jmax_y = v->y;
        }
        int xr = v->xmax - v->xmin, yr = v->ymax - v->ymin;
        int nx = 0, ny = 0;                              /* -1000 ~ 1000 */
        if (xr > 0) nx = (int)(((int64_t)(v->x - v->xmin) * 2000) / xr) - 1000;
        if (yr > 0) ny = (int)(((int64_t)(v->y - v->ymin) * 2000) / yr) - 1000;
        uint32_t dd = 12 * S, half = sq / 2 - 10 * S;
        uint32_t cx = (uint32_t)((int)(x + sq / 2) + nx * (int)half / 1000), cy = (uint32_t)((int)(y + sq / 2) + ny * (int)half / 1000);
        ui_rrect(cx - dd / 2, cy - dd / 2, dd, dd, dd / 2, (nx || ny || v->hat >= 0) ? C_OK : C_ACC2);
        /* 오른쪽 */
        uint32_t px = x + sq + 24 * S, rw = w - sq - 24 * S, py = y;
        py += ui_section(px, py, rw, T(S_DG_J_AXIS));
        char t[64] = "X ";
        if (v->x < 0) str_append(t, sizeof t, "-");
        num_append(t, sizeof t, (uint32_t)(v->x < 0 ? -v->x : v->x), 0, ' ');
        str_append(t, sizeof t, "    Y ");
        if (v->y < 0) str_append(t, sizeof t, "-");
        num_append(t, sizeof t, (uint32_t)(v->y < 0 ? -v->y : v->y), 0, ' ');
        if (xr > 0 || yr > 0) { str_append(t, sizeof t, "   ("); num_append(t, sizeof t, (uint32_t)(xr > 0 ? xr : yr), 0, ' '); str_append(t, sizeof t, ")"); }
        text_clip(px + 4 * S, py, t, C_TEXT, 0xFF, rw - 8 * S);
        py += LH + 8 * S;
        py += ui_section(px, py, rw, T(S_DG_J_HAT));
        {   /* 방향 스위치 8방향을 십자 모양 칸 네 개 + 모서리로 */
            static const char *const hn[8] = { "↑", "↑→", "→", "↓→", "↓", "↓←", "←", "↑←" };
            uint32_t kw = LH * 2;
            for (int i = 0; i < 8; i++) {
                uint32_t bx = px + 4 * S + (uint32_t)i * (kw + 6 * S);
                if (bx + kw > px + rw) break;
                ui_rrect(bx, py, kw, kw, 8 * S, v->hat == i ? C_OK : C_CHIP);
                text_clip(bx + (kw - text_w(hn[i])) / 2, py + (kw - LH) / 2, hn[i], v->hat == i ? 15 : C_MUTED, 0xFF, 0);
            }
            py += kw + 10 * S;
        }
        py += ui_section(px, py, rw, T(S_DG_J_BTN));
        {
            int nb = v->nbtn > 16 ? 16 : v->nbtn;
            uint32_t gap = 6 * S, kw = (rw - 8 * S - 7 * gap) / 8;
            if (kw > LH * 2) kw = LH * 2;
            for (int i = 0; i < nb; i++) {
                uint32_t bx = px + 4 * S + (uint32_t)(i & 7) * (kw + gap), by = py + (uint32_t)(i >> 3) * (kw + gap);
                int on = (v->btn >> i) & 1, seen = (dg_jbtn_seen >> i) & 1;
                ui_rrect(bx, by, kw, kw, 8 * S, on ? C_OK : seen ? C_ACC2 : C_CHIP);
                char bn[4] = ""; num_append(bn, sizeof bn, (uint32_t)i + 1, 0, ' ');
                text_clip(bx + (kw - text_w(bn)) / 2, by + (kw - LH) / 2, bn, on ? 15 : C_TEXT, 0xFF, 0);
            }
            py += (uint32_t)((nb + 7) / 8) * (kw + gap) + 6 * S;
        }
        py += ui_section(px, py, rw, T(S_DG_J_MSX));
        {
            static const StrId nid[8] = { S_DG_J_UP, S_DG_J_DOWN, S_DG_J_LEFT, S_DG_J_RIGHT, S_DG_J_UP, S_DG_J_UP, S_DG_J_UP, S_DG_J_UP };
            static const char *const mn[8] = { 0, 0, 0, 0, "A", "B", "Start", "Select" };
            uint32_t gap = 6 * S, kw = (rw - 8 * S - 7 * gap) / 8;
            int d = n_pad > 0 && v->dec > 0 ? v->dec : 0;
            for (int i = 0; i < 8; i++) {
                uint32_t bx = px + 4 * S + (uint32_t)(i & 3) * (kw * 2 + gap), by = py + (uint32_t)(i >> 2) * (LH * 2 + gap);
                ui_rrect(bx, by, kw * 2, LH * 2, 8 * S, (d >> i) & 1 ? C_OK : C_CHIP);
                const char *lab = mn[i] ? mn[i] : T(nid[i]);
                text_clip(bx + (kw * 2 - text_w(lab)) / 2, by + (LH * 2 - LH) / 2, lab, (d >> i) & 1 ? 15 : C_TEXT, 0xFF, kw * 2);
            }
        }
        small_ell(x, bottom - SLH - 4 * S, T(S_DG_J_NOTE), C_MUTED, 0xFF, w);
        break;
    }
    case 5: {                                           /* 3.8.7 터치패드: 어떤 길로 붙어 있는지 */
        ui_rrect(x, y, w, LH + 14 * S, 6 * S, C_HEAD);
        text_clip(x + 12 * S, ui_ty(y, LH + 14 * S), T(S_DG_TP_HINT), C_WARN, 0xFF, w - 24 * S);
        y += LH + 20 * S;
        y = dg_lines(x, y, w, bottom, 5, T(S_DG_TP_INFO));
        y += 6 * S + ui_section(x, y + 6 * S, w, T(S_DG_TP_PTR));
        char dn[64]; int on = 0, nd = 0;
        for (int k = 0; k < 8 && P.mouse_dev && P.mouse_dev(k, dn, sizeof dn, &on) && y + LH < bottom; k++, nd++) {
            char ln[96] = "";
            str_append(ln, sizeof ln, dn); str_append(ln, sizeof ln, on ? "   ON" : "   OFF");
            small_ell(x + 4 * S, y, ln, C_TEXT, 0xFF, w - 8 * S); y += SLH + 6 * S;
        }
        if (!nd) { small_ell(x + 4 * S, y, "-", C_MUTED, 0xFF, w - 8 * S); y += SLH + 6 * S; }
        break;
    }
    case 6: {                                           /* 화면: 속도·화면 갱신·vsync·화면 크기 (4.0.29) */
        { static int gdump; if (!gdump && P.gpu_try) { gdump = 1; P.gpu_try(0); } }   /* 4.0.34: Video 탭을 처음 열면 GPU_DIAG.TXT 저장 */
        int sk = dg_vs_off;
        char t[64] = "";
        num_append(t, sizeof t, (uint32_t)measured_speed, 0, ' '); str_append(t, sizeof t, " %   busy ");
        num_append(t, sizeof t, (uint32_t)measured_busy, 0, ' '); str_append(t, sizeof t, " %");
        y += info_line(x, y, w, "speed", t, C_TEXT);
        char t3[32] = ""; num_append(t3, sizeof t3, gap_show, 0, ' '); str_append(t3, sizeof t3, " ms");
        y += info_line(x, y, w, "frame gap max", t3, gap_show > 40 ? C_WARN : C_TEXT);
        y += info_line(x, y, w, "video", wc_status, C_TEXT);
        { if (gpu_sel < 0) gpu_sel = (P.gpu_try && P.gpu_try(-1) == 1) ? 1 : 0;      /* 4.0.58: 처음엔 Intel 그래픽만 있으면 Intel */
          y += info_line(x, y, w, "HDMI target", gpu_sel ? "Intel   (V: AMD/Intel, Enter: on/off, A: sound diag, S: HDMI audio)" : "AMD   (V: AMD/Intel, Enter: run)", C_TEXT); }
        { char pt[160]; pf_text(pt, sizeof pt, 0); y += info_line(x, y, w, "time share", pt, C_TEXT); pf_text(pt, sizeof pt, 1); y += info_line(x, y, w, "worst/s", pt, C_TEXT); }
        {   /* 8.0.22: 화면 맞추기 시점(←/→ 로 바꿈)과 복사 때 빔 줄 위치를 탭 위쪽에 — 전엔 아래 목록에 섞여 화면에 안 나왔음 */
            static char sl2[80][64];
            int sn2 = P.info ? P.info(sl2, 80) : 0, shown = 0;
            for (int i = 0; i < sn2; i++) {
                const char *l = sl2[i];
                if (!strncmp(l, "screen sync lines ", 18)) { y += info_line(x, y, w, "sync lines  (<- ->)", l + 18, C_ACC); shown = 1; }
                else if (!strncmp(l, "copy ", 5)) y += info_line(x, y, w, "copy beam", l + 5, C_TEXT);
            }
            if (!shown) y += info_line(x, y, w, "sync lines  (<- ->)", "vsync off", C_MUTED);
        }
        if (P.video_diag) {                              /* 4.0.34: 화면 출력(모니터) 목록 */
            static char vl[40][64];
            int vn = P.video_diag(vl, 40);
            y += 6 * S + ui_section(x, y + 6 * S, w, "Video outputs");
            for (int i = 0; i < vn && y + SLH < bottom; i++) { if (sk > 0) { sk--; continue; } small_ell(x + 4 * S, y, vl[i], C_TEXT, 0xFF, w - 8 * S); y += SLH + 2 * S; }
        }
        {
            static char sl[80][64];
            int sn = P.info ? P.info(sl, 80) : 0;
            for (int i = 0; i < sn && y + LH < bottom; i++) if (sl[i][0] && dg_kind(sl[i]) == 4) { if (sk > 0) { sk--; continue; } small_ell(x + 4 * S, y, sl[i], C_TEXT, 0xFF, w - 8 * S); y += SLH + 2 * S; }   /* 4.0.34: 작은 글꼴로 amd hpd·BAR4/5 줄까지 */
        }
        break;
    }
    case 8: dg_color_overview(x, y, w, bottom); break;
    case DG_SW: {                                       /* 8.0.30 스위치: 진단용 USB 저장 켜기/끄기 (↑↓ 고르기, Enter·누르기 바꿈) */
        y += ui_section(x, y, w, lang == 1 ? "Diagnostic files written to USB" : lang == 2 ? "USB に書く診断ファイル" : "진단용으로 USB 에 쓰는 파일");
        /* 8.0.95: 작은 글씨 + 스크롤 (↑↓ 로 고르면 고른 줄이 늘 보이게 위/아래로 밀림). 스위치가 많아져도 화면에 다 들어감 */
        uint32_t rh = SLH * 2 + 14 * S, gap = 4 * S;
        int vis = (int)((bottom > y ? bottom - y : 0) / (rh + gap));
        if (vis < 1) vis = 1;
        if (vis > DG_SWN) vis = DG_SWN;
        if (dg_sw_sel < dg_sw_off) dg_sw_off = dg_sw_sel;
        if (dg_sw_sel >= dg_sw_off + vis) dg_sw_off = dg_sw_sel - vis + 1;
        if (dg_sw_off > DG_SWN - vis) dg_sw_off = DG_SWN - vis;
        if (dg_sw_off < 0) dg_sw_off = 0;
        for (int i = dg_sw_off; i < DG_SWN && i < dg_sw_off + vis; i++) {
            int on = *dg_sw[i].flag;
            ui_rrect(x, y, w, rh, 6 * S, i == dg_sw_sel ? C_ACC2 : C_HEAD);
            uint32_t cw = 44 * S, ch = SLH + 8 * S;
            ui_rrect(x + 12 * S, y + (rh - ch) / 2, cw, ch, 5 * S, on ? C_OK : C_LINE);
            small_ell(x + 12 * S + (cw - (on ? 14 * S : 22 * S)) / 2, y + (rh - SLH) / 2, on ? "ON" : "OFF", on ? 15 : C_MUTED, 0xFF, cw);
            uint32_t tx = x + 12 * S + cw + 14 * S;
            { char nm[200]; nm[0] = 0; str_append(nm, sizeof nm, dg_sw[i].key); str_append(nm, sizeof nm, "   →  "); str_append(nm, sizeof nm, dg_sw[i].file); small_ell(tx, y + 5 * S, nm, C_TEXT, 0xFF, x + w - tx - 8 * S); }   /* 8.0.134: 스위치 이름 → 쓰는 파일 */
            small_ell(tx, y + 5 * S + SLH + 2 * S, lang == 1 || lang == 2 ? dg_sw[i].en : dg_sw[i].ko, i == dg_sw_sel ? C_TEXT : C_MUTED, 0xFF, x + w - tx - 8 * S);
            hit_add(hc_dgsw, i, 0, 0, 0, x, y, w, rh);
            y += rh + gap;
        }
        if (DG_SWN > vis) {                             /* 스크롤 표시: 위/아래에 더 있음 + 쪽 위치 */
            char sc[40]; sc[0] = 0;
            str_append(sc, sizeof sc, dg_sw_off > 0 ? "^ " : "  ");
            num_append(sc, sizeof sc, (uint32_t)(dg_sw_sel + 1), 0, ' '); str_append(sc, sizeof sc, " / "); num_append(sc, sizeof sc, DG_SWN, 0, ' ');
            str_append(sc, sizeof sc, dg_sw_off + vis < DG_SWN ? " v" : "");
            small_ell(x + w - 120 * S, y, sc, C_MUTED, 0xFF, 120 * S);
        }
        break;
    }
    case DG_SUM: {                                      /* 5.2.26 요약: 시험 PC(풀다운으로 고르기) + 영역마다 정상·주의·실패·진단 안 됨 (LOG\\DIAG.TXT 의 SUM 줄과 같음) */
        dg_refresh(0);
        {   /* 시험 PC */
            char v[160] = "";
            if (dg_pc_i >= 0) { const DiagPc *pc = diag_pc(dg_pc_i); { str_append(v, sizeof v, "#"); num_append(v, sizeof v, (uint32_t)pc->pc, 0, ' '); str_append(v, sizeof v, " "); } str_append(v, sizeof v, pc->name); }
            else str_append(v, sizeof v, lang == 1 ? "not in list" : lang == 2 ? "リストにない" : "목록에 없음");
            str_append(v, sizeof v, dg_pc_isauto ? (lang == 1 ? "  (auto)" : lang == 2 ? "  (自動)" : "  (자동)") : (lang == 1 ? "  (chosen)" : lang == 2 ? "  (選択)" : "  (고름)"));
            str_append(v, sizeof v, "   ▼");
            uint32_t rh = LH + 14 * S;
            ui_rrect(x, y, w, rh, 6 * S, C_HEAD);
            hit_add(hc_dgpc, 0, 0, 0, 0, x, y, w, rh);
            dg_pc_dd_x = x + w / 5; dg_pc_dd_y = y + rh; dg_pc_dd_w = w - w / 5;
            text_clip(x + 12 * S, ui_ty(y, rh), lang == 1 ? "Test PC" : lang == 2 ? "テストPC" : "시험 PC", C_MUTED, 0xFF, w / 5);
            text_clip(x + w / 5, ui_ty(y, rh), v, C_TEXT, 0xFF, w - w / 5 - 12 * S);
            y += rh + 8 * S;
            if (dg_pc_i >= 0) { small_ell(x + 4 * S, y, diag_pc(dg_pc_i)->note, C_MUTED, 0xFF, w - 8 * S); y += SLH + 8 * S; }
        }
        for (int a = 0; a < DA_N && y + LH + 10 * S < bottom; a++) y += dg_verdict_row(x, y, w, a);
        y += 8 * S;
        int any = 0;
        for (int i = 0; i < dg_sn && y + SLH < bottom; i++) if (dg_sl[i][0] == 'S' && dg_sl[i][1] == 'M' && dg_sl[i][2] == 'B') {
            if (!any) { y += ui_section(x, y, w, "SMBIOS"); any = 1; }
            small_ell(x + 4 * S, y, dg_sl[i] + 7, C_TEXT, 0xFF, w - 8 * S); y += SLH + 6 * S;
        }
        small_ell(x, bottom - SLH, lang == 1 ? "Everything is saved to USB LOG\\DIAG.TXT (10 s after start, on tab change)" : lang == 2 ? "すべて USB LOG\\DIAG.TXT に保存 (起動10秒後・タブ切替時)" : "모든 내용은 USB LOG\\DIAG.TXT 에 저장 (켠 뒤 10초·탭을 바꿀 때)", C_MUTED, 0xFF, w);
        break;
    }
    case DG_LAN: {                                      /* 8.0.130: 유선 네트워크 (읽기 전용) — 네트워크 줄 중 유선·이더넷·USB 랜 줄만. WiFi 탭은 그대로 */
        y += ui_section(x, y, w, "LAN");
        static char ll[80][64];
        int ln = P.info ? P.info(ll, 80) : 0, shown = 0;
        for (int i = 0; i < ln && y + SLH < bottom; i++) {
            if (!ll[i][0] || dg_kind(ll[i]) != 7) continue;
            const char *c = ll[i]; int hit = 0;
            for (; *c && !hit; c++) {
                if ((c[0] == 'w' && c[1] == 'i' && c[2] == 'r' && c[3] == 'e' && c[4] == 'd') || (c[0] == 'e' && c[1] == 't' && c[2] == 'h' && c[3] == 'e' && c[4] == 'r') ||
                    (c[0] == 'l' && c[1] == 'a' && c[2] == 'n' && (c[3] == ' ' || c[3] == '=' || !c[3])) || (c[0] == 'r' && c[1] == '8' && c[2] == '1' && c[3] == '5') || (c[0] == 'a' && c[1] == 's' && c[2] == 'i' && c[3] == 'x')) hit = 1;
            }
            if (!hit) continue;
            small_ell(x + 4 * S, y, ll[i], C_TEXT, 0xFF, w - 8 * S); y += SLH + 6 * S; shown++;
        }
        if (!shown) small_ell(x + 4 * S, y, lang == 1 ? "No wired network adapter found" : lang == 2 ? "有線ネットワークが見つかりません" : "유선 네트워크 장치를 찾지 못했습니다", C_MUTED, 0xFF, w - 8 * S);
        break;
    }
    case 7: {                                           /* 4.0.34: 무선랜 (PCI 정보, 읽기 전용) */
        y += ui_section(x, y, w, "WiFi");
        static char wl[80][64];
        int wn = P.info ? P.info(wl, 80) : 0;
        for (int i = 0; i < wn && y + SLH < bottom; i++) if (wl[i][0] && dg_kind(wl[i]) == 7) { small_ell(x + 4 * S, y, wl[i], C_TEXT, 0xFF, w - 8 * S); y += SLH + 6 * S; }
        break;
    }
    }
    if (dd_on && dd_id == 4000) dd_draw_at(dg_pc_dd_x, dg_pc_dd_y, dg_pc_dd_w, bottom);   /* 5.2.26 시험 PC 풀다운 */
    static const StrId dk[DG_TABS] = { S_DG_KEYS_U, S_DG_KEYS_K, S_DG_KEYS, S_DG_KEYS_M, S_DG_KEYS_J, S_DG_KEYS_T, S_DG_KEYS_U, S_DG_KEYS_U, S_DG_KEYS_U, S_DG_KEYS_U, S_DG_KEYS_U, S_DG_KEYS_U };
    ui_cmdbar(o.x + S, dlg_cmd_y(), o.w - 2 * S, diag_tab == DG_SW ? (lang == 1 ? "Up/Down Select   Enter On/Off   Tab Tab   1~= - Tab   Esc Close" : lang == 2 ? "↑↓ 選ぶ   Enter オン/オフ   Tab タブ   1~0 - タブ   Esc 閉じる" : "↑↓ 고르기   Enter 켬/끔   Tab 탭   1~0 - 탭   Esc 닫기") : diag_tab == DG_SUM ? (lang == 1 ? "Tab Tab   1~0 Tab   Enter Choose test PC   Esc Close" : lang == 2 ? "Tab タブ   1~0 タブ   Enter テストPCを選ぶ   Esc 閉じる" : "Tab 탭   1~0 탭   Enter 시험 PC 고르기   Esc 닫기") : T(dk[diag_tab]));
}

static void diag_key(int key)
{
    menu_dirty = 1;
    if (dd_on && dd_id == 4000) { dd_key_event(key); return; }   /* 5.2.26 시험 PC 풀다운 */
    if (diag_tab == 8 && dg_col_page > 0) {              /* 색 시험 전체 화면: Enter·누르기 = 다음 색, 끝나면 개요, Esc = 개요 */
        if (key == 0x01) dg_col_page = 0;
        else if (key == 0x1C || key == 0x9C || key == 0x39) dg_col_page = (dg_col_page + 1) % DG_COL_PAGES;
        full_redraw(); return;
    }
    if (key == 0x01) { dialog_back(); return; }
    if (key == 0x0F) { diag_tab = dg_order[(dg_pos(diag_tab) + ((mods & 0x03) ? DG_TABS - 1 : 1)) % DG_TABS]; full_redraw(); dg_save_due = P.ms() + 1500; return; }
    if (key >= 0x02 && key <= 0x0D && (diag_tab != 1 || ui_pressing)) { diag_tab = dg_order[key - 0x02]; dg_col_page = 0; full_redraw(); dg_save_due = P.ms() + 1500; return; }
    if (diag_tab == DG_SW) {
        if (key == 0xC8 && dg_sw_sel > 0) { dg_sw_sel--; full_redraw(); }
        else if (key == 0xD0 && dg_sw_sel < DG_SWN - 1) { dg_sw_sel++; full_redraw(); }
        else if (key == 0xC9) { dg_sw_sel = dg_sw_sel > 4 ? dg_sw_sel - 5 : 0; full_redraw(); }                    /* PgUp */
        else if (key == 0xD1) { dg_sw_sel = dg_sw_sel + 5 < DG_SWN ? dg_sw_sel + 5 : DG_SWN - 1; full_redraw(); }   /* PgDn */
        else if (key == 0x1C || key == 0x9C || key == 0x39) dg_sw_toggle(dg_sw_sel);
        return;
    }
    if (diag_tab == 8 && (key == 0x1C || key == 0x9C || key == 0x39)) { dg_col_page = 1; full_redraw(); return; }
    if (diag_tab == DG_SUM && (key == 0x1C || key == 0x9C || key == 0x39)) { dg_pc_dd_open(); return; }   /* 시험 PC 는 풀다운으로 고름 (Enter·누르기) */
    if (diag_tab == 1) {                                /* 키보드 시험: 숫자 키도 보여 줌 (탭은 Tab으로) */
        dg_key = key; dg_key_mods = mods; dg_key_n++;
        return;
    }
    if (diag_tab == 2) {
        if (key == 0x14) tone_until = P.ms() + 1000;
        else if (key == 0x22) { if (P.snd_gpio && P.snd_gpio() >= 0) tone_until = P.ms() + 1500; }   /* G = 코덱 GPIO 값을 다음으로 돌리고 시험음 (진단 소리 탭) */
        else if (key == 0x13 && P.audio_select) { if (P.audio_select(audio_out, snd_status, sizeof snd_status)) P.audio_select(0, snd_status, sizeof snd_status); dg_save_due = P.ms() + 500; }   /* 다시 찾은 결과도 LOG */
        return;
    }
    if (diag_tab == 6) {
        if (key == 0xC8 && dg_vs_off > 0) { dg_vs_off--; full_redraw(); return; }       /* ↑ */
        if (key == 0xD0 && dg_vs_off < 40) { dg_vs_off++; full_redraw(); return; }      /* ↓ */
        if (key == 0x1F && P.gpu_try) { int r = P.gpu_try(4); toast(r ? "HDMI audio ON (see LOG)" : "HDMI audio OFF/failed", 0); full_redraw(); return; }   /* S: HDMI 소리 그래픽 쪽 (4.0.65) */
        if (key == 0x1E && P.gpu_try) { P.gpu_try(3); toast("HDA_DIAG.TXT saved (LOG)", 0); full_redraw(); return; }   /* A: HDMI 소리 진단 (4.0.62) */
        if (key == 0x2F) { gpu_sel = gpu_sel > 0 ? 0 : 1; full_redraw(); return; }          /* V: HDMI 시험 대상 AMD/Intel 고르기 (4.0.58) */
        if ((key == 0x1C || key == 0x9C || key == 0x22) && P.gpu_try) { P.gpu_try(gpu_sel > 0 ? 2 : 1); full_redraw(); return; }   /* Enter: GPU HDMI 실험 (4.0.34 3d-1) */
        if (P.vs_adj && (key == 0xCB || key == 0xCD)) { int v = P.vs_adj(key == 0xCD ? 8 : -8, 0); vs_pc_store(v); full_redraw(); } return;   /* 8.0.22: 바꾼 값을 이 PC 번호로 ini 에 저장 */
    }   /* 4.0.29 화면 맞추기 시점 */
    if (diag_tab == 4) {                                /* 조이스틱: R = 눌러 본 버튼 지움, F = 다음 조이스틱 */
        if (key == 0x13) { dg_jbtn_seen = 0; }
        else if (key == 0x21) { dg_jpad++; dg_jbtn_seen = 0; char nm[8]; PadView t; if (!P.pad_view || P.pad_view(dg_jpad, &t, nm, sizeof nm) < 0) dg_jpad = 0; }
        return;
    }
    if (diag_tab == 3 && (key == 0x13)) { dg_mx = dg_my = dg_wheel = 0; dg_events = 0; }   /* R: 시험 칸 지우기 */
    if (diag_tab == 3 && key == 0x21 && P.mouse_driver) {   /* F: USB 마우스 드라이버 바꾸기 (3.0.4) */
        mouse_own = P.mouse_driver((mouse_own + 1) % 3);
        dg_mx = dg_my = dg_wheel = 0; dg_events = 0;
        settings_changed();
        full_redraw();
    }
}

/* ================================================================== */
/* 4.0: 끝내기·PC 다시 시작 확인 (dialog 15)                            */
/* ================================================================== */
static void draw_power_ask(void)
{
    UiRect o;
    UiRect b = ui_full_card(T(pq_act == A_EXIT ? S_EXIT : S_REBOOT_PC), 0, 0, &o);
    hit_add(hc_none, 0, 0, 0, 0, o.x, o.y, o.w, o.h);
    const char *q = T(pq_act == A_EXIT ? S_PQ_EXIT : S_PQ_REBOOT), *nt = T(S_PQ_NOTE);
    uint32_t cy = dlg_cmd_y(), y = b.y + 22 * S;
    uint32_t qw = text_w(q), nw = ui_sw(nt);
    uint32_t lim = b.w - 40 * S;
    if (qw > lim) qw = lim;
    if (nw > lim) nw = lim;
    text_clip(b.x + (b.w - qw) / 2, y, q, C_TEXT, 0xFF, lim);
    y += LH + 10 * S;
    small_ell(b.x + (b.w - nw) / 2, y, nt, C_MUTED, 0xFF, lim);
    uint32_t bh = LH + 18 * S, bw = 150 * S, gap = 24 * S, by = cy - bh - 22 * S;
    uint32_t bx = b.x + (b.w - 2 * bw - gap) / 2;
    for (int i = 0; i < 2; i++) {
        const char *lab = T(i == 0 ? S_PQ_YES : S_PQ_NO);
        uint32_t x = bx + (uint32_t)i * (bw + gap), sel = pq_sel == i;
        ui_rrect(x + 2 * S, by + 3 * S, bw, bh, bh / 2, C_SHADOW);
        ui_rframe(x, by, bw, bh, bh / 2, sel ? (i == 0 ? C_WARN : C_ACC) : C_LINE, sel ? C_ROWSEL : C_HEAD);
        uint32_t tw = text_w(lab); if (tw > bw - 16 * S) tw = bw - 16 * S;
        text_clip(x + (bw - tw) / 2, ui_ty(by, bh), lab, C_TEXT, 0xFF, bw - 16 * S);
        UiHit *h = hit_add(hc_sel, (intptr_t)&pq_sel, i, 1, i == 0 ? 0x15 : 0x31, x, by, bw, bh);
        (void)h;
    }
    ui_cmdbar(o.x + S, cy, o.w - 2 * S, T(S_PQ_KEYS));
}
