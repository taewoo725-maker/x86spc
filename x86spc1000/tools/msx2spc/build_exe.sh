#!/bin/bash
# msx2spc.exe (Windows) 만들기 — WSL 에서: bash build_exe.sh   (shim.asm 을 고쳤으면 먼저 python mk_shimh.py 로 shim_data.h 를 다시 만들 것)
cd "$(dirname "$0")" || exit 1
x86_64-w64-mingw32-gcc -O2 -static -mwindows -Wall -Wno-unused -Wno-misleading-indentation -I../../src msx2spc.c ../../src/z80.c ../../src/tinf_all.c -o msx2spc.exe -lcomdlg32 -lshell32 -lgdi32 && ls -la msx2spc.exe
