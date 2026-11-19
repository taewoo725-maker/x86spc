/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* fe_keyed.inc - 키 편집기 (대화 창 14). fe.c가 fe_tools.inc 다음에 포함한다.
 * 삼성 SPC-1000 본체 키보드 배치(F1~F5·방향키 위쪽, ESC 줄, CTRL 줄, SHIFT 줄, SPACE)에서 키를 고르고(방향 키·마우스) Enter → PC 키를 눌러 그 SPC 키로 정함.
 * 아래 판에 기본 PC 키와 바꾼 PC 키. 그 PC 키가 이미 다른 SPC 키로 정해져 있으면 묻는다(Enter 예 / Esc 아니오).
 * Del = 이 SPC 키로 정한 PC 키를 기본으로, F5 = 모두 기본. 바꾼 키는 노란 테두리, 누를 PC 키가 없는 키는 흐린 글자.
 * 키 코드 = 1 + 키보드 라인(0~9) * 8 + 비트 (docs/02_설계서 §19 매트릭스). 0xFF = SPC 로 보내지 않음.
 * 설정 파일 KeyRemap = PC 키(2자리 16진) + 값(2자리) 이어 붙임. PC Shift 두 개는 SPC Shift 로 고정(바꿀 수 없음). */

#define KC(r, b) (1 + (r) * 8 + (b))
/* 그림 칸 = 키 한 개 폭 8 칸. x, y(줄), w 는 칸 수. 실제 SPC-1000 키 배치: 맨 위 ESC·F1~F5·BREAK·IPL, 숫자 줄, QWERTY 줄, CTRL 줄, SHIFT 줄, 맨 아래 GRAPH·SPACE·방향키 */
typedef struct { uint8_t code, y; uint16_t x, w; const char *cap; } KmKey;
static int km_cols = 132, km_rows = 7;               /* 키 그림 크기(칸): X1 은 숫자패드 때문에 더 넓음 */
#define KM_COLS km_cols
#define KM_ROWS km_rows
static const KmKey km_tab1000[] = {
    { KC(5,1), 0, 0, 8, "F1" }, { KC(6,1), 0, 10, 8, "F2" }, { KC(7,1), 0, 20, 8, "F3" }, { KC(8,1), 0, 30, 8, "F4" }, { KC(9,1), 0, 40, 8, "F5" },
    { KC(9,0), 0, 70, 10, "IPL" },
    { KC(5,2), 0, 100, 8, "←" }, { KC(4,2), 0, 108, 8, "→" }, { KC(7,2), 0, 116, 8, "↑" }, { KC(8,2), 0, 124, 8, "↓" },
    { KC(1,7), 1, 8, 8, "1" }, { KC(2,7), 1, 16, 8, "2" }, { KC(3,7), 1, 24, 8, "3" }, { KC(4,7), 1, 32, 8, "4" }, { KC(5,7), 1, 40, 8, "5" },
    { KC(6,7), 1, 48, 8, "6" }, { KC(7,7), 1, 56, 8, "7" }, { KC(8,7), 1, 64, 8, "8" }, { KC(9,7), 1, 72, 8, "9" }, { KC(9,3), 1, 80, 8, "0" },
    { KC(9,2), 1, 88, 8, "-" }, { KC(1,0), 1, 96, 8, "^" }, { KC(4,3), 1, 104, 8, "₩" }, { KC(0,4), 1, 112, 14, "BREAK" },
    { KC(3,2), 2, 0, 10, "ESC" },
    { KC(1,6), 2, 12, 8, "Q" }, { KC(2,6), 2, 20, 8, "W" }, { KC(3,6), 2, 28, 8, "E" }, { KC(4,6), 2, 36, 8, "R" }, { KC(5,6), 2, 44, 8, "T" },
    { KC(6,6), 2, 52, 8, "Y" }, { KC(7,6), 2, 60, 8, "U" }, { KC(8,6), 2, 68, 8, "I" }, { KC(9,6), 2, 76, 8, "O" }, { KC(7,3), 2, 84, 8, "P" },
    { KC(6,2), 2, 92, 8, "@" }, { KC(3,3), 2, 100, 8, "[" }, { KC(3,0), 2, 108, 10, "INS/DEL" }, { KC(0,6), 2, 120, 12, "GRAPH" },
    { KC(0,2), 3, 0, 14, "CTRL" }, { KC(1,5), 3, 16, 8, "A" }, { KC(2,5), 3, 24, 8, "S" }, { KC(3,5), 3, 32, 8, "D" }, { KC(4,5), 3, 40, 8, "F" },
    { KC(5,5), 3, 48, 8, "G" }, { KC(6,5), 3, 56, 8, "H" }, { KC(7,5), 3, 64, 8, "J" }, { KC(8,5), 3, 72, 8, "K" }, { KC(9,5), 3, 80, 8, "L" },
    { KC(9,4), 3, 88, 8, ";" }, { KC(8,3), 3, 96, 8, ":" }, { KC(5,3), 3, 104, 8, "]" }, { KC(1,3), 3, 112, 20, "RETURN" },
    { KC(0,1), 4, 0, 18, "SHIFT" }, { KC(2,2), 4, 20, 8, "Z" }, { KC(6,3), 4, 28, 8, "X" }, { KC(1,4), 4, 36, 8, "C" }, { KC(2,4), 4, 44, 8, "V" },
    { KC(3,4), 4, 52, 8, "B" }, { KC(4,4), 4, 60, 8, "N" }, { KC(5,4), 4, 68, 8, "M" }, { KC(6,4), 4, 76, 8, "," }, { KC(7,4), 4, 84, 8, "." },
    { KC(8,4), 4, 92, 8, "/" }, { KC(0,1), 4, 102, 18, "SHIFT" },
    { KC(1,2), 5, 22, 64, "SPACE" },
    { 0xFF, 6, 0, 36, "SPC 로 보내지 않음" },
};
/* SPC-1500 키보드 (docs/08 §6.7 매트릭스 확인값): 맨 위 F1~F5·Break·한글·Home·Del·방향키, Esc+숫자 줄, Tab+QWERTY 줄, Ctrl 줄, Shift 줄, Caps·Graph·Space */
static const KmKey km_tab1500[] = {
    { KC(5,1), 0, 0, 8, "F1" }, { KC(6,1), 0, 10, 8, "F2" }, { KC(7,1), 0, 20, 8, "F3" }, { KC(8,1), 0, 30, 8, "F4" }, { KC(9,1), 0, 40, 8, "F5" },
    { KC(0,4), 0, 48, 14, "Break" }, { KC(9,0), 0, 64, 12, "한글" },
    { KC(4,3), 0, 78, 10, "Home" }, { KC(4,0), 0, 90, 8, "Del" },
    { KC(2,1), 0, 100, 8, "←" }, { KC(3,1), 0, 108, 8, "↑" }, { KC(4,1), 0, 116, 8, "↓" }, { KC(1,1), 0, 124, 8, "→" },
    { KC(3,2), 1, 0, 10, "Esc" },
    { KC(1,7), 1, 12, 8, "1" }, { KC(2,7), 1, 20, 8, "2" }, { KC(3,7), 1, 28, 8, "3" }, { KC(4,7), 1, 36, 8, "4" }, { KC(5,7), 1, 44, 8, "5" },
    { KC(6,7), 1, 52, 8, "6" }, { KC(7,7), 1, 60, 8, "7" }, { KC(8,7), 1, 68, 8, "8" }, { KC(9,7), 1, 76, 8, "9" }, { KC(9,3), 1, 84, 8, "0" },
    { KC(9,2), 1, 92, 8, "-" }, { KC(1,0), 1, 100, 8, "=" }, { KC(3,3), 1, 108, 8, "`" }, { KC(3,0), 1, 116, 16, "BS" },
    { KC(4,2), 2, 0, 12, "Tab" },
    { KC(1,6), 2, 14, 8, "Q" }, { KC(2,6), 2, 22, 8, "W" }, { KC(3,6), 2, 30, 8, "E" }, { KC(4,6), 2, 38, 8, "R" }, { KC(5,6), 2, 46, 8, "T" },
    { KC(6,6), 2, 54, 8, "Y" }, { KC(7,6), 2, 62, 8, "U" }, { KC(8,6), 2, 70, 8, "I" }, { KC(9,6), 2, 78, 8, "O" }, { KC(7,3), 2, 86, 8, "P" },
    { KC(6,2), 2, 94, 8, "[" }, { KC(2,3), 2, 102, 8, "]" }, { KC(0,5), 2, 110, 8, "\\" },
    { KC(0,2), 3, 0, 14, "Ctrl" }, { KC(1,5), 3, 16, 8, "A" }, { KC(2,5), 3, 24, 8, "S" }, { KC(3,5), 3, 32, 8, "D" }, { KC(4,5), 3, 40, 8, "F" },
    { KC(5,5), 3, 48, 8, "G" }, { KC(6,5), 3, 56, 8, "H" }, { KC(7,5), 3, 64, 8, "J" }, { KC(8,5), 3, 72, 8, "K" }, { KC(9,5), 3, 80, 8, "L" },
    { KC(9,4), 3, 88, 8, ";" }, { KC(8,3), 3, 96, 8, "'" }, { KC(1,3), 3, 104, 24, "Return" },
    { KC(0,1), 4, 0, 18, "Shift" }, { KC(2,2), 4, 20, 8, "Z" }, { KC(6,3), 4, 28, 8, "X" }, { KC(1,4), 4, 36, 8, "C" }, { KC(2,4), 4, 44, 8, "V" },
    { KC(3,4), 4, 52, 8, "B" }, { KC(4,4), 4, 60, 8, "N" }, { KC(5,4), 4, 68, 8, "M" }, { KC(6,4), 4, 76, 8, "," }, { KC(7,4), 4, 84, 8, "." },
    { KC(8,4), 4, 92, 8, "/" }, { KC(0,1), 4, 102, 18, "Shift" },
    { KC(2,0), 5, 0, 14, "Caps" }, { KC(0,6), 5, 16, 12, "Graph" }, { KC(1,2), 5, 30, 64, "Space" },
    { 0xFF, 6, 0, 36, "SPC 로 보내지 않음" },
};
/* X1: SPC-1500 배열 + X1 전용 키. 숫자패드는 가상 매트릭스 행 10·11, F6~F10 은 행 12 비트 0~4 (기본 PC 키 없음: PC F6~F12 는 프런트엔드 단축키라 직접 정함. Shift+F1~F5 는 그대로 F6~F10) */
static const KmKey km_x1_extra[] = {
    { KC(10,7), 1, 136, 8, "7" }, { KC(10,4), 1, 144, 8, "8" }, { KC(10,2), 1, 152, 8, "9" }, { KC(11,2), 1, 160, 8, "-" },
    { KC(10,6), 2, 136, 8, "4" }, { KC(11,7), 2, 144, 8, "5" }, { KC(10,1), 2, 152, 8, "6" }, { KC(11,3), 2, 160, 8, "+" },
    { KC(10,5), 3, 136, 8, "1" }, { KC(10,3), 3, 144, 8, "2" }, { KC(10,0), 3, 152, 8, "3" }, { KC(11,4), 3, 160, 8, "*" },
    { KC(11,0), 4, 136, 16, "0" }, { KC(11,1), 4, 152, 8, "." }, { KC(11,5), 4, 160, 8, "/" },
    { KC(12,0), 5, 98, 8, "F6" }, { KC(12,1), 5, 106, 8, "F7" }, { KC(12,2), 5, 114, 8, "F8" }, { KC(12,3), 5, 122, 8, "F9" }, { KC(12,4), 5, 130, 8, "F10" },
};
static KmKey km_buf_x1[sizeof km_tab1500 / sizeof km_tab1500[0] + sizeof km_x1_extra / sizeof km_x1_extra[0]];
static const KmKey *km_k_tab = km_tab1000;
static int km_n = (int)(sizeof km_tab1000 / sizeof km_tab1000[0]);
#define KM_N km_n
static int km_sel, km_cap, km_ask_key = -1;
static int km_is1500(void) { return M->spc_on >= 2; }     /* X1 도 SPC-1500 과 같은 가상 매트릭스라 같은 바꾼 키 표를 씀 */
static void km_pick(void)                              /* 지금 기종의 키보드 그림 (열 때마다·그릴 때마다) */
{
    km_cols = 132; km_rows = 7;
    if (M->spc_on == 3) {
        int n1 = (int)(sizeof km_tab1500 / sizeof km_tab1500[0]), n2 = (int)(sizeof km_x1_extra / sizeof km_x1_extra[0]);
        for (int i = 0; i < n1; i++) km_buf_x1[i] = km_tab1500[i];
        for (int i = 0; i < n2; i++) km_buf_x1[n1 + i] = km_x1_extra[i];
        km_k_tab = km_buf_x1; km_n = n1 + n2; km_cols = 170;
    }
    else if (km_is1500()) { km_k_tab = km_tab1500; km_n = (int)(sizeof km_tab1500 / sizeof km_tab1500[0]); }
    else { km_k_tab = km_tab1000; km_n = (int)(sizeof km_tab1000 / sizeof km_tab1000[0]); }
    if (km_sel >= km_n) km_sel = 0;
}

