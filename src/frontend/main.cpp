// SDL2 프런트엔드: 창, 화면, 키보드, 프레임 페이싱 (설계서 §2, §6)
#define SDL_MAIN_HANDLED
#include <SDL.h>

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

#include "core/keymap.h"
#include "core/machine.h"
#include "core/mc6847.h"
#include "tools/png_writer.h"

using namespace spc;

namespace {

bool read_file(const std::string& path, std::vector<uint8_t>& out) {
  FILE* f = nullptr;
  if (fopen_s(&f, path.c_str(), "rb") != 0 || !f) return false;
  out.resize(1 << 16);
  out.resize(std::fread(out.data(), 1, out.size(), f));
  std::fclose(f);
  return true;
}

// 물리 키 위치(스캔코드) → SPC 키. 문자 배치가 아니라 위치 기준으로 대응시킨다.
bool map_key(SDL_Scancode sc, SpcKey& k) {
  struct M { SDL_Scancode s; SpcKey k; };
  static const M table[] = {
      {SDL_SCANCODE_1, SpcKey::K1}, {SDL_SCANCODE_2, SpcKey::K2}, {SDL_SCANCODE_3, SpcKey::K3},
      {SDL_SCANCODE_4, SpcKey::K4}, {SDL_SCANCODE_5, SpcKey::K5}, {SDL_SCANCODE_6, SpcKey::K6},
      {SDL_SCANCODE_7, SpcKey::K7}, {SDL_SCANCODE_8, SpcKey::K8}, {SDL_SCANCODE_9, SpcKey::K9},
      {SDL_SCANCODE_0, SpcKey::K0}, {SDL_SCANCODE_MINUS, SpcKey::Minus}, {SDL_SCANCODE_EQUALS, SpcKey::Caret},
      {SDL_SCANCODE_Q, SpcKey::Q}, {SDL_SCANCODE_W, SpcKey::W}, {SDL_SCANCODE_E, SpcKey::E},
      {SDL_SCANCODE_R, SpcKey::R}, {SDL_SCANCODE_T, SpcKey::T}, {SDL_SCANCODE_Y, SpcKey::Y},
      {SDL_SCANCODE_U, SpcKey::U}, {SDL_SCANCODE_I, SpcKey::I}, {SDL_SCANCODE_O, SpcKey::O},
      {SDL_SCANCODE_P, SpcKey::P}, {SDL_SCANCODE_LEFTBRACKET, SpcKey::At}, {SDL_SCANCODE_RIGHTBRACKET, SpcKey::LBracket},
      {SDL_SCANCODE_A, SpcKey::A}, {SDL_SCANCODE_S, SpcKey::S}, {SDL_SCANCODE_D, SpcKey::D},
      {SDL_SCANCODE_F, SpcKey::F}, {SDL_SCANCODE_G, SpcKey::G}, {SDL_SCANCODE_H, SpcKey::H},
      {SDL_SCANCODE_J, SpcKey::J}, {SDL_SCANCODE_K, SpcKey::K}, {SDL_SCANCODE_L, SpcKey::L},
      {SDL_SCANCODE_SEMICOLON, SpcKey::Semicolon}, {SDL_SCANCODE_APOSTROPHE, SpcKey::Colon},
      {SDL_SCANCODE_BACKSLASH, SpcKey::RBracket},
      {SDL_SCANCODE_Z, SpcKey::Z}, {SDL_SCANCODE_X, SpcKey::X}, {SDL_SCANCODE_C, SpcKey::C},
      {SDL_SCANCODE_V, SpcKey::V}, {SDL_SCANCODE_B, SpcKey::B}, {SDL_SCANCODE_N, SpcKey::N},
      {SDL_SCANCODE_M, SpcKey::M}, {SDL_SCANCODE_COMMA, SpcKey::Comma}, {SDL_SCANCODE_PERIOD, SpcKey::Period},
      {SDL_SCANCODE_SLASH, SpcKey::Slash},
      {SDL_SCANCODE_SPACE, SpcKey::Space}, {SDL_SCANCODE_RETURN, SpcKey::Enter},
      {SDL_SCANCODE_KP_ENTER, SpcKey::Enter}, {SDL_SCANCODE_BACKSPACE, SpcKey::Backspace},
      {SDL_SCANCODE_ESCAPE, SpcKey::Esc},
      {SDL_SCANCODE_LEFT, SpcKey::Left}, {SDL_SCANCODE_RIGHT, SpcKey::Right},
      {SDL_SCANCODE_UP, SpcKey::Up}, {SDL_SCANCODE_DOWN, SpcKey::Down},
      {SDL_SCANCODE_F1, SpcKey::F1}, {SDL_SCANCODE_F2, SpcKey::F2}, {SDL_SCANCODE_F3, SpcKey::F3},
      {SDL_SCANCODE_F4, SpcKey::F4}, {SDL_SCANCODE_F5, SpcKey::F5},
      {SDL_SCANCODE_LSHIFT, SpcKey::Shift}, {SDL_SCANCODE_RSHIFT, SpcKey::Shift},
      {SDL_SCANCODE_LCTRL, SpcKey::Ctrl}, {SDL_SCANCODE_RCTRL, SpcKey::Ctrl},
      {SDL_SCANCODE_PAUSE, SpcKey::Break}, {SDL_SCANCODE_LALT, SpcKey::Graph},
      {SDL_SCANCODE_END, SpcKey::Ipl},
  };
  for (const auto& e : table)
    if (e.s == sc) { k = e.k; return true; }
  return false;
}

}  // namespace

