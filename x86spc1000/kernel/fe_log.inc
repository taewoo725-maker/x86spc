/* 만든이: KimTaeWoo
 * 도와준이: Lee.J.H
 * x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
 * fe_log.inc (8.0.129) - 분야별 상태 기록: 진단 판정(dg_sum)이 바뀔 때만 한 줄씩 LOG\<분야>.TXT 에 모아 씀.
 *   분야: USB · 마우스 · 조이스틱 · 터치패드 · WiFi · LAN · Color. (키보드·소리·화면은 예전 로그를 그 분야 스위치가 맡음)
 *   새 분야 = 아래 표에 한 줄. 스위치가 꺼져 있으면 아무것도 안 함. 연주·MSX 화면 중에는 쓰지 않음(USB 쓰기로 멈추지 않게) */
typedef struct { int la; int da; const char *file; const char *name; } LogSnap;
static const LogSnap log_snap[] = {
    { LA_USB,   DA_USB,   "0:\\LOG\\USB.TXT",      "USB" },
    { LA_MOUSE, DA_MOUSE, "0:\\LOG\\MOUSE.TXT",    "MOUSE" },
    { LA_JOY,   DA_PAD,   "0:\\LOG\\JOY.TXT",      "JOY" },
    { LA_TP,    DA_TP,    "0:\\LOG\\TOUCHPAD.TXT", "TOUCHPAD" },
    { LA_WIFI,  DA_NET,   "0:\\LOG\\WIFI.TXT",     "WIFI" },
    { LA_LAN,   DA_NET,   "0:\\LOG\\LAN.TXT",      "LAN" },
    { LA_COLOR, -1,       "0:\\LOG\\COLOR.TXT",    "COLOR" },     /* da = -1: 판정 대신 화면 색 깊이 */
};
#define LOGSNAP_N ((int)(sizeof log_snap / sizeof log_snap[0]))
#define LOGSNAP_MAX 3000
static char logsnap_buf[LOGSNAP_N][LOGSNAP_MAX + 1], logsnap_last[LOGSNAP_N][200];
static int logsnap_len[LOGSNAP_N], logsnap_dirty[LOGSNAP_N];
static void log_area_tick(uint32_t now)
{
    static uint32_t next_look, next_write;
    if (!P.write_file || (int32_t)(now - next_look) < 0) return;
    next_look = now + 1000;
    int any = 0; for (int i = 0; i < LOGSNAP_N; i++) if (log_area[log_snap[i].la]) any = 1;
    if (!any) return;
    dg_refresh(0);
    for (int i = 0; i < LOGSNAP_N; i++) {
        const LogSnap *s = &log_snap[i];
        if (!log_area[s->la]) continue;
        char v[200]; v[0] = 0;
        if (s->da >= 0) {
            const DiagSum *d = &dg_sum[s->da];
            str_append(v, sizeof v, dg_state_name(d->st)); str_append(v, sizeof v, " ");
            if (d->why[0]) { str_append(v, sizeof v, "["); str_append(v, sizeof v, d->why); str_append(v, sizeof v, "] "); }
            str_append(v, sizeof v, d->text);
        } else {
            str_append(v, sizeof v, "bpp "); num_append(v, sizeof v, (uint32_t)D.bpp, 0, ' ');
            str_append(v, sizeof v, P.dac_set ? " dac-set" : " no-dac"); str_append(v, sizeof v, dialog == 2 && diag_tab == 8 ? " color-tab-open" : "");
        }
        int same = 1; for (int k = 0; k < 199; k++) { if (v[k] != logsnap_last[i][k]) { same = 0; break; } if (!v[k]) break; }
        if (same) continue;
        for (int k = 0; k < 199; k++) { logsnap_last[i][k] = v[k]; if (!v[k]) break; }
        logsnap_last[i][199] = 0;
        char ln[260]; ln[0] = 0;
        str_append(ln, sizeof ln, "t="); num_append(ln, sizeof ln, now, 0, ' '); str_append(ln, sizeof ln, " "); str_append(ln, sizeof ln, v); str_append(ln, sizeof ln, "\r\n");
        int n = 0; while (ln[n]) n++;
        if (logsnap_len[i] + n > LOGSNAP_MAX) {                  /* 가득 차면 오래된 앞쪽 절반을 버림 */
            int half = logsnap_len[i] / 2; while (half < logsnap_len[i] && logsnap_buf[i][half - 1] != '\n') half++;
            for (int k = half; k < logsnap_len[i]; k++) logsnap_buf[i][k - half] = logsnap_buf[i][k];
            logsnap_len[i] -= half;
        }
        for (int k = 0; k < n; k++) logsnap_buf[i][logsnap_len[i]++] = ln[k];
        logsnap_dirty[i] = 1;
    }
    if ((int32_t)(now - next_write) < 0 || !ui_active() || live_ui() || !P.create) return;
    next_write = now + 3000;
    for (int i = 0; i < LOGSNAP_N; i++) {
        if (!logsnap_dirty[i]) continue;
        logsnap_dirty[i] = 0;
        static char ob[LOGSNAP_MAX + 300]; int q = 0;
        const char *h1 = "#LOG 1\r\n#prog=x86spc1000 ver=" SPCEMU_VERSION "\r\n#what=state of "; while (*h1) ob[q++] = *h1++;
        for (const char *c = log_snap[i].name; *c; c++) ob[q++] = *c;
        const char *h2 = " (a line is added only when the diagnosis changes)\r\n"; while (*h2) ob[q++] = *h2++;
        for (int k = 0; k < logsnap_len[i]; k++) ob[q++] = logsnap_buf[i][k];
        P.create("0:\\LOG", 1); P.create(log_snap[i].file, 0); P.write_file(log_snap[i].file, (const uint8_t *)ob, (uint32_t)q);
        break;                                                   /* 한 번에 파일 하나만 (USB 쓰기를 나눔) */
    }
}