static int km_def_of(int p)                            /* PC 키 p가 기본으로 누르는 SPC 키 (Shift 두 개 = SHIFT) */
{
    return p == 0x2A || p == 0x36 ? KC(0,1) : keymap_default_get(p);
}
static const char *km_name_of(int code)
{
    if (code == 0xFF) return "보내지 않음";
    for (int i = 0; i < KM_N; i++) if (km_k_tab[i].code == code) return km_k_tab[i].cap;
    return "-";
}
/* 방향 키: 그 쪽으로 가장 가까운 키 (좌우는 같은 줄에서, 위아래는 줄 먼저) */
static int km_move(int cur, int dx, int dy)
{
    const KmKey *c = &km_k_tab[cur];
    int cx = c->x * 2 + c->w, best = -1, bd = 0x7FFFFFFF;
    for (int i = 0; i < KM_N; i++) {
        const KmKey *k = &km_k_tab[i];
        if (i == cur) continue;
        int kx = k->x * 2 + k->w, d;
        if (dx) {
            if (k->y != c->y || (kx - cx) * dx <= 0) continue;
            d = (kx - cx) * dx;
        } else {
            if (((int)k->y - (int)c->y) * dy <= 0) continue;
            int dr = ((int)k->y - (int)c->y) * dy, adx = kx > cx ? kx - cx : cx - kx;
            if (dr > 1 && best >= 0 && km_k_tab[best].y != k->y) continue;
            d = dr * 1000 + adx;
        }
        if (d < bd) { bd = d; best = i; }
    }
    return best >= 0 ? best : cur;
}
static void km_apply(void) { input_init(&in); settings_changed(); menu_dirty = 1; }