int main(int argc, char** argv) {
  std::string rom = "roms/spcall.rom", font = "roms/MC6847.ROM";
  int scale = 3;
  bool auto_basic = false;
  long long exit_after = -1;
  std::string shot_path;
  for (int i = 1; i < argc; ++i) {
    if (!std::strcmp(argv[i], "--rom") && i + 1 < argc) rom = argv[++i];
    else if (!std::strcmp(argv[i], "--font") && i + 1 < argc) font = argv[++i];
    else if (!std::strcmp(argv[i], "--scale") && i + 1 < argc) scale = std::atoi(argv[++i]);
    else if (!std::strcmp(argv[i], "--auto-basic")) auto_basic = true;
    else if (!std::strcmp(argv[i], "--frames") && i + 1 < argc) exit_after = std::atoll(argv[++i]);
    else if (!std::strcmp(argv[i], "--shot") && i + 1 < argc) shot_path = argv[++i];
    else {
      std::fprintf(stderr, "usage: spcemu [--rom spcall.rom] [--font MC6847.ROM] [--scale N] [--auto-basic]\n"
                           "              [--frames N] [--shot out.png]   (N프레임 후 종료, 종료 시 스크린샷)\n");
      return 2;
    }
  }

  Machine m;
  std::string err;
  if (!m.load_rom_file(rom, &err)) {
    SDL_ShowSimpleMessageBox(SDL_MESSAGEBOX_ERROR, "SPCEmu", ("ROM 로드 실패: " + err).c_str(), nullptr);
    return 1;
  }
  Mc6847 vdg;
  {
    std::vector<uint8_t> f;
    if (!read_file(font, f) || !vdg.load_font(f.data(), f.size()))
      std::fprintf(stderr, "warning: font '%s' not loaded; text will be blank (INTEXT glyphs only)\n", font.c_str());
  }
  m.reset();

  SDL_SetMainReady();
  if (SDL_Init(SDL_INIT_VIDEO) != 0) { std::fprintf(stderr, "SDL_Init: %s\n", SDL_GetError()); return 1; }
  SDL_Window* win = SDL_CreateWindow("SPC-1000 Emulator", SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED,
                                     kScreenW * scale, kScreenH * scale, SDL_WINDOW_SHOWN | SDL_WINDOW_RESIZABLE);
  SDL_Renderer* ren = SDL_CreateRenderer(win, -1, SDL_RENDERER_ACCELERATED | SDL_RENDERER_PRESENTVSYNC);
  if (!ren) ren = SDL_CreateRenderer(win, -1, SDL_RENDERER_SOFTWARE);
  SDL_RenderSetLogicalSize(ren, kScreenW, kScreenH);
  SDL_SetHint(SDL_HINT_RENDER_SCALE_QUALITY, "nearest");
  SDL_Texture* tex = SDL_CreateTexture(ren, SDL_PIXELFORMAT_ARGB8888, SDL_TEXTUREACCESS_STREAMING, kScreenW, kScreenH);

  static uint32_t fb[kScreenW * kScreenH];
  bool running = true, turbo = false, paused = false;
  int shot = 0;
  const Uint64 freq = SDL_GetPerformanceFrequency();
  Uint64 next = SDL_GetPerformanceCounter();
  const double frame_dt = 1.0 / 59.86;
  int boot_frames = auto_basic ? 40 : 0;  // 메뉴에서 'B' 키를 잠시 눌러 BASIC 선택

  while (running) {
    SDL_Event e;
    while (SDL_PollEvent(&e)) {
      if (e.type == SDL_QUIT) running = false;
      else if ((e.type == SDL_KEYDOWN || e.type == SDL_KEYUP) && !e.key.repeat) {
        const bool down = e.type == SDL_KEYDOWN;
        SDL_Scancode sc = e.key.keysym.scancode;
        if (down && sc == SDL_SCANCODE_F12) { m.reset(); boot_frames = auto_basic ? 40 : 0; continue; }
        if (down && sc == SDL_SCANCODE_F11) { turbo = !turbo; continue; }
        if (down && sc == SDL_SCANCODE_F10) {
          char name[64]; std::snprintf(name, sizeof name, "spc_shot_%03d.png", shot++);
          write_png(name, fb, kScreenW, kScreenH, 2);
          continue;
        }
        if (down && sc == SDL_SCANCODE_F9) { paused = !paused; continue; }
        SpcKey k;
        if (map_key(sc, k)) m.key(kMatrix[int(k)].line, kMatrix[int(k)].bit, down);
      }
    }

    if (!paused) {
      if (boot_frames > 0) { m.key(3, 4, true); --boot_frames; if (!boot_frames) m.key(3, 4, false); }
      m.run_frame();
    }
    vdg.render(m.mem, m.gmode, fb);
    if (exit_after >= 0 && long long(m.frame_count) >= exit_after) {
      if (!shot_path.empty()) write_png(shot_path.c_str(), fb, kScreenW, kScreenH, 2);
      running = false;
    }
    SDL_UpdateTexture(tex, nullptr, fb, kScreenW * int(sizeof(uint32_t)));
    SDL_RenderClear(ren);
    SDL_RenderCopy(ren, tex, nullptr, nullptr);
    SDL_RenderPresent(ren);

    if (!turbo) {   // 프레임 페이싱: 실시간 59.86Hz
      next += Uint64(frame_dt * double(freq));
      Uint64 now = SDL_GetPerformanceCounter();
      if (next > now) SDL_Delay(Uint32(double(next - now) * 1000.0 / double(freq)));
      else if (now - next > freq / 4) next = now;   // 크게 밀리면 따라잡기 포기
    } else {
      next = SDL_GetPerformanceCounter();
    }
  }
  SDL_DestroyTexture(tex);
  SDL_DestroyRenderer(ren);
  SDL_DestroyWindow(win);
  SDL_Quit();
  return 0;
}
