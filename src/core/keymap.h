#pragma once
// SPC-1000 키보드 매트릭스 (에뮬레이터 자동 탐색으로 확인, 설계서 §5.7 / 부록)
// 읽기: IN (0x8000 + line), 눌림 = 비트 0. line 0 = 수정키(MAME 기준), 1..9 = 문자 키.
namespace spc {

struct MatrixPos { int line; int bit; };

enum class SpcKey {
  K1, K2, K3, K4, K5, K6, K7, K8, K9, K0,
  Minus, Caret,
  Q, W, E, R, T, Y, U, I, O, P, At, LBracket,
  A, S, D, F, G, H, J, K, L, Semicolon, Colon, RBracket,
  Z, X, C, V, B, N, M, Comma, Period, Slash,
  Space, Enter, Backspace, Esc,
  Left, Right, Up, Down,
  F1, F2, F3, F4, F5,
  Shift, Ctrl, Break, Graph, Ipl,
  Count
};

constexpr MatrixPos kMatrix[int(SpcKey::Count)] = {
    // 1..9 0
    {1, 7}, {2, 7}, {3, 7}, {4, 7}, {5, 7}, {6, 7}, {7, 7}, {8, 7}, {9, 7}, {9, 3},
    // - ^
    {9, 2}, {1, 0},
    // Q W E R T Y U I O P @ [
    {1, 6}, {2, 6}, {3, 6}, {4, 6}, {5, 6}, {6, 6}, {7, 6}, {8, 6}, {9, 6}, {7, 3}, {6, 2}, {3, 3},
    // A S D F G H J K L ; : ]
    {1, 5}, {2, 5}, {3, 5}, {4, 5}, {5, 5}, {6, 5}, {7, 5}, {8, 5}, {9, 5}, {9, 4}, {8, 3}, {5, 3},
    // Z X C V B N M , . /
    {2, 2}, {6, 3}, {1, 4}, {2, 4}, {3, 4}, {4, 4}, {5, 4}, {6, 4}, {7, 4}, {8, 4},
    // Space Enter Backspace Esc
    {1, 2}, {1, 3}, {3, 0}, {3, 2},
    // Left Right Up Down (코드 0x1D, 0x1C, 0x1E, 0x1F)
    {5, 2}, {4, 2}, {7, 2}, {8, 2},
    // F1..F5
    {5, 1}, {6, 1}, {7, 1}, {8, 1}, {9, 1},
    // Shift Ctrl Break Graph IPL (MAME LINE.0 / LINE.9)
    {0, 1}, {0, 2}, {0, 4}, {0, 6}, {9, 0},
};

}  // namespace spc
