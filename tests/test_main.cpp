// 코어 단위 테스트 (프레임워크 없이 최소 구성; 이후 Catch2로 이전 가능)
#include <cstdio>
#include <cstring>
#include <vector>

#include "core/keymap.h"
#include "core/machine.h"
#include "core/mc6847.h"
#include "core/z80/z80.h"

using namespace spc;

namespace {
int g_fail = 0, g_run = 0;
#define CHECK(c) do { ++g_run; if (!(c)) { ++g_fail; std::printf("FAIL %s:%d  %s\n", __FILE__, __LINE__, #c); } } while (0)

struct FlatBus : IZ80Bus {
  std::vector<uint8_t> m = std::vector<uint8_t>(65536);
  uint8_t last_out = 0; uint16_t last_port = 0;
  uint8_t mem_read(uint16_t a) override { return m[a]; }
  void mem_write(uint16_t a, uint8_t v) override { m[a] = v; }
  uint8_t io_read(uint16_t p) override { return uint8_t(p); }
  void io_write(uint16_t p, uint8_t v) override { last_port = p; last_out = v; }
  void load(uint16_t at, std::initializer_list<uint8_t> b) { for (auto x : b) m[at++] = x; }
};

void test_ld_add() {
  FlatBus b; Z80 c(b);
  b.load(0, {0x3E, 0x7F, 0xC6, 0x01, 0x76});      // LD A,7F; ADD A,1; HALT
  c.reset(); c.PC = 0;
  c.step(); c.step();
  CHECK(c.A() == 0x80);
  CHECK(c.F() & FLAG_S); CHECK(c.F() & FLAG_P);   // 오버플로 V
  CHECK(c.F() & FLAG_H); CHECK(!(c.F() & FLAG_C));
}

void test_sub_cp() {
  FlatBus b; Z80 c(b);
  b.load(0, {0x3E, 0x10, 0xD6, 0x20, 0xFE, 0xF0});  // LD A,10; SUB 20; CP F0
  c.reset(); c.PC = 0;
  c.step(); c.step();
  CHECK(c.A() == 0xF0); CHECK(c.F() & FLAG_C); CHECK(c.F() & FLAG_N);
  c.step();                                        // CP F0 : Z
  CHECK(c.F() & FLAG_Z);
}

void test_stack_call_ret() {
  FlatBus b; Z80 c(b);
  b.load(0x0000, {0x31, 0x00, 0x80, 0xCD, 0x10, 0x00, 0x76});  // LD SP,8000; CALL 0010; HALT
  b.load(0x0010, {0x3E, 0x42, 0xC9});                          // LD A,42; RET
  c.reset(); c.PC = 0;
  for (int i = 0; i < 4; ++i) c.step();
  CHECK(c.A() == 0x42); CHECK(c.PC == 0x0006); CHECK(c.SP == 0x8000);
}

void test_ldir() {
  FlatBus b; Z80 c(b);
  b.load(0, {0x21, 0x00, 0x10, 0x11, 0x00, 0x20, 0x01, 0x04, 0x00, 0xED, 0xB0, 0x76});
  b.load(0x1000, {1, 2, 3, 4});
  c.reset(); c.PC = 0;
  for (int i = 0; i < 3; ++i) c.step();
  int cycles = 0;
  while (!c.halted && cycles < 100) { c.step(); ++cycles; }
  CHECK(b.m[0x2000] == 1 && b.m[0x2003] == 4);
  CHECK(c.BC() == 0);
}

void test_ix() {
  FlatBus b; Z80 c(b);
  b.load(0, {0xDD, 0x21, 0x00, 0x30, 0xDD, 0x36, 0x05, 0x99, 0xDD, 0x7E, 0x05});  // LD IX,3000; LD (IX+5),99; LD A,(IX+5)
  c.reset(); c.PC = 0;
  int t1 = c.step(), t2 = c.step(), t3 = c.step();
  CHECK(c.IX == 0x3000); CHECK(b.m[0x3005] == 0x99); CHECK(c.A() == 0x99);
  CHECK(t1 == 14); CHECK(t2 == 19); CHECK(t3 == 19);
}

void test_cb_bit() {
  FlatBus b; Z80 c(b);
  b.load(0, {0x3E, 0x80, 0xCB, 0x7F, 0xCB, 0x47});  // LD A,80; BIT 7,A; BIT 0,A
  c.reset(); c.PC = 0;
  c.step(); c.step();
  CHECK(!(c.F() & FLAG_Z));
  c.step();
  CHECK(c.F() & FLAG_Z);
}

void test_in_out() {
  FlatBus b; Z80 c(b);
  b.load(0, {0x01, 0x01, 0x40, 0x3E, 0x55, 0xED, 0x79, 0x3E, 0x80, 0xDB, 0x09});
  c.reset(); c.PC = 0;
  c.step(); c.step(); c.step();                     // LD BC,4001; LD A,55; OUT (C),A
  CHECK(b.last_port == 0x4001 && b.last_out == 0x55);
  c.step(); c.step();                               // LD A,80; IN A,(09)
  CHECK(c.A() == 0x09);                             // io_read가 하위 8비트 반환 (포트 = 0x8009)
}

void test_interrupt_im1() {
  FlatBus b; Z80 c(b);
  b.load(0, {0xED, 0x56, 0xFB, 0x00, 0x00, 0x00});  // IM 1; EI; NOP...
  b.load(0x38, {0xC9});
  c.reset(); c.PC = 0; c.SP = 0x8000;
  c.step(); c.step();                               // IM1, EI (직후 1명령은 수락 보류)
  c.set_irq(true);
  c.step();                                         // NOP 실행 (EI 직후 보호)
  CHECK(c.PC == 0x0004);
  int t = c.step();                                 // 인터럽트 수락
  CHECK(c.PC == 0x0038); CHECK(t == 13); CHECK(!c.IFF1);
}

void test_daa() {
  FlatBus b; Z80 c(b);
  b.load(0, {0x3E, 0x15, 0xC6, 0x27, 0x27});        // 15 + 27 = 3C -> DAA -> 42
  c.reset(); c.PC = 0;
  c.step(); c.step(); c.step();
  CHECK(c.A() == 0x42);
}

void test_memory_ipl() {
  Memory m;
  std::vector<uint8_t> rom(32768, 0xAA);
  rom[0] = 0xC3; rom[0x7B00] = 0x21;
  CHECK(m.load_rom(rom.data(), rom.size()));
  CHECK(!m.load_rom(rom.data(), 100));
  CHECK(m.ipl());
  CHECK(m.read(0x0000) == 0xC3);
  CHECK(m.read(0xFB00) == 0x21);                    // 상위 미러 (§14.1)
  m.write(0xFB00, 0x55);                            // 쓰기는 RAM
  CHECK(m.read(0xFB00) == 0x21);
  m.toggle_ipl();
  CHECK(m.read(0xFB00) == 0x55);
}

void test_machine_io() {
  Machine m;
  m.io_write(0x4000, 0x0E);                          // PSG R14 선택
  m.tape_in_level = true;
  uint8_t v = m.io_read(0x4001);
  CHECK((v & 0x80) && (v & 0x40));                   // 입력 High, 모터 정지
  m.io_write(0x6000, 0x03);
  m.io_write(0x6000, 0x01);                          // bit1 하강 → 모터 토글
  CHECK(m.motor);
  v = m.io_read(0x4001);
  CHECK(!(v & 0x40));
  m.io_write(0x6000, 0x03);
  m.io_write(0x6000, 0x01);
  CHECK(!m.motor);
  m.key(9, 0, true);
  CHECK((m.io_read(0x8009) & 0x01) == 0);
  CHECK(m.io_read(0x800F) == 0xFF);
  m.io_write(0x0010, 0x77);
  CHECK(m.io_read(0x0010) == 0x77);
}
void test_keymap_unique() {
  // 모든 SPC 키는 서로 다른 매트릭스 위치를 가져야 하고 범위 안이어야 한다
  bool seen[10][8] = {};
  bool ok = true;
  for (int i = 0; i < int(SpcKey::Count); ++i) {
    auto p = kMatrix[i];
    if (p.line < 0 || p.line > 9 || p.bit < 0 || p.bit > 7) { ok = false; continue; }
    if (seen[p.line][p.bit]) ok = false;
    seen[p.line][p.bit] = true;
  }
  CHECK(ok);
}

void test_vdg_text() {
  Memory mem;
  Mc6847 vdg;
  static uint32_t fb[kScreenW * kScreenH];
  vdg.render(mem, 0x00, fb);                       // 폰트 없이도 크래시 없이 렌더
  CHECK(fb[0] == 0xFF263016);                      // 텍스트 보더 = Black
  CHECK(fb[kBorderY * kScreenW + kBorderX] == 0xFF007C00);  // CSS0 배경
  vdg.render(mem, 0x88, fb);                       // 그래픽 + CSS=1 -> 보더 Buff
  CHECK(fb[0] == 0xFFBFC8AD);
}
}  // namespace

int main() {
  test_keymap_unique(); test_vdg_text();
  test_ld_add(); test_sub_cp(); test_stack_call_ret(); test_ldir(); test_ix();
  test_cb_bit(); test_in_out(); test_interrupt_im1(); test_daa();
  test_memory_ipl(); test_machine_io();
  std::printf("%d checks, %d failed\n", g_run, g_fail);
  return g_fail ? 1 : 0;
}
