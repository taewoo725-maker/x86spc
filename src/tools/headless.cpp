// 헤드리스 실행기: ROM을 올리고 부팅 이벤트를 기록한다 (설계서 §15.1)
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <set>
#include <string>

#include "core/machine.h"
#include "core/mc6847.h"
#include "tools/png_writer.h"

using namespace spc;

namespace {
bool read_file(const std::string& path, uint8_t* buf, size_t cap, size_t* n) {
  FILE* f = nullptr;
  if (fopen_s(&f, path.c_str(), "rb") != 0 || !f) return false;
  *n = std::fread(buf, 1, cap, f);
  std::fclose(f);
  return true;
}
}  // namespace

// 키 매트릭스 자동 탐색: 부팅 후 (line,bit)를 하나씩 눌러 화면에 새로 찍히는 문자를 기록
int keyscan(const std::string& rom, bool shifted) {
  for (int line = 0; line <= 9; ++line) {
    for (int bit = 0; bit < 8; ++bit) {
      Machine m;
      if (!m.load_rom_file(rom)) return 1;
      m.reset();
      m.key(3, 4, true);                          // 메뉴에서 BASIC 선택
      while (m.frame_count < 60) m.step();
      m.key(3, 4, false);
      while (m.frame_count < 90) m.step();
      uint8_t before[512];
      for (int i = 0; i < 512; ++i) before[i] = m.mem.vram_read(uint16_t(i));
      if (shifted) m.key(0, 1, true);             // 시프트 후보 (LINE.0 bit1)
      m.key(line, bit, true);
      uint64_t t = m.frame_count + 8;
      while (m.frame_count < t) m.step();
      m.key(line, bit, false);
      t = m.frame_count + 8;
      while (m.frame_count < t) m.step();
      std::string out;
      for (int i = 0; i < 512; ++i) {
        uint8_t v = m.mem.vram_read(uint16_t(i));
        if (v != before[i] && v != 0x20 && v != 0x60) { char b[16]; std::snprintf(b, sizeof b, "%02X@%d ", v, i); out += b; }
      }
      if (!out.empty()) std::printf("line %d bit %d -> %s\n", line, bit, out.c_str());
    }
  }
  return 0;
}

