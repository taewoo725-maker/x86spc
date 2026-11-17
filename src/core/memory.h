#pragma once
#include <array>
#include <cstdint>
#include <vector>

namespace spc {

// 64KB RAM + 32KB ROM(미러) + 8KB VRAM(I/O 매핑).
// 읽기: IPL=1 이면 ROM(0x0000-0x7FFF를 상·하위에 미러), 0이면 RAM. 쓰기는 항상 RAM.
class Memory {
public:
  Memory();
  void reset();                              // RAM 초기화, IPL=1
  bool load_rom(const uint8_t* data, size_t size);  // 정확히 32KB만 허용
  bool rom_loaded() const { return rom_loaded_; }

  uint8_t read(uint16_t a) const { return ipl_ ? rom_[a & 0x7FFF] : ram_[a]; }
  void write(uint16_t a, uint8_t v) { ram_[a] = v; }

  void toggle_ipl() { ipl_ = !ipl_; }
  bool ipl() const { return ipl_; }
  void set_ipl(bool v) { ipl_ = v; }

  uint8_t vram_read(uint16_t a) const { return vram_[a & 0x1FFF]; }
  void vram_write(uint16_t a, uint8_t v) { vram_[a & 0x1FFF] = v; }

  const uint8_t* ram() const { return ram_.data(); }
  const uint8_t* vram() const { return vram_.data(); }

private:
  std::array<uint8_t, 65536> ram_{};
  std::array<uint8_t, 32768> rom_{};
  std::array<uint8_t, 8192> vram_{};
  bool ipl_ = true;
  bool rom_loaded_ = false;
};

}  // namespace spc
