#include "core/memory.h"

#include <algorithm>

namespace spc {

Memory::Memory() { reset(); }

void Memory::reset() {
  ram_.fill(0x00);
  vram_.fill(0x00);
  ipl_ = true;
}

bool Memory::load_rom(const uint8_t* data, size_t size) {
  if (size != rom_.size()) return false;
  std::copy(data, data + size, rom_.begin());
  rom_loaded_ = true;
  return true;
}

}  // namespace spc
