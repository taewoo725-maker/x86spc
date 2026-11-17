#include "core/mc6847.h"

namespace spc {
namespace {

constexpr uint32_t rgb(uint8_t r, uint8_t g, uint8_t b) { return 0xFF000000u | (uint32_t(r) << 16) | (uint32_t(g) << 8) | b; }

// MAME mc6847.cpp 팔레트 (설계서 §18.2)
constexpr uint32_t kGreen = rgb(0x30, 0xD2, 0x00);
constexpr uint32_t kYellow = rgb(0xC1, 0xE5, 0x00);
constexpr uint32_t kBlue = rgb(0x4C, 0x3A, 0xB4);
constexpr uint32_t kRed = rgb(0x9A, 0x32, 0x36);
constexpr uint32_t kBuff = rgb(0xBF, 0xC8, 0xAD);
constexpr uint32_t kCyan = rgb(0x41, 0xAF, 0x71);
constexpr uint32_t kMagenta = rgb(0xC8, 0x4E, 0xF0);
constexpr uint32_t kOrange = rgb(0xD4, 0x7F, 0x00);
constexpr uint32_t kBlack = rgb(0x26, 0x30, 0x16);
constexpr uint32_t kTextBg[2] = {rgb(0x00, 0x7C, 0x00), rgb(0x6B, 0x27, 0x00)};  // CSS 0 / 1
constexpr uint32_t kTextFg[2] = {rgb(0x30, 0xD2, 0x00), rgb(0xFF, 0xB7, 0x00)};
constexpr uint32_t kSetA[4] = {kGreen, kYellow, kBlue, kRed};      // CSS=0
constexpr uint32_t kSetB[4] = {kBuff, kCyan, kMagenta, kOrange};   // CSS=1
constexpr uint32_t kColor8[8] = {kGreen, kYellow, kBlue, kRed, kBuff, kCyan, kMagenta, kOrange};

inline void put(uint32_t* fb, int x, int y, uint32_t c) {
  fb[(y + kBorderY) * kScreenW + (x + kBorderX)] = c;
}

// font: 내부 문자 ROM(512B, 64자 x 8행) 또는 nullptr, first_row: 글자 시작 행
void render_text(const Memory& mem, uint8_t gmode, uint32_t* fb, const uint8_t* font, int first_row) {
  const int page = ((gmode >> 4) & 3) * 0x200;
  for (int row = 0; row < 16; ++row) {
    for (int col = 0; col < 32; ++col) {
      const int off = row * 32 + col;
      const uint8_t ch = mem.vram_read(uint16_t(page + off));
      const uint8_t attr = mem.vram_read(uint16_t(page + off + 0x800));
      const bool inv = attr & 1, css = attr & 2, as = attr & 4, intext = attr & 8;
      for (int line = 0; line < 12; ++line) {
        for (int px = 0; px < 8; ++px) {
          uint32_t c;
          if (!as) {
            uint8_t bits;
            if (intext) {
              // 외부 폰트: VRAM+0x1000 (문자코드 하위 7비트 × 16행, 설계서 §5.4)
              bits = mem.vram_read(uint16_t(0x1000 + (ch & 0x7F) * 16 + line));
            } else if (font && line >= 3 && line < 10) {
              // 내부 폰트: 7행 글리프를 12행 셀의 3~9행에 배치 (MAME: 행 3~9 사용)
              bits = font[(ch & 0x3F) * 8 + first_row + (line - 3)];
            } else {
              bits = 0;
            }
            bool on = (bits >> (7 - px)) & 1;
            if (inv) on = !on;
            c = on ? kTextFg[css] : kTextBg[css];
          } else if (!intext) {
            // 세미그래픽 4: 2x2 블록, 색 = 데이터 bit6-4
            bool top = line < 6, left = px < 4;
            int bit = top ? (left ? 3 : 2) : (left ? 1 : 0);
            c = ((ch >> bit) & 1) ? kColor8[(ch >> 4) & 7] : kBlack;
          } else {
            // 세미그래픽 6: 2x3 블록, 색 = base + 데이터 bit7-6
            int slice = line / 4;  // 0=위, 1=중간, 2=아래
            int bit = (2 - slice) * 2 + (px < 4 ? 1 : 0);
            const uint32_t* set = css ? kSetB : kSetA;
            c = ((ch >> bit) & 1) ? set[(ch >> 6) & 3] : kBlack;
          }
          put(fb, col * 8 + px, row * 12 + line, c);
        }
      }
    }
  }
}

void render_graphics(const Memory& mem, uint8_t gmode, uint32_t* fb) {
  // GM2 고정=1, GM1 = gmode bit1, GM0 = gmode bit2 (MAME)
  const int gm1 = (gmode >> 1) & 1, gm0 = (gmode >> 2) & 1;
  const bool css = gmode & 0x80;
  const uint32_t* set = css ? kSetB : kSetA;
  const uint32_t fg2 = css ? kBuff : kGreen;
  // 100=CG3 128x96x4, 101=RG3 128x192x2, 110=CG6 128x192x4, 111=RG6 256x192x2
  const int mode = (gm1 << 1) | gm0;
  int wpix, hpix, bpp;
  switch (mode) {
    case 0: wpix = 128; hpix = 96;  bpp = 2; break;
    case 1: wpix = 128; hpix = 192; bpp = 1; break;
    case 2: wpix = 128; hpix = 192; bpp = 2; break;
    default: wpix = 256; hpix = 192; bpp = 1; break;
  }
  const int bytes_per_row = wpix * bpp / 8;
  for (int y = 0; y < kActiveH; ++y) {
    int sy = y * hpix / kActiveH;
    for (int x = 0; x < kActiveW; ++x) {
      int sx = x * wpix / kActiveW;
      uint8_t b = mem.vram_read(uint16_t(sy * bytes_per_row + (sx * bpp) / 8));
      uint32_t c;
      if (bpp == 2) c = set[(b >> (6 - (sx & 3) * 2)) & 3];
      else c = ((b >> (7 - (sx & 7))) & 1) ? fg2 : kBlack;
      put(fb, x, y, c);
    }
  }
}

}  // namespace

bool Mc6847::load_font(const uint8_t* data, size_t size) {
  if (size != font_.size()) return false;
  for (size_t i = 0; i < size; ++i) font_[i] = data[i];
  // 'A'(인덱스 1)의 0행이 비어 있고 7행에 글자가 있으면 MC6847.ROM 형식(글자가 1행부터)
  first_row_ = (font_[8] == 0 && font_[8 + 7] != 0) ? 1 : 0;
  font_loaded_ = true;
  return true;
}

void Mc6847::render(const Memory& mem, uint8_t gmode, uint32_t* fb) const {
  const bool ag = gmode & 0x08;
  // 보더: 그래픽 = CSS 따라 Green/Buff, 텍스트 = Black (§18.2)
  const uint32_t border = ag ? ((gmode & 0x80) ? kBuff : kGreen) : kBlack;
  for (int i = 0; i < kScreenW * kScreenH; ++i) fb[i] = border;
  if (ag) render_graphics(mem, gmode, fb);
  else render_text(mem, gmode, fb, font_loaded_ ? font_.data() : nullptr, first_row_);
}

}  // namespace spc