int main(int argc, char** argv) {
  for (int i = 1; i < argc; ++i)
    if (!std::strcmp(argv[i], "--keyscan") && i + 2 < argc && !std::strcmp(argv[i + 1], "--rom"))
      return keyscan(argv[i + 2], false);
  std::string rom, png, vram_dump, font;
  long frames = 120;
  long trace = 0;
  bool press_ipl = false, key_b = false, dump_font = false;
  for (int i = 1; i < argc; ++i) {
    if (!std::strcmp(argv[i], "--rom") && i + 1 < argc) rom = argv[++i];
    else if (!std::strcmp(argv[i], "--frames") && i + 1 < argc) frames = std::atol(argv[++i]);
    else if (!std::strcmp(argv[i], "--trace") && i + 1 < argc) trace = std::atol(argv[++i]);
    else if (!std::strcmp(argv[i], "--png") && i + 1 < argc) png = argv[++i];
    else if (!std::strcmp(argv[i], "--font") && i + 1 < argc) font = argv[++i];
    else if (!std::strcmp(argv[i], "--dump-font")) dump_font = true;
    else if (!std::strcmp(argv[i], "--dump-vram") && i + 1 < argc) vram_dump = argv[++i];
    else if (!std::strcmp(argv[i], "--ipl-key")) press_ipl = true;
    else if (!std::strcmp(argv[i], "--key-b")) key_b = true;
    else {
      std::fprintf(stderr,
                   "usage: spc_headless --rom spcall.rom [--frames N] [--trace N] [--ipl-key] [--key-b]\n"
                   "                    [--font MC6847.ROM] [--png out.png] [--dump-vram f] [--dump-font]\n");
      return 2;
    }
  }
  if (rom.empty()) { std::fprintf(stderr, "--rom required\n"); return 2; }

  Machine m;
  std::string err;
  if (!m.load_rom_file(rom, &err)) { std::fprintf(stderr, "error: %s\n", err.c_str()); return 1; }
  m.reset();
  if (press_ipl) m.key(9, 0, true);   // LINE.9 bit0 = IPL 키
  if (key_b) m.key(3, 4, true);       // LINE.3 bit4 = 'B' (BASIC 선택)

  uint64_t vram_writes = 0, ipl_toggles = 0, io_total = 0;
  std::set<uint16_t> seen;
  auto note = [&](const char* what, uint16_t pc) {
    std::printf("[%10llu T | frame %3llu] PC=%04X  %s\n", (unsigned long long)m.cpu.total_cycles,
                (unsigned long long)m.frame_count, pc, what);
  };
  m.on_io = [&](bool w, uint16_t port, uint8_t v) {
    ++io_total;
    if (w && (port & 0xE000) == 0x0000) ++vram_writes;
    if ((port & 0xE000) == 0xA000) {
      ++ipl_toggles;
      char b[64]; std::snprintf(b, sizeof b, "IPL toggle -> %s", m.mem.ipl() ? "ROM" : "RAM");
      note(b, m.cpu.PC);
    }
    if ((port & 0xE000) == 0x2000 && w) { char b[64]; std::snprintf(b, sizeof b, "GMODE <- %02X", v); note(b, m.cpu.PC); }
  };

  const uint16_t marks[] = {0x0000, 0xFB00, 0xFB2C, 0xFB23, 0xFF08, 0xFE9F, 0x0038, 0x004A, 0x0056, 0x1418};
  long n = 0;
  bool irq_seen = false;
  const uint64_t target_frame = uint64_t(frames);
  while (m.frame_count < target_frame) {
    uint16_t pc = m.cpu.PC;
    for (uint16_t mk : marks) {
      if (pc == mk && !seen.count(mk)) {
        seen.insert(mk);
        char b[48]; std::snprintf(b, sizeof b, "reached %04X (IM=%d IFF1=%d)", mk, m.cpu.IM, m.cpu.IFF1);
        note(b, pc);
        if (mk == 0x0038) irq_seen = true;
      }
    }
    if (trace > 0 && n < trace) {
      std::printf("%04X  A=%02X F=%02X BC=%04X DE=%04X HL=%04X SP=%04X\n", pc, m.cpu.A(), m.cpu.F(),
                  m.cpu.BC(), m.cpu.DE(), m.cpu.HL(), m.cpu.SP);
    }
    m.step();
    ++n;
  }

  {  // 텍스트 페이지(32x16) 덤프: 코드 0x20~0x7E는 ASCII로 표시
    int page = ((m.gmode >> 4) & 3) * 0x200;
    std::printf("--- text page (gmode=%02X page=%04X) ---\n", m.gmode, page);
    for (int r = 0; r < 16; ++r) {
      char line[33];
      for (int c = 0; c < 32; ++c) {
        uint8_t ch = m.mem.vram_read(uint16_t(page + r * 32 + c));
        line[c] = (ch >= 0x20 && ch < 0x7F) ? char(ch) : '.';
      }
      line[32] = 0;
      std::printf("|%s|\n", line);
    }
  }
  if (dump_font) {
    for (int ch : {0x41, 0x53, 0x20, 0x30}) {
      std::printf("char %02X @%04X:", ch, 0x1000 + ch * 16);
      for (int i = 0; i < 16; ++i) std::printf(" %02X", m.mem.vram_read(uint16_t(0x1000 + ch * 16 + i)));
      std::printf("\n");
    }
  }
  if (!vram_dump.empty()) {
    FILE* vf = nullptr;
    if (fopen_s(&vf, vram_dump.c_str(), "wb") == 0 && vf) { std::fwrite(m.mem.vram(), 1, 8192, vf); std::fclose(vf); }
  }
  if (!png.empty()) {
    static uint32_t fb[kScreenW * kScreenH];
    Mc6847 vdg;
    if (!font.empty()) {
      uint8_t fbuf[1024];
      size_t fn = 0;
      if (!read_file(font, fbuf, sizeof fbuf, &fn) || !vdg.load_font(fbuf, fn))
        std::printf("warning: font %s not loaded (need exactly 512 bytes)\n", font.c_str());
    }
    vdg.render(m.mem, m.gmode, fb);
    if (spc::write_png(png.c_str(), fb, kScreenW, kScreenH, 2)) std::printf("wrote %s\n", png.c_str());
    else std::printf("failed to write %s\n", png.c_str());
  }
  std::printf("--- summary ---\n");
  std::printf("instructions=%ld cycles=%llu frames=%llu\n", n, (unsigned long long)m.cpu.total_cycles,
              (unsigned long long)m.frame_count);
  std::printf("final PC=%04X IM=%d IFF1=%d halted=%d IPL=%s\n", m.cpu.PC, m.cpu.IM, m.cpu.IFF1, m.cpu.halted,
              m.mem.ipl() ? "ROM" : "RAM");
  std::printf("vram_writes=%llu ipl_toggles=%llu io_accesses=%llu irq_seen=%d\n", (unsigned long long)vram_writes,
              (unsigned long long)ipl_toggles, (unsigned long long)io_total, irq_seen ? 1 : 0);
  return 0;
}