/* 바꾼 키는 기종마다 따로 (SPC-1000 / SPC-1500 은 매트릭스가 달라 코드가 안 맞음): km_str[0] = KeyRemap, km_str[1] = KeyRemap15.
 * 지금 기종의 것만 keymap 에 올라가 있고, 기종이 바뀌면(km_machine) 올라간 것을 문자열로 돌려놓고 새 기종 것을 올림. */
static char km_str[4][256 * 4 + 1];            /* 0 SPC-1000 (KeyRemap), 1 SPC-1500 (KeyRemap15), 2 X1 (KeyRemapX1), 3 X1 turbo (KeyRemapX1t) */
static int km_cur = -1;
static void km_ser(char *t)
{
    static const char hx[] = "0123456789ABCDEF";
    int k = 0;
    for (int key = 0; key < 256; key++) {
        int c = keymap_remap_get(key);
        if (!c) continue;
        t[k++] = hx[key >> 4]; t[k++] = hx[key & 15]; t[k++] = hx[c >> 4]; t[k++] = hx[c & 15];
    }
    t[k] = 0;
}
static void km_parse(const char *v)
{
    keymap_remap_clear();
    int len = (int)strlen(v);
    if (len % 4) return;
    for (int i = 0; i < len; i++) if (hexd(v[i]) < 0) return;
    for (int i = 0; i < len; i += 4) {
        int key = hexd(v[i]) << 4 | hexd(v[i + 1]), c = hexd(v[i + 2]) << 4 | hexd(v[i + 3]);
        if (key == 0x2A || key == 0x36) continue;
        if (c == 0xFF || (c >= 1 && c <= 104)) keymap_remap_set(key, c);
    }
}
static void km_machine(int which)                      /* 기종이 정해지거나 바뀜 */
{
    if (km_cur == which) return;
    if (km_cur >= 0) km_ser(km_str[km_cur]);
    km_cur = which;
    km_parse(km_str[which]);
    input_init(&in);                                    /* 키 표를 새 기종의 바꾼 키로 다시 */
}
static void km_save(char *b)
{
    if (km_cur >= 0) km_ser(km_str[km_cur]);
    ini_put(b, "KeyRemap", km_str[0]);
    ini_put(b, "KeyRemap15", km_str[1]);
    ini_put(b, "KeyRemapX1", km_str[2]);
    ini_put(b, "KeyRemapX1t", km_str[3]);
}
static void km_load(const char *k, const char *v)      /* k = "KeyRemap" 또는 "KeyRemap15" */
{
    int w = !k[8] ? 0 : k[8] == 'X' ? (k[10] == 't' ? 3 : 2) : 1;     /* KeyRemap / KeyRemap15 / KeyRemapX1 / KeyRemapX1t */
    int len = (int)strlen(v);
    if (len > 256 * 4) len = 0;
    memcpy(km_str[w], v, (size_t)len); km_str[w][len] = 0;
    if (km_cur == w) km_parse(km_str[w]);
}

