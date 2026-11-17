#pragma once
#include <cstdint>
#include <functional>
#include <string>

#include "core/memory.h"
#include "core/z80/z80.h"

namespace spc {

constexpr int kCpuHz = 4000000;
constexpr int kLinesPerFrame = 262;
constexpr int kFsyncLine = 216;           // §18.4 (구현 중 트레이스로 보정)
constexpr int kCyclesPerFrame = 66817;    // 4,000,000 / 59.86Hz (VDG 3.579545MHz*2/(456*262))

// 장치 + 버스 + 스케줄러. CPU는 IZ80Bus 를 통해서만 장치와 통신한다.
class Machine : public IZ80Bus {
public:
  Machine();

  bool load_rom_file(const std::string& path, std::string* err = nullptr);
  bool load_rom(const uint8_t* data, size_t size) { return mem.load_rom(data, size); }
  void reset();

  // 실행
  int step();                 // 명령 1개 (+장치 진행). 소요 T-state 반환
  void run_frame();           // 1프레임 (262라인)

  // 키보드 (line 0-9, bit 0-7), 눌림 = 비트 0
  void key(int line, int bit, bool down);

  // IZ80Bus
  uint8_t mem_read(uint16_t a) override { return mem.read(a); }
  void    mem_write(uint16_t a, uint8_t v) override { mem.write(a, v); }
  uint8_t io_read(uint16_t port) override;
  void    io_write(uint16_t port, uint8_t v) override;

  // 디버그/트레이스 훅 (I/O 접근 기록용)
  std::function<void(bool is_write, uint16_t port, uint8_t value)> on_io;

  Memory mem;
  Z80 cpu;

  // 장치 상태 (읽기 전용으로 노출)
  uint8_t gmode = 0;                 // 0x2000 영역
  uint8_t psg_reg[16] = {};
  uint8_t psg_addr = 0;
  uint8_t kbd[16];                   // 키보드 라인, 눌림 = 0 (10~15는 0xFF)
  uint8_t cass_out = 0;              // 0x6000 마지막 쓴 값
  bool    motor = false;             // 카세트 모터 (bit1 하강 에지 토글)
  bool    tape_in_level = false;     // 카세트 입력 레벨 (테이프 구현 전까지 0)
  uint64_t frame_count = 0;
  int      line = 0;

private:
  void advance_devices(int cycles);
  int  line_cycle_acc_ = 0;
  int  line_budget_ = 0;
};

}  // namespace spc
