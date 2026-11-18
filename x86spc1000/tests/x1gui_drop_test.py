#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""변환기 창(tools/x1conv_gui.py)에 실제 WM_DROPFILES 창 메시지로 파일을 떨어뜨려 프로세스가 죽지 않고 변환되는지 보는 시험 (윈도우 전용, make test 에는 안 넣음).
   사용: python tests/x1gui_drop_test.py 파일(.d88 .2d .tap .zip ...)
   예전에 창 메시지 처리 안에서 root.after 를 불러 'PyEval_RestoreThread … GIL is released' 로 프로세스가 통째로 죽던 것을 막기 위한 확인."""
import ctypes
import os
import struct
import sys
from ctypes import wintypes

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'tools'))
import tkinter as tk  # noqa: E402
import x1conv_gui as G  # noqa: E402

path = os.path.abspath(sys.argv[1])
root = tk.Tk()
app = G.App(root)
user32, kernel32 = ctypes.windll.user32, ctypes.windll.kernel32
kernel32.GlobalAlloc.restype = ctypes.c_void_p
kernel32.GlobalAlloc.argtypes = [wintypes.UINT, ctypes.c_size_t]
kernel32.GlobalLock.restype = ctypes.c_void_p
kernel32.GlobalLock.argtypes = [ctypes.c_void_p]
kernel32.GlobalUnlock.argtypes = [ctypes.c_void_p]
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
result = {}


def drop():
    raw = (path + '\0\0').encode('utf-16-le')
    hdr = struct.pack('<IiiII', 20, 0, 0, 0, 1)             # DROPFILES: pFiles, pt.x, pt.y, fNC, fWide
    h = kernel32.GlobalAlloc(0x42, len(hdr) + len(raw))
    p = kernel32.GlobalLock(h)
    ctypes.memmove(p, hdr + raw, len(hdr) + len(raw))
    kernel32.GlobalUnlock(h)
    user32.PostMessageW(user32.GetParent(root.winfo_id()) or root.winfo_id(), 0x0233, h, 0)


def finish():
    for pn in app.panels.values():
        for out, dst in pn.results.values():
            result['dst'] = dst
    root.destroy()


root.after(800, drop)
root.after(20000, finish)
root.mainloop()
ok = bool(result.get('dst'))
print(('PASS: 끌어다 놓기 변환 -> %s' % result['dst']) if ok else 'FAIL: 변환 결과가 없음')
sys.exit(0 if ok else 1)