static void draw_keyed(void)
{
    UiRect o;
    int n = 0;
    km_pick();
    for (int k = 0; k < 256; k++) if (keymap_remap_get(k)) n++;
    char chip[24] = ""; num_append(chip, sizeof chip, (uint32_t)n, 0, ' '); str_append(chip, sizeof chip, "개 바꿈");
    UiRect b = M->spc_on == 3 ? ui_full_card(mach_id() == 3 ? "키 편집기 - X1 turbo" : "키 편집기 - X1", "X1 키보드(숫자패드·F6~F10 포함)에서 키를 고르고 Enter, 그 다음 PC 키를 누릅니다", chip, &o)
             : km_is1500() ? ui_full_card("키 편집기 - SPC-1500", "SPC-1500 키보드에서 키를 고르고 Enter, 그 다음 PC 키를 누릅니다", chip, &o)
                           : ui_full_card("키 편집기 - SPC-1000", "SPC-1000 키보드에서 키를 고르고 Enter, 그 다음 PC 키를 누릅니다", chip, &o);
    uint32_t pad = 18 * S, X = b.x + pad, W = b.w - 2 * pad;
    uint32_t top = b.y + 14 * S, bot = dlg_cmd_y() - 10 * S;
    uint32_t ph = LH + 3 * (SLH + 14 * S) + 24 * S;     /* 아래 정보 판 높이 */
    uint32_t avh = bot > top + ph + 20 * S ? bot - top - ph - 20 * S : 40 * S;
    uint32_t us = W / KM_COLS, us2 = avh / (KM_ROWS * 10 + 4);    /* 한 칸 크기 (픽셀) */
    if (us2 < us) us = us2;
    if (us < 2) us = 2;
    uint32_t kw = us * KM_COLS, rowh = us * 10, kkh = us * 8, kx0 = X + (W - kw) / 2;
    uint32_t gh = rowh * KM_ROWS, grp = gh + 20 * S + ph, ky0 = top + (bot - top > grp ? (bot - top - grp) / 2 : 0);
    int cur = km_k_tab[km_sel].code;
    ui_rframe(kx0 - 10 * S, ky0 - 8 * S, kw + 20 * S, gh + 12 * S, 10 * S, C_LINE, C_CARD);        /* 키보드 본체 */
    for (int i = 0; i < KM_N; i++) {
        const KmKey *k = &km_k_tab[i];
        uint32_t x = kx0 + k->x * us, y = ky0 + (uint32_t)k->y * rowh, w = k->w * us - us / 2, h = kkh;
        if (k->code == 0xFF) { x = kx0; w = 60 * us; h = rowh - us; }
        int chg = 0, def = 0;
        for (int p = 0; p < 256; p++) {
            int r = keymap_remap_get(p);
            if (r == k->code) chg = 1;
            else if (!r && km_def_of(p) == k->code) def = 1;
        }
        int sel = i == km_sel;
        if (k->code == 0xFF) { for (int p = 0; p < 256; p++) if (keymap_remap_get(p) == 0xFF) chg = 1; }
        ui_rframe(x, y, w, h, 4 * S, sel ? C_ACC : chg ? C_WARN : C_LINE, sel ? C_ACC : C_CHIP);
        uint32_t tw = ui_sw(k->cap);
        text_f(SF, 1, x + (w > tw ? (w - tw) / 2 : 2 * S), y + (h > SLH ? (h - SLH) / 2 : 0), k->cap, sel ? 15 : chg ? C_WARN : (def || k->code == 0xFF) ? C_TEXT : C_FAINT, 0xFF, w, 1);
        hit_add(hc_sel, (intptr_t)&km_sel, i, 0, 0, x, y, w, h);
    }
    /* 아래 정보 판: 고른 SPC 키, 기본 PC 키, 바꾼 PC 키 */
    uint32_t py = ky0 + gh + 20 * S, pw = kw;
    X = kx0;
    ui_rframe(X, py, pw, ph, 8 * S, C_LINE, C_HEAD);
    uint32_t ix = X + 16 * S, iy = py + 12 * S, ch = SLH + 8 * S;
    text_f(F, S, ix, iy, km_name_of(cur), C_TEXT, 0xFF, 0, 1);
    {   /* 오른쪽 위: 범례 */
        uint32_t lx = X + pw - 16 * S, sw = 10 * S;
        const char *l2 = "누를 PC 키 없음", *l1 = "바꾼 키";
        lx -= ui_sw(l2); text_f(SF, 1, lx, ui_sty(iy, LH), l2, C_FAINT, 0xFF, 0, 1);
        lx -= sw + 6 * S; ui_rframe(lx, ui_sty(iy, LH) + (SLH - sw) / 2, sw, sw, 2 * S, C_LINE, C_CHIP);
        lx -= 18 * S + ui_sw(l1); text_f(SF, 1, lx, ui_sty(iy, LH), l1, C_WARN, 0xFF, 0, 1);
        lx -= sw + 6 * S; ui_rframe(lx, ui_sty(iy, LH) + (SLH - sw) / 2, sw, sw, 2 * S, C_WARN, C_CHIP);
    }
    uint32_t lw = 0;
    { uint32_t a1 = ui_sw("기본 PC 키"), a2 = ui_sw("바꾼 PC 키"); lw = (a1 > a2 ? a1 : a2) + 18 * S; }
    uint32_t r1 = iy + LH + 10 * S, r2 = r1 + ch + 8 * S, r3 = r2 + ch + 8 * S, lim = X + pw - 20 * S;
    text_f(SF, 1, ix, ui_sty(r1, ch), "기본 PC 키", C_MUTED, 0xFF, 0, 1);
    text_f(SF, 1, ix, ui_sty(r2, ch), "바꾼 PC 키", C_MUTED, 0xFF, 0, 1);
    uint32_t cx = ix + lw; int any = 0;
    for (int p = 0; p < 256 && cur != 0xFF; p++) {
        if (km_def_of(p) != cur) continue;
        char kn[32]; scan_name(p, kn, sizeof kn);
        int moved = keymap_remap_get(p) != 0;           /* 다른 키로 바꿔 둠 = 흐리게 */
        uint32_t w = ui_sw(kn) + 12 * S;
        if (cx + w > lim) break;
        ui_rrect(cx, r1, w, ch, 3 * S, C_CHIP);
        text_f(SF, 1, cx + 6 * S, ui_sty(r1, ch), kn, moved ? C_FAINT : C_TEXT, 0xFF, 0, 1);
        if (moved) fe_fill(cx + 4 * S, r1 + ch / 2, w - 8 * S, S, C_FAINT);
        cx += w + 4 * S; any = 1;
    }
    if (!any) text_f(SF, 1, ix + lw, ui_sty(r1, ch), "없음", C_FAINT, 0xFF, 0, 1);
    cx = ix + lw; any = 0;
    for (int p = 0; p < 256; p++) {
        if (keymap_remap_get(p) != cur) continue;
        char kn[32]; scan_name(p, kn, sizeof kn);
        uint32_t w = ui_sw(kn) + 12 * S;
        if (cx + w > lim) break;
        ui_rrect(cx, r2, w, ch, 3 * S, C_WARN);
        text_f(SF, 1, cx + 6 * S, ui_sty(r2, ch), kn, 1, 0xFF, 0, 1);
        cx += w + 4 * S; any = 1;
    }
    if (!any) text_f(SF, 1, ix + lw, ui_sty(r2, ch), "없음", C_FAINT, 0xFF, 0, 1);
    if (km_ask_key >= 0) {                              /* 이미 쓰는 키: 묻기 */
        char q[160], kn[32];
        scan_name(km_ask_key, kn, sizeof kn);
        copy_str(q, sizeof q, "이미 쓰는 키: "); str_append(q, sizeof q, kn);
        str_append(q, sizeof q, " → "); str_append(q, sizeof q, km_name_of(keymap_remap_get(km_ask_key))); str_append(q, sizeof q, "   Enter 바꿈 / Esc 취소");
        ui_rrect(ix, r3, ui_sw(q) + 16 * S, ch, ch / 2, C_WARN);
        text_f(SF, 1, ix + 8 * S, ui_sty(r3, ch), q, 1, 0xFF, 0, 1);
    } else if (km_cap) {
        const char *q = "이 SPC 키로 쓸 PC 키를 누르세요  (Esc 취소)";
        ui_rrect(ix, r3, ui_sw(q) + 16 * S, ch, ch / 2, C_WARN);
        text_f(SF, 1, ix + 8 * S, ui_sty(r3, ch), q, 1, 0xFF, 0, 1);
    }
    ui_cmdbar(o.x + S, dlg_cmd_y(), o.w - 2 * S, "방향키 고르기   Enter PC 키 정하기   Del 기본으로   F5 모두 기본   Esc 닫기");
}

