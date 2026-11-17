#pragma once
// 의존성 없는 최소 PNG 쓰기 (무압축 deflate). 디버그/회귀 테스트 이미지용.
#include <cstdint>
#include <cstdio>
#include <vector>

namespace spc {

inline bool write_png(const char* path, const uint32_t* argb, int w, int h, int scale = 1) {
  auto crc_table = [] {
    static uint32_t t[256]; static bool init = false;
    if (!init) { for (uint32_t n = 0; n < 256; ++n) { uint32_t c = n; for (int k = 0; k < 8; ++k) c = (c & 1) ? 0xEDB88320u ^ (c >> 1) : c >> 1; t[n] = c; } init = true; }
    return t;
  }();
  auto crc = [&](const uint8_t* d, size_t n, uint32_t c = 0xFFFFFFFFu) { for (size_t i = 0; i < n; ++i) c = crc_table[(c ^ d[i]) & 0xFF] ^ (c >> 8); return c; };
  int W = w * scale, H = h * scale;
  std::vector<uint8_t> raw;
  raw.reserve(size_t(H) * (size_t(W) * 3 + 1));
  for (int y = 0; y < H; ++y) {
    raw.push_back(0);
    for (int x = 0; x < W; ++x) {
      uint32_t p = argb[(y / scale) * w + (x / scale)];
      raw.push_back(uint8_t(p >> 16)); raw.push_back(uint8_t(p >> 8)); raw.push_back(uint8_t(p));
    }
  }
  std::vector<uint8_t> z = {0x78, 0x01};
  size_t pos = 0;
  while (pos < raw.size()) {
    size_t n = raw.size() - pos; if (n > 65535) n = 65535;
    z.push_back(pos + n >= raw.size() ? 1 : 0);
    z.push_back(uint8_t(n)); z.push_back(uint8_t(n >> 8)); z.push_back(uint8_t(~n)); z.push_back(uint8_t((~n) >> 8));
    z.insert(z.end(), raw.begin() + pos, raw.begin() + pos + n);
    pos += n;
  }
  uint32_t a = 1, b = 0;
  for (uint8_t v : raw) { a = (a + v) % 65521; b = (b + a) % 65521; }
  uint32_t ad = (b << 16) | a;
  for (int s = 24; s >= 0; s -= 8) z.push_back(uint8_t(ad >> s));

  FILE* f = nullptr;
#ifdef _WIN32
  if (fopen_s(&f, path, "wb") != 0) return false;
#else
  f = std::fopen(path, "wb"); if (!f) return false;
#endif
  auto chunk = [&](const char* type, const std::vector<uint8_t>& data) {
    uint8_t len[4] = {uint8_t(data.size() >> 24), uint8_t(data.size() >> 16), uint8_t(data.size() >> 8), uint8_t(data.size())};
    std::fwrite(len, 1, 4, f);
    std::vector<uint8_t> td(type, type + 4); td.insert(td.end(), data.begin(), data.end());
    std::fwrite(td.data(), 1, td.size(), f);
    uint32_t c = ~crc(td.data(), td.size());
    uint8_t cb[4] = {uint8_t(c >> 24), uint8_t(c >> 16), uint8_t(c >> 8), uint8_t(c)};
    std::fwrite(cb, 1, 4, f);
  };
  const uint8_t sig[8] = {0x89, 'P', 'N', 'G', 0x0D, 0x0A, 0x1A, 0x0A};
  std::fwrite(sig, 1, 8, f);
  std::vector<uint8_t> ihdr = {uint8_t(W >> 24), uint8_t(W >> 16), uint8_t(W >> 8), uint8_t(W),
                               uint8_t(H >> 24), uint8_t(H >> 16), uint8_t(H >> 8), uint8_t(H), 8, 2, 0, 0, 0};
  chunk("IHDR", ihdr);
  chunk("IDAT", z);
  chunk("IEND", {});
  std::fclose(f);
  return true;
}

}  // namespace spc
