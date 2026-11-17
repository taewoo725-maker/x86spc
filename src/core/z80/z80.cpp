#include "core/z80/z80.h"

namespace spc {

namespace {
struct ParityTable {
  uint8_t t[256];
  constexpr ParityTable() : t() {
    for (int i = 0; i < 256; ++i) {
      int b = 0;
      for (int k = 0; k < 8; ++k) b += (i >> k) & 1;
      t[i] = (b % 2 == 0) ? FLAG_P : 0;
    }
  }
};
constexpr ParityTable kPar;

inline uint8_t szxy(uint8_t v) { return uint8_t((v & (FLAG_S | FLAG_X | FLAG_Y)) | (v == 0 ? FLAG_Z : 0)); }
inline uint8_t szxyp(uint8_t v) { return uint8_t(szxy(v) | kPar.t[v]); }
}  // namespace

void Z80::reset() {
  for (auto& x : r_) x = 0xFF;
  for (auto& x : r2_) x = 0xFF;
  f_ = f2_ = 0xFF;
  PC = 0; SP = 0xFFFF; IX = IY = 0xFFFF;
  I = R = 0; IM = 0; IFF1 = IFF2 = false; halted = false;
  wz_ = 0; irq_ = false; ei_delay_ = false;
}

// ---------------------------------------------------------------- 레지스터 접근
// idx: nullptr이면 HL, 아니면 IX/IY. i==4/5는 H/L 또는 IXH/IXL
uint8_t Z80::get_r(int i, uint16_t* idx) {
  switch (i) {
    case 4: return idx ? uint8_t(*idx >> 8) : r_[4];
    case 5: return idx ? uint8_t(*idx) : r_[5];
    case 6: return rd(idx ? idx_addr_ : HL());
    default: return r_[i];
  }
}
void Z80::set_r(int i, uint8_t v, uint16_t* idx) {
  switch (i) {
    case 4: if (idx) *idx = uint16_t((*idx & 0x00FF) | (v << 8)); else r_[4] = v; break;
    case 5: if (idx) *idx = uint16_t((*idx & 0xFF00) | v); else r_[5] = v; break;
    case 6: wr(idx ? idx_addr_ : HL(), v); break;
    default: r_[i] = v;
  }
}

uint16_t Z80::getrp(int p, uint16_t* idx) const {
  switch (p) {
    case 0: return pair(0);
    case 1: return pair(2);
    case 2: return idx ? *idx : pair(4);
    default: return SP;
  }
}
void Z80::setrp(int p, uint16_t v, uint16_t* idx) {
  switch (p) {
    case 0: setpair(0, v); break;
    case 1: setpair(2, v); break;
    case 2: if (idx) *idx = v; else setpair(4, v); break;
    default: SP = v;
  }
}

bool Z80::cond(int cc) const {
  switch (cc) {
    case 0: return !(f_ & FLAG_Z);
    case 1: return f_ & FLAG_Z;
    case 2: return !(f_ & FLAG_C);
    case 3: return f_ & FLAG_C;
    case 4: return !(f_ & FLAG_P);
    case 5: return f_ & FLAG_P;
    case 6: return !(f_ & FLAG_S);
    default: return f_ & FLAG_S;
  }
}

// ---------------------------------------------------------------- ALU
void Z80::alu(int op, uint8_t v) {
  uint8_t a = r_[7];
  int res;
  switch (op) {
    case 0: case 1: {  // ADD, ADC
      int c = (op == 1) ? (f_ & FLAG_C) : 0;
      res = a + v + c;
      uint8_t r8 = uint8_t(res);
      f_ = uint8_t(szxy(r8) | ((a ^ v ^ res) & FLAG_H) |
                   (((a ^ res) & (v ^ res) & 0x80) ? FLAG_P : 0) | ((res >> 8) & FLAG_C));
      r_[7] = r8;
      break;
    }
    case 2: case 3: case 7: {  // SUB, SBC, CP
      int c = (op == 3) ? (f_ & FLAG_C) : 0;
      res = a - v - c;
      uint8_t r8 = uint8_t(res);
      // CP: S/Z는 결과, X/Y는 피연산자에서
      if (op == 7) f_ = uint8_t((szxy(r8) & (FLAG_S | FLAG_Z)) | (v & (FLAG_X | FLAG_Y)));
      else f_ = szxy(r8);
      f_ |= uint8_t(((a ^ v ^ res) & FLAG_H) | (((a ^ v) & (a ^ res) & 0x80) ? FLAG_P : 0) |
                    FLAG_N | ((res >> 8) & FLAG_C));
      if (op != 7) r_[7] = r8;
      break;
    }
    case 4: r_[7] = a & v; f_ = uint8_t(szxyp(r_[7]) | FLAG_H); break;
    case 5: r_[7] = a ^ v; f_ = szxyp(r_[7]); break;
    default: r_[7] = a | v; f_ = szxyp(r_[7]); break;
  }
}

uint8_t Z80::inc8(uint8_t v) {
  uint8_t r8 = uint8_t(v + 1);
  f_ = uint8_t((f_ & FLAG_C) | szxy(r8) | ((v & 0x0F) == 0x0F ? FLAG_H : 0) | (v == 0x7F ? FLAG_P : 0));
  return r8;
}
uint8_t Z80::dec8(uint8_t v) {
  uint8_t r8 = uint8_t(v - 1);
  f_ = uint8_t((f_ & FLAG_C) | szxy(r8) | FLAG_N | ((v & 0x0F) == 0 ? FLAG_H : 0) | (v == 0x80 ? FLAG_P : 0));
  return r8;
}

uint8_t Z80::rot(int op, uint8_t v) {
  uint8_t c, r8;
  switch (op) {
    case 0: c = v >> 7; r8 = uint8_t((v << 1) | c); break;                    // RLC
    case 1: c = v & 1;  r8 = uint8_t((v >> 1) | (c << 7)); break;             // RRC
    case 2: c = v >> 7; r8 = uint8_t((v << 1) | (f_ & FLAG_C)); break;        // RL
    case 3: c = v & 1;  r8 = uint8_t((v >> 1) | ((f_ & FLAG_C) << 7)); break; // RR
    case 4: c = v >> 7; r8 = uint8_t(v << 1); break;                          // SLA
    case 5: c = v & 1;  r8 = uint8_t((v >> 1) | (v & 0x80)); break;           // SRA
    case 6: c = v >> 7; r8 = uint8_t((v << 1) | 1); break;                    // SLL (비공식)
    default: c = v & 1; r8 = uint8_t(v >> 1); break;                          // SRL
  }
  f_ = uint8_t(szxyp(r8) | c);
  return r8;
}

void Z80::daa() {
  uint8_t a = r_[7], add = 0, c = f_ & FLAG_C;
  if ((f_ & FLAG_H) || (a & 0x0F) > 9) add |= 0x06;
  if (c || a > 0x99) { add |= 0x60; c = FLAG_C; }
  uint8_t r8;
  uint8_t h;
  if (f_ & FLAG_N) { r8 = uint8_t(a - add); h = ((f_ & FLAG_H) && (a & 0x0F) < 6) ? FLAG_H : 0; }
  else { r8 = uint8_t(a + add); h = ((a & 0x0F) > 9) ? FLAG_H : 0; }
  f_ = uint8_t(szxyp(r8) | (f_ & FLAG_N) | h | c);
  r_[7] = r8;
}

uint16_t Z80::add16(uint16_t a, uint16_t b) {
  uint32_t res = uint32_t(a) + b;
  f_ = uint8_t((f_ & (FLAG_S | FLAG_Z | FLAG_P)) | ((res >> 8) & (FLAG_X | FLAG_Y)) |
               (((a ^ b ^ res) >> 8) & FLAG_H) | ((res >> 16) & FLAG_C));
  wz_ = uint16_t(a + 1);
  return uint16_t(res);
}
void Z80::adc16(uint16_t b) {
  uint16_t a = pair(4);
  uint32_t res = uint32_t(a) + b + (f_ & FLAG_C);
  uint16_t r16 = uint16_t(res);
  f_ = uint8_t(((r16 >> 8) & (FLAG_S | FLAG_X | FLAG_Y)) | (r16 == 0 ? FLAG_Z : 0) |
               (((a ^ b ^ res) >> 8) & FLAG_H) | (((a ^ r16) & (b ^ r16) & 0x8000) ? FLAG_P : 0) |
               ((res >> 16) & FLAG_C));
  wz_ = uint16_t(a + 1);
  setpair(4, r16);
}
void Z80::sbc16(uint16_t b) {
  uint16_t a = pair(4);
  uint32_t res = uint32_t(a) - b - (f_ & FLAG_C);
  uint16_t r16 = uint16_t(res);
  f_ = uint8_t(((r16 >> 8) & (FLAG_S | FLAG_X | FLAG_Y)) | (r16 == 0 ? FLAG_Z : 0) |
               (((a ^ b ^ res) >> 8) & FLAG_H) | (((a ^ b) & (a ^ r16) & 0x8000) ? FLAG_P : 0) |
               FLAG_N | ((res >> 16) & FLAG_C));
  wz_ = uint16_t(a + 1);
  setpair(4, r16);
}

// ---------------------------------------------------------------- CB
int Z80::exec_cb(uint16_t* idx) {
  uint8_t op;
  if (idx) {  // DD CB d op : 변위가 opcode보다 먼저 온다
    idx_addr_ = uint16_t(*idx + int8_t(fetch()));
    op = fetch();
  } else {
    op = fetch();
    R = uint8_t((R & 0x80) | ((R + 1) & 0x7F));
  }
  int x = op >> 6, y = (op >> 3) & 7, z = op & 7;
  if (idx) {
    uint8_t v = rd(idx_addr_);
    wz_ = idx_addr_;
    if (x == 1) {  // BIT
      uint8_t t = uint8_t(v & (1 << y));
      f_ = uint8_t((f_ & FLAG_C) | FLAG_H | (t & FLAG_S) | (t ? 0 : (FLAG_Z | FLAG_P)) |
                   ((idx_addr_ >> 8) & (FLAG_X | FLAG_Y)));
      return 20;
    }
    uint8_t res;
    if (x == 0) res = rot(y, v);
    else if (x == 2) res = uint8_t(v & ~(1 << y));
    else res = uint8_t(v | (1 << y));
    wr(idx_addr_, res);
    if (z != 6) r_[z] = res;  // 비공식: 레지스터에도 복사
    return 23;
  }
  if (x == 1) {
    uint8_t v = get_r(z, nullptr);
    uint8_t t = uint8_t(v & (1 << y));
    uint8_t xy = (z == 6) ? uint8_t((wz_ >> 8) & (FLAG_X | FLAG_Y)) : uint8_t(v & (FLAG_X | FLAG_Y));
    f_ = uint8_t((f_ & FLAG_C) | FLAG_H | (t & FLAG_S) | (t ? 0 : (FLAG_Z | FLAG_P)) | xy);
    return z == 6 ? 12 : 8;
  }
  uint8_t v = get_r(z, nullptr), res;
  if (x == 0) res = rot(y, v);
  else if (x == 2) res = uint8_t(v & ~(1 << y));
  else res = uint8_t(v | (1 << y));
  set_r(z, res, nullptr);
  return z == 6 ? 15 : 8;
}

// ---------------------------------------------------------------- ED
int Z80::exec_ed() {
  uint8_t op = fetch();
  R = uint8_t((R & 0x80) | ((R + 1) & 0x7F));
  int x = op >> 6, y = (op >> 3) & 7, z = op & 7, p = y >> 1, q = y & 1;
  if (x == 1) {
    switch (z) {
      case 0: {  // IN r,(C)
        uint16_t port = BC();
        uint8_t v = bus_.io_read(port);
        wz_ = uint16_t(port + 1);
        f_ = uint8_t((f_ & FLAG_C) | szxyp(v));
        if (y != 6) r_[y] = v;
        return 12;
      }
      case 1: {  // OUT (C),r
        uint16_t port = BC();
        bus_.io_write(port, y == 6 ? 0 : r_[y]);
        wz_ = uint16_t(port + 1);
        return 12;
      }
      case 2:
        if (q == 0) sbc16(getrp(p, nullptr)); else adc16(getrp(p, nullptr));
        return 15;
      case 3: {
        uint16_t nn = fetch16();
        if (q == 0) wr16(nn, getrp(p, nullptr)); else setrp(p, rd16(nn), nullptr);
        wz_ = uint16_t(nn + 1);
        return 20;
      }
      case 4: {  // NEG
        uint8_t a = r_[7];
        r_[7] = 0;
        alu(2, a);
        return 8;
      }
      case 5:  // RETN / RETI
        IFF1 = IFF2;
        PC = pop();
        wz_ = PC;
        return 14;
      case 6: IM = uint8_t((y & 3) == 0 ? 0 : ((y & 3) == 2 ? 1 : 2)); if ((y & 3) == 1) IM = 0; return 8;
      case 7:
        switch (y) {
          case 0: I = r_[7]; return 9;
          case 1: R = r_[7]; return 9;
          case 2: r_[7] = I; f_ = uint8_t((f_ & FLAG_C) | szxy(r_[7]) | (IFF2 ? FLAG_P : 0)); return 9;
          case 3: r_[7] = R; f_ = uint8_t((f_ & FLAG_C) | szxy(r_[7]) | (IFF2 ? FLAG_P : 0)); return 9;
          case 4: {  // RRD
            uint8_t m = rd(HL());
            uint8_t a = r_[7];
            wr(HL(), uint8_t((a << 4) | (m >> 4)));
            r_[7] = uint8_t((a & 0xF0) | (m & 0x0F));
            f_ = uint8_t((f_ & FLAG_C) | szxyp(r_[7]));
            wz_ = uint16_t(HL() + 1);
            return 18;
          }
          case 5: {  // RLD
            uint8_t m = rd(HL());
            uint8_t a = r_[7];
            wr(HL(), uint8_t((m << 4) | (a & 0x0F)));
            r_[7] = uint8_t((a & 0xF0) | (m >> 4));
            f_ = uint8_t((f_ & FLAG_C) | szxyp(r_[7]));
            wz_ = uint16_t(HL() + 1);
            return 18;
          }
          default: return 8;
        }
    }
  }
  if (x == 2 && z < 4 && y >= 4) {  // 블록 명령
    bool dec = y & 1;       // LDD..: 감소
    bool rep = y & 2;       // LDIR..: 반복
    int kind = z;           // 0 LD, 1 CP, 2 IN, 3 OUT
    int d = dec ? -1 : 1;
    int cycles = 16;
    switch (kind) {
      case 0: {
        uint8_t v = rd(HL());
        wr(DE(), v);
        setpair(4, uint16_t(HL() + d));
        setpair(2, uint16_t(DE() + d));
        setpair(0, uint16_t(BC() - 1));
        uint8_t n = uint8_t(v + r_[7]);
        f_ = uint8_t((f_ & (FLAG_S | FLAG_Z | FLAG_C)) | (n & FLAG_X) | ((n & 2) << 4) | (BC() ? FLAG_P : 0));
        if (rep && BC()) { PC = uint16_t(PC - 2); wz_ = uint16_t(PC + 1); cycles = 21; }
        break;
      }
      case 1: {
        uint8_t v = rd(HL());
        uint8_t a = r_[7];
        uint8_t res = uint8_t(a - v);
        uint8_t h = ((a ^ v ^ res) & FLAG_H) ? FLAG_H : 0;
        setpair(4, uint16_t(HL() + d));
        setpair(0, uint16_t(BC() - 1));
        uint8_t n = uint8_t(res - (h ? 1 : 0));
        f_ = uint8_t((f_ & FLAG_C) | (res & FLAG_S) | (res == 0 ? FLAG_Z : 0) | h | FLAG_N |
                     (n & FLAG_X) | ((n & 2) << 4) | (BC() ? FLAG_P : 0));
        wz_ = uint16_t(wz_ + d);
        if (rep && BC() && res != 0) { PC = uint16_t(PC - 2); wz_ = uint16_t(PC + 1); cycles = 21; }
        break;
      }
      case 2: {
        uint8_t v = bus_.io_read(BC());
        wr(HL(), v);
        wz_ = uint16_t(BC() + d);
        r_[0] = uint8_t(r_[0] - 1);
        setpair(4, uint16_t(HL() + d));
        int k = v + ((r_[1] + d) & 0xFF);
        f_ = uint8_t(szxy(r_[0]) | ((v & 0x80) ? FLAG_N : 0) | (k > 255 ? (FLAG_H | FLAG_C) : 0) |
                     kPar.t[(k & 7) ^ r_[0]]);
        if (rep && r_[0]) { PC = uint16_t(PC - 2); cycles = 21; }
        break;
      }
      default: {
        uint8_t v = rd(HL());
        r_[0] = uint8_t(r_[0] - 1);
        bus_.io_write(BC(), v);
        wz_ = uint16_t(BC() + d);
        setpair(4, uint16_t(HL() + d));
        int k = v + r_[5];
        f_ = uint8_t(szxy(r_[0]) | ((v & 0x80) ? FLAG_N : 0) | (k > 255 ? (FLAG_H | FLAG_C) : 0) |
                     kPar.t[(k & 7) ^ r_[0]]);
        if (rep && r_[0]) { PC = uint16_t(PC - 2); cycles = 21; }
        break;
      }
    }
    return cycles;
  }
  return 8;  // 미정의 ED xx = NOP
}

// ---------------------------------------------------------------- 메인
int Z80::exec_main(uint8_t op, uint16_t* idx) {
  int x = op >> 6, y = (op >> 3) & 7, z = op & 7, p = y >> 1, q = y & 1;
  const bool ix = idx != nullptr;
  // (IX+d) 변위 읽기 헬퍼: (HL)을 쓰는 명령에서만 호출
  auto disp = [&]() { idx_addr_ = uint16_t(*idx + int8_t(fetch())); wz_ = idx_addr_; disp_used_ = true; };

  if (x == 1) {
    if (op == 0x76) { halted = true; return 4; }
    if (z == 6) {          // LD r,(HL)/(IX+d)
      if (ix) disp();
      r_[y] = rd(ix ? idx_addr_ : HL());
      return ix ? 19 : 7;
    }
    if (y == 6) {          // LD (HL),r
      if (ix) disp();
      wr(ix ? idx_addr_ : HL(), r_[z]);
      return ix ? 19 : 7;
    }
    set_r(y, get_r(z, idx), idx);
    return 4;
  }
  if (x == 2) {
    if (z == 6) {
      if (ix) disp();
      alu(y, rd(ix ? idx_addr_ : HL()));
      return ix ? 19 : 7;
    }
    alu(y, get_r(z, idx));
    return 4;
  }
  if (x == 0) {
    switch (z) {
      case 0:
        switch (y) {
          case 0: return 4;
          case 1: {
            uint8_t a = r_[7], f = f_;
            r_[7] = r2_[7]; f_ = f2_; r2_[7] = a; f2_ = f;
            return 4;
          }
          case 2: {
            int8_t d = int8_t(fetch());
            r_[0]--;
            if (r_[0]) { PC = uint16_t(PC + d); wz_ = PC; return 13; }
            return 8;
          }
          case 3: { int8_t d = int8_t(fetch()); PC = uint16_t(PC + d); wz_ = PC; return 12; }
          default: {
            int8_t d = int8_t(fetch());
            if (cond(y - 4)) { PC = uint16_t(PC + d); wz_ = PC; return 12; }
            return 7;
          }
        }
      case 1:
        if (q == 0) { setrp(p, fetch16(), idx); return 10; }
        setrp(2, add16(getrp(2, idx), getrp(p, idx)), idx);
        return 11;
      case 2:
        switch (p) {
          case 0:
            if (q == 0) { wr(BC(), r_[7]); wz_ = uint16_t(((BC() + 1) & 0xFF) | (r_[7] << 8)); }
            else { r_[7] = rd(BC()); wz_ = uint16_t(BC() + 1); }
            return 7;
          case 1:
            if (q == 0) { wr(DE(), r_[7]); wz_ = uint16_t(((DE() + 1) & 0xFF) | (r_[7] << 8)); }
            else { r_[7] = rd(DE()); wz_ = uint16_t(DE() + 1); }
            return 7;
          case 2: {
            uint16_t nn = fetch16();
            if (q == 0) wr16(nn, getrp(2, idx)); else setrp(2, rd16(nn), idx);
            wz_ = uint16_t(nn + 1);
            return 16;
          }
          default: {
            uint16_t nn = fetch16();
            if (q == 0) { wr(nn, r_[7]); wz_ = uint16_t(((nn + 1) & 0xFF) | (r_[7] << 8)); }
            else { r_[7] = rd(nn); wz_ = uint16_t(nn + 1); }
            return 13;
          }
        }
      case 3:
        setrp(p, uint16_t(getrp(p, idx) + (q ? -1 : 1)), idx);
        return 6;
      case 4: case 5: {
        bool inc = (z == 4);
        if (y == 6) {
          if (ix) disp();
          uint16_t a = ix ? idx_addr_ : HL();
          uint8_t v = rd(a);
          wr(a, inc ? inc8(v) : dec8(v));
          return ix ? 23 : 11;
        }
        uint8_t v = get_r(y, idx);
        set_r(y, inc ? inc8(v) : dec8(v), idx);
        return 4;
      }
      case 6:
        if (y == 6) {
          if (ix) { disp(); uint8_t n = fetch(); wr(idx_addr_, n); return 19; }
          wr(HL(), fetch());
          return 10;
        }
        set_r(y, fetch(), idx);
        return 7;
      default:
        switch (y) {
          case 0: { uint8_t a = r_[7], c = a >> 7; r_[7] = uint8_t((a << 1) | c);
                    f_ = uint8_t((f_ & (FLAG_S | FLAG_Z | FLAG_P)) | (r_[7] & (FLAG_X | FLAG_Y)) | c); return 4; }
          case 1: { uint8_t a = r_[7], c = a & 1; r_[7] = uint8_t((a >> 1) | (c << 7));
                    f_ = uint8_t((f_ & (FLAG_S | FLAG_Z | FLAG_P)) | (r_[7] & (FLAG_X | FLAG_Y)) | c); return 4; }
          case 2: { uint8_t a = r_[7], c = a >> 7; r_[7] = uint8_t((a << 1) | (f_ & FLAG_C));
                    f_ = uint8_t((f_ & (FLAG_S | FLAG_Z | FLAG_P)) | (r_[7] & (FLAG_X | FLAG_Y)) | c); return 4; }
          case 3: { uint8_t a = r_[7], c = a & 1; r_[7] = uint8_t((a >> 1) | ((f_ & FLAG_C) << 7));
                    f_ = uint8_t((f_ & (FLAG_S | FLAG_Z | FLAG_P)) | (r_[7] & (FLAG_X | FLAG_Y)) | c); return 4; }
          case 4: daa(); return 4;
          case 5: r_[7] = uint8_t(~r_[7]);
                  f_ = uint8_t((f_ & (FLAG_S | FLAG_Z | FLAG_P | FLAG_C)) | (r_[7] & (FLAG_X | FLAG_Y)) | FLAG_H | FLAG_N);
                  return 4;
          case 6: f_ = uint8_t((f_ & (FLAG_S | FLAG_Z | FLAG_P)) | (r_[7] & (FLAG_X | FLAG_Y)) | FLAG_C); return 4;
          default: {
            uint8_t oc = f_ & FLAG_C;
            f_ = uint8_t((f_ & (FLAG_S | FLAG_Z | FLAG_P)) | (r_[7] & (FLAG_X | FLAG_Y)) | (oc ? FLAG_H : 0) | (oc ? 0 : FLAG_C));
            return 4;
          }
        }
    }
  }
  // x == 3
  switch (z) {
    case 0:
      if (cond(y)) { PC = pop(); wz_ = PC; return 11; }
      return 5;
    case 1:
      if (q == 0) {
        uint16_t v = pop();
        switch (p) {
          case 0: setpair(0, v); break;
          case 1: setpair(2, v); break;
          case 2: if (idx) *idx = v; else setpair(4, v); break;
          default: r_[7] = uint8_t(v >> 8); f_ = uint8_t(v); break;
        }
        return 10;
      }
      switch (p) {
        case 0: PC = pop(); wz_ = PC; return 10;
        case 1: {  // EXX
          for (int i = 0; i < 6; ++i) { uint8_t t = r_[i]; r_[i] = r2_[i]; r2_[i] = t; }
          return 4;
        }
        case 2: PC = idx ? *idx : HL(); return 4;
        default: SP = idx ? *idx : HL(); return 6;
      }
    case 2: { uint16_t nn = fetch16(); wz_ = nn; if (cond(y)) PC = nn; return 10; }
    case 3:
      switch (y) {
        case 0: PC = fetch16(); wz_ = PC; return 10;
        case 2: {
          uint8_t n = fetch();
          bus_.io_write(uint16_t(r_[7] << 8 | n), r_[7]);
          wz_ = uint16_t(((n + 1) & 0xFF) | (r_[7] << 8));
          return 11;
        }
        case 3: {
          uint8_t n = fetch();
          uint16_t port = uint16_t(r_[7] << 8 | n);
          r_[7] = bus_.io_read(port);
          wz_ = uint16_t(port + 1);
          return 11;
        }
        case 4: {  // EX (SP),HL
          uint16_t v = rd16(SP);
          wr16(SP, idx ? *idx : HL());
          if (idx) *idx = v; else setpair(4, v);
          wz_ = v;
          return 19;
        }
        case 5: { uint16_t t = DE(); setpair(2, HL()); setpair(4, t); return 4; }
        case 6: IFF1 = IFF2 = false; return 4;
        default: IFF1 = IFF2 = true; ei_delay_ = true; return 4;
      }
    case 4: {
      uint16_t nn = fetch16(); wz_ = nn;
      if (cond(y)) { push(PC); PC = nn; return 17; }
      return 10;
    }
    case 5:
      if (q == 0) {
        uint16_t v;
        switch (p) {
          case 0: v = BC(); break;
          case 1: v = DE(); break;
          case 2: v = idx ? *idx : HL(); break;
          default: v = AF(); break;
        }
        push(v);
        return 11;
      } else {
        uint16_t nn = fetch16(); wz_ = nn;
        push(PC); PC = nn;
        return 17;
      }
    case 6: alu(y, fetch()); return 7;
    default: push(PC); PC = uint16_t(y * 8); wz_ = PC; return 11;
  }
}

int Z80::interrupt() {
  halted = false;
  IFF1 = IFF2 = false;
  irq_ = false;   // HOLD_LINE 동작: 수락 시 요청 해제 (장치가 다음 프레임에 다시 요청)
  R = uint8_t((R & 0x80) | ((R + 1) & 0x7F));
  push(PC);
  if (IM == 2) {
    uint16_t vec = uint16_t(I << 8 | 0xFF);
    PC = rd16(vec);
    wz_ = PC;
    return 19;
  }
  PC = 0x0038;  // IM 0 (버스 데이터 0xFF = RST 38h) 와 IM 1
  wz_ = PC;
  return 13;
}

int Z80::step() {
  bool allow_int = !ei_delay_;
  ei_delay_ = false;
  int cycles;
  if (allow_int && irq_ && IFF1) {
    cycles = interrupt();
  } else if (halted) {
    R = uint8_t((R & 0x80) | ((R + 1) & 0x7F));
    cycles = 4;
  } else {
    uint16_t* idx = nullptr;
    int extra = 0;
    uint8_t op;
    for (;;) {
      op = fetch();
      R = uint8_t((R & 0x80) | ((R + 1) & 0x7F));
      if (op == 0xDD) { idx = &IX; extra += 4; continue; }
      if (op == 0xFD) { idx = &IY; extra += 4; continue; }
      break;
    }
    disp_used_ = false;
    if (op == 0xED) { cycles = exec_ed() + extra; }
    else if (op == 0xCB) { cycles = exec_cb(idx) + (idx ? 0 : extra); }   // DDCB 23/20T는 접두 포함 총합
    else {
      cycles = exec_main(op, idx);
      if (!disp_used_) cycles += extra;   // (IX+d) 형태는 19/23T에 접두 4T가 이미 포함
    }
  }
  total_cycles += uint64_t(cycles);
  return cycles;
}

}  // namespace spc