/* 대화 창 14의 키 (누름만). 잡는 중이면 그 키를 고른 SPC 키로 */
static void keyed_key(int key)
{
    menu_dirty = 1;
    km_pick();
    int code = km_k_tab[km_sel].code;
    if (km_ask_key >= 0) {                              /* 묻는 중: Enter·Y 예, Esc·N 아니오 */
        if (key == 0x1C || key == 0x9C || key == 0x15) { keymap_remap_set(km_ask_key, code); km_apply(); }
        else if (key != 0x01 && key != 0x31) return;
        km_ask_key = -1;
        return;
    }
    if (km_cap) {
        if (key == 0x01) { km_cap = 0; return; }
        if (key == 0x2A || key == 0x36) return;         /* Shift는 바꿀 수 없음 */
        km_cap = 0;
        int cur = keymap_remap_get(key);
        if (cur && cur != code) { km_ask_key = key; return; }   /* 다른 SPC 키로 정해 둔 PC 키 */
        if (keymap_default_get(key) == code) {                  /* 기본 키로 되돌림 = 이 SPC 키에 따로 붙여 둔 다른 PC 키도 모두 원래대로 */
            for (int k = 0; k < 256; k++) if (keymap_remap_get(k) == code) keymap_remap_set(k, 0);
            keymap_remap_set(key, 0);
        } else keymap_remap_set(key, code);
        km_apply();
        return;
    }
    switch (key) {
    case 0x01: dialog_back(); return;
    case 0xCB: km_sel = km_move(km_sel, -1, 0); break;
    case 0xCD: km_sel = km_move(km_sel, 1, 0); break;
    case 0xC8: km_sel = km_move(km_sel, 0, -1); break;
    case 0xD0: km_sel = km_move(km_sel, 0, 1); break;
    case 0xC7: km_sel = 0; break;
    case 0xCF: km_sel = KM_N - 1; break;
    case 0x1C: case 0x9C: km_cap = 1; break;
    case 0xD3: {                                        /* Del: 이 SPC 키로 정한 PC 키를 기본으로 */
        int ch = 0;
        for (int k = 0; k < 256; k++) if (keymap_remap_get(k) == code) { keymap_remap_set(k, 0); ch = 1; }
        if (ch) km_apply();
        break;
    }
    case 0x3F: keymap_remap_clear(); km_apply(); toast("키 설정을 기본으로 되돌렸습니다", 0); break;   /* F5 */
    default: break;
    }
}
