cmake_minimum_required(VERSION 3.16)
project(SPCEmu VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

if(MSVC)
  add_compile_options(/W4 /utf-8)
else()
  add_compile_options(-Wall -Wextra)
endif()

# --- core (platform independent) ---
add_library(spccore STATIC
  src/core/z80/z80.cpp
  src/core/memory.cpp
  src/core/mc6847.cpp
  src/core/machine.cpp
)
target_include_directories(spccore PUBLIC src)

# --- headless runner / boot tracer ---
add_executable(spc_headless src/tools/headless.cpp)
target_link_libraries(spc_headless PRIVATE spccore)

# --- SDL2 frontend (선택): third_party/SDL2 에 SDL2 개발 패키지를 풀어 두거나 SDL2_DIR 지정 ---
option(SPC_BUILD_SDL "Build the SDL2 frontend (spcemu)" ON)
if(SPC_BUILD_SDL)
  find_package(SDL2 CONFIG QUIET HINTS "${CMAKE_SOURCE_DIR}/third_party/SDL2")
  if(SDL2_FOUND)
    add_executable(spcemu src/frontend/main.cpp)
    target_link_libraries(spcemu PRIVATE spccore SDL2::SDL2)
    if(WIN32)
      add_custom_command(TARGET spcemu POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_if_different $<TARGET_FILE:SDL2::SDL2> $<TARGET_FILE_DIR:spcemu>)
    endif()
  else()
    message(STATUS "SDL2 not found: skipping spcemu (see README for third_party/SDL2)")
  endif()
endif()

# --- tests ---
enable_testing()
add_executable(spc_tests tests/test_main.cpp)
target_link_libraries(spc_tests PRIVATE spccore)
add_test(NAME core COMMAND spc_tests)
