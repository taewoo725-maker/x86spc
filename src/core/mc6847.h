#pragma once
#include <array>
#include <cstddef>
#include <cstdint>

#include "core/memory.h"

namespace spc {

constexpr int kScreenW = 320;   // 256 + 좌우 보더 32
constexpr int kScreenH = 240;   // 192 + 상하 보더 24
constexpr int kActiveW = 256;
constexpr int kActiveH = 192;
constexpr int kBorderX = (kScreenW - kActiveW) / 2;
constexpr int kBorderY = (kScreenH - kActiveH) / 2;

// MC6847 렌더러 (설계서 §5.5, §18). 프레임 단위 렌더.
//  - INTEXT=0 문자: VDG 내부 폰트(64자 x 8행, `MC6847.ROM`/`S68047.ROM` 덤프), 글리프 인덱스 = 문자코드 & 0x3F
//  - INTEXT=1 문자: VRAM+0x1000 의 외부 폰트(문자코드 하위 7비트 x 16행)
class Mc6847 {
public:
  // 내부 문자 ROM 로드 (512바이트). 실패 시 false
  bool load_font(const uint8_t* data, size_t size);
  bool font_loaded() const { return font_loaded_; }

  // fb: kScreenW*kScreenH 개의 0xAARRGGBB
  void render(const Memory& mem, uint8_t gmode, uint32_t* fb) const;

private:
  std::array<uint8_t, 512> font_{};
  bool font_loaded_ = false;
  int first_row_ = 0;   // 8행 글리프 중 실제 글자가 시작하는 행 (MC6847.ROM = 1, S68047.ROM = 0)
};

}  // namespace spc
