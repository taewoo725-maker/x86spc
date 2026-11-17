#include "core/machine.h"

#include <cstdio>
#include <vector>

namespace spc {

Machine::Machine() : cpu(*this) { reset(); }

bool Machine::load_rom_file(const std::string& path, std::string* err) {
  FILE* f = nullptr;
#ifdef _WIN32
  if (fopen_s(&f, path.c_str(), "rb") != 0) f = nullptr;
#else
  f = std::fopen(path.c_str(), "rb");
#endif
  if (!f) { if (err) *err = "cannot open " + path; return false; }
  std::vector<uint8_t> buf(65536);
  size_t n = std::fread(buf.data(), 1, buf.size(), f);
  std::fclose(f);
  if (!mem.load_rom(buf.data(), n)) {
    if (err) *err = "ROM must be exactly 32768 bytes (got " + std::to_string(n) + ")";
    return false;
  }
  return true;
}

void Machine::reset() {
  mem.reset();
  cpu.reset();
  gmode = 0;
  for (auto& r : psg_reg) r = 0;
  psg_addr = 0;
  for (auto& k : kbd) k = 0xFF;
  cass_out = 0;
  motor = false;
  frame_count = 0;
  line = 0;
  line_cycle_acc_ = 0;
  line_budget_ = 0;
}

void Machine::key(int l, int bit, bool down) {
  if (l < 0 || l > 9 || bit < 0 || bit > 7) return;
  if (down) kbd[l] &= uint8_t(~(1u << bit)); else kbd[l] |= uint8_t(1u << bit);
}

// ----------------------------------------------------------------- I/O 버스 (§5.4)
uint8_t Machine::io_read(uint16_t port) {
  uint8_t v = 0xFF;
  switch (port & 0xE000) {
    case 0x0000: v = mem.vram_read(port); break;
    case 0x2000: v = gmode; break;
    case 0x4000:
      if (port & 1) {
        if (psg_addr == 14) {
          // 포트A: bit7 = 카세트 입력, bit6 = 모터 정지(1) / 동작(0), bit0-5 = 조이스틱(미사용 = 1)
          v = 0x3F;
          if (tape_in_level) v |= 0x80;
          if (!motor) v |= 0x40;
        } else {
          v = psg_reg[psg_addr & 15];
        }
      }
      break;
    case 0x8000: {
      int l = port & 0x0F;
      v = (l <= 9) ? kbd[l] : 0xFF;
      break;
    }
    case 0xA000: mem.toggle_ipl(); v = 0xFF; break;
    default: break;  // 0x6000(쓰기 전용), 0xC000 확장 슬롯 등
  }
  if (on_io) on_io(false, port, v);
  return v;
}

void Machine::io_write(uint16_t port, uint8_t v) {
  switch (port & 0xE000) {
    case 0x0000: mem.vram_write(port, v); break;
    case 0x2000: gmode = v; break;
    case 0x4000:
      if (port & 1) psg_reg[psg_addr & 15] = v; else psg_addr = v & 15;
      break;
    case 0x6000: {
      // bit1 하강 에지 = 모터 토글 (§16.4), bit0 = 카세트 출력 레벨
      if ((cass_out & 0x02) && !(v & 0x02)) motor = !motor;
      cass_out = v;
      break;
    }
    case 0xA000: mem.toggle_ipl(); break;
    default: break;
  }
  if (on_io) on_io(true, port, v);
}

// ----------------------------------------------------------------- 스케줄러
void Machine::advance_devices(int cycles) {
  line_budget_ += cycles;
  // 1라인 ≈ 254.9 T (66817/262)
  for (;;) {
    int need = (kCyclesPerFrame * (line + 1)) / kLinesPerFrame - (kCyclesPerFrame * line) / kLinesPerFrame;
    if (line_budget_ < need) break;
    line_budget_ -= need;
    ++line;
    if (line == kFsyncLine) cpu.set_irq(true);   // FSYNC → IRQ (HOLD_LINE: 수락 시 해제)
    if (line >= kLinesPerFrame) { line = 0; ++frame_count; }
  }
}

int Machine::step() {
  int c = cpu.step();
  advance_devices(c);
  return c;
}

void Machine::run_frame() {
  uint64_t target = frame_count + 1;
  while (frame_count < target) step();
}

}  // namespace spc
