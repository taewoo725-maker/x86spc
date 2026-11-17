#pragma once
#include <cstdint>

namespace spc {

// CPU가 외부와 통신하는 인터페이스 (Bus가 구현)
struct IZ80Bus {
  virtual ~IZ80Bus() = default;
  virtual uint8_t mem_read(uint16_t addr) = 0;
  virtual void    mem_write(uint16_t addr, uint8_t v) = 0;
  virtual uint8_t io_read(uint16_t port) = 0;
  virtual void    io_write(uint16_t port, uint8_t v) = 0;
};

enum : uint8_t { FLAG_C = 0x01, FLAG_N = 0x02, FLAG_P = 0x04, FLAG_X = 0x08,
                 FLAG_H = 0x10, FLAG_Y = 0x20, FLAG_Z = 0x40, FLAG_S = 0x80 };

class Z80 {
public:
  explicit Z80(IZ80Bus& bus) : bus_(bus) { reset(); }

  void reset();
  // 명령 1개(또는 인터럽트 수락)를 실행하고 소요 T-state를 반환
  int step();
  void set_irq(bool level) { irq_ = level; }

  // 레지스터 접근 (디버거/테스트/세이브스테이트용)
  uint8_t  A() const { return r_[7]; }
  uint8_t  F() const { return f_; }
  uint16_t BC() const { return pair(0); }
  uint16_t DE() const { return pair(2); }
  uint16_t HL() const { return pair(4); }
  uint16_t AF() const { return uint16_t(r_[7] << 8 | f_); }
  uint16_t PC = 0, SP = 0xFFFF, IX = 0xFFFF, IY = 0xFFFF;
  uint8_t  I = 0, R = 0, IM = 0;
  bool     IFF1 = false, IFF2 = false, halted = false;
  uint64_t total_cycles = 0;

  void set_A(uint8_t v) { r_[7] = v; }
  void set_F(uint8_t v) { f_ = v; }
  void set_BC(uint16_t v) { setpair(0, v); }
  void set_DE(uint16_t v) { setpair(2, v); }
  void set_HL(uint16_t v) { setpair(4, v); }

private:
  uint16_t pair(int p) const { return uint16_t(r_[p] << 8 | r_[p + 1]); }
  void setpair(int p, uint16_t v) { r_[p] = uint8_t(v >> 8); r_[p + 1] = uint8_t(v); }

  // 메모리/IO 헬퍼
  uint8_t rd(uint16_t a) { return bus_.mem_read(a); }
  void    wr(uint16_t a, uint8_t v) { bus_.mem_write(a, v); }
  uint8_t fetch() { return rd(PC++); }
  uint16_t fetch16() { uint8_t l = fetch(); uint8_t h = fetch(); return uint16_t(h << 8 | l); }
  uint16_t rd16(uint16_t a) { uint8_t l = rd(a); uint8_t h = rd(uint16_t(a + 1)); return uint16_t(h << 8 | l); }
  void wr16(uint16_t a, uint16_t v) { wr(a, uint8_t(v)); wr(uint16_t(a + 1), uint8_t(v >> 8)); }
  void push(uint16_t v) { SP--; wr(SP, uint8_t(v >> 8)); SP--; wr(SP, uint8_t(v)); }
  uint16_t pop() { uint16_t v = rd16(SP); SP += 2; return v; }

  // ALU
  void alu(int op, uint8_t v);
  uint8_t inc8(uint8_t v);
  uint8_t dec8(uint8_t v);
  uint8_t rot(int op, uint8_t v);
  void daa();
  uint16_t add16(uint16_t a, uint16_t b);
  void adc16(uint16_t b);
  void sbc16(uint16_t b);
  bool cond(int cc) const;
  uint16_t getrp(int p, uint16_t* idx) const;  // BC, DE, HL(or IX/IY), SP
  void setrp(int p, uint16_t v, uint16_t* idx);
  int exec_cb(uint16_t* idx);
  int exec_ed();
  int exec_main(uint8_t op, uint16_t* idx);
  int interrupt();

  uint8_t get_r(int i, uint16_t* idx);
  void set_r(int i, uint8_t v, uint16_t* idx);

  IZ80Bus& bus_;
  uint8_t r_[8] = {};        // B C D E H L (unused) A
  uint8_t f_ = 0;
  uint8_t r2_[8] = {};       // 보조 레지스터
  uint8_t f2_ = 0;
  uint16_t wz_ = 0;
  bool irq_ = false;
  bool ei_delay_ = false;
  // 현재 명령의 인덱스 변위 계산 결과
  uint16_t idx_addr_ = 0;
  bool disp_used_ = false;   // 이번 명령이 (IX+d) 변위를 사용했는가
};

}  // namespace spc
