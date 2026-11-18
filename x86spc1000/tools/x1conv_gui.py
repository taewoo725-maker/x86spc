#!/usr/bin/env python3
"""X1 -> SPC-1500 변환기 (윈도우 프로그램). 창에 파일을 끌어다 놓거나 [파일 선택]으로 고르면 변환한다.
  .tap / .wav (X1 카세트)  -> SPC-1500 카세트 이미지 (_spc1500.tap)     [tools/x1tap2spc1500.py]
  .d88 (X1 CP/M 2.2 디스크) -> SPC-1500 디스크 이미지 (_spc1500.dsk)     [tools/x1cpm2spc1500.py]
결과 파일은 원본 옆에 만든다. X1 의 ank8.rom(8x8 글꼴)이 원본 옆이나 이 프로그램 옆에 있으면 카세트 변환에 자동으로 쓴다."""
import contextlib
import ctypes
import io
import os
import sys
import threading
import tkinter as tk
from ctypes import wintypes
from tkinter import filedialog, scrolledtext

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import x1cpm2spc1500 as CPMD     # noqa: E402
import x1tap2spc1500 as TAPC     # noqa: E402

WM_DROPFILES = 0x0233
GWL_WNDPROC = -4


def app_dir():
    return os.path.dirname(os.path.abspath(sys.executable if getattr(sys, 'frozen', False) else __file__))


def run_cli(mod, args):
    """변환 모듈의 main() 을 인자 바꿔 호출하고 (결과 코드, 출력) 을 돌려준다"""
    buf = io.StringIO()
    old = sys.argv
    sys.argv = ['x1conv'] + args
    rc = 0
    try:
        with contextlib.redirect_stdout(buf):
            rc = mod.main()
    except SystemExit as e:
        rc = e.code if e.code not in (None, 0) else 0
        if isinstance(rc, str):
            buf.write(rc + '\n')
            rc = 1
    except Exception as e:      # noqa: BLE001
        buf.write('오류: %r\n' % (e,))
        rc = 1
    finally:
        sys.argv = old
    return rc, buf.getvalue()


def convert(path, ank8=None):
    ext = os.path.splitext(path)[1].lower()
    base = os.path.splitext(path)[0]
    if ext in ('.tap', '.wav', '.cas'):
        dst = base + '_spc1500.tap'
        args = [path, dst]
        if ank8:
            args += ['--ank8', ank8]
        rc, out = run_cli(TAPC, args)
    elif ext == '.d88':
        dst = base + '_spc1500.dsk'
        rc, out = run_cli(CPMD, [path, dst])
    else:
        return 1, '지원하지 않는 형식입니다: %s (.tap .wav .d88)\n' % ext, None
    return rc, out, dst


class App:
    def __init__(self, root):
        self.root = root
        root.title('X1 → SPC-1500 변환기')
        root.geometry('640x460')
        self.ank8 = None
        for d in (app_dir(),):
            if os.path.exists(os.path.join(d, 'ank8.rom')):
                self.ank8 = os.path.join(d, 'ank8.rom')
        top = tk.Frame(root)
        top.pack(fill='x', padx=10, pady=8)
        self.drop = tk.Label(top, text='여기에 X1 .tap / .wav / .d88 파일을 끌어다 놓으세요', relief='groove', height=5, bg='#eef3ff', font=('Malgun Gothic', 11))
        self.drop.pack(fill='x')
        row = tk.Frame(root)
        row.pack(fill='x', padx=10)
        tk.Button(row, text='파일 선택…', command=self.pick).pack(side='left')
        tk.Button(row, text='ank8.rom 선택…', command=self.pick_ank8).pack(side='left', padx=6)
        self.ank_lbl = tk.Label(row, text=self.ank_text(), anchor='w')
        self.ank_lbl.pack(side='left', fill='x', expand=True)
        self.log = scrolledtext.ScrolledText(root, height=16, font=('Consolas', 9))
        self.log.pack(fill='both', expand=True, padx=10, pady=8)
        self.say('X1 카세트(.tap/.wav)는 SPC-1500 카세트 이미지로, X1 CP/M 2.2 디스크(.d88)는 SPC-1500 디스크로 바꿉니다.\n'
                 '카세트 이미지는 SPC-1500 에뮬레이터의 부팅 메뉴에서 C(카세트 시스템)로 읽습니다.\n'
                 '글자를 PCG 로 그리는 게임은 X1 의 ank8.rom 이 필요합니다(원본 옆이나 이 프로그램 옆에 두면 자동 사용).\n\n')
        self.enable_drop()

    def ank_text(self):
        return 'ank8.rom: ' + (self.ank8 if self.ank8 else '(없음 — 원본 옆의 것을 찾아 씁니다)')

    def say(self, text):
        self.log.insert('end', text)
        self.log.see('end')

    def pick(self):
        ps = filedialog.askopenfilenames(title='변환할 X1 파일', filetypes=[('X1 파일', '*.tap *.wav *.d88'), ('모든 파일', '*.*')])
        if ps:
            self.start(list(ps))

    def pick_ank8(self):
        p = filedialog.askopenfilename(title='X1 ank8.rom', filetypes=[('ROM', '*.rom'), ('모든 파일', '*.*')])
        if p:
            self.ank8 = p
            self.ank_lbl.config(text=self.ank_text())

    def start(self, paths):
        threading.Thread(target=self.work, args=(paths,), daemon=True).start()

    def work(self, paths):
        for p in paths:
            self.root.after(0, self.say, '== %s\n' % p)
            ank = self.ank8
            if not ank:
                for d in (os.path.dirname(p), app_dir()):
                    c = os.path.join(d, 'ank8.rom')
                    if os.path.exists(c):
                        ank = c
                        break
            rc, out, dst = convert(p, ank)
            self.root.after(0, self.say, out + ('→ 완료: %s\n\n' % dst if rc == 0 and dst else '→ 실패\n\n'))

    # --- 윈도우 파일 끌어다 놓기 (WM_DROPFILES) ---
    def enable_drop(self):
        if os.name != 'nt':
            return
        self.root.update_idletasks()
        user32, shell32 = ctypes.windll.user32, ctypes.windll.shell32
        hwnd = user32.GetParent(self.root.winfo_id()) or self.root.winfo_id()
        LRESULT = ctypes.c_ssize_t
        WNDPROC = ctypes.WINFUNCTYPE(LRESULT, wintypes.HWND, wintypes.UINT, ctypes.c_size_t, ctypes.c_ssize_t)
        user32.CallWindowProcW.restype = LRESULT
        user32.CallWindowProcW.argtypes = [ctypes.c_void_p, wintypes.HWND, wintypes.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
        user32.SetWindowLongPtrW.restype = ctypes.c_void_p
        user32.SetWindowLongPtrW.argtypes = [wintypes.HWND, ctypes.c_int, ctypes.c_void_p]
        shell32.DragQueryFileW.argtypes = [ctypes.c_void_p, wintypes.UINT, wintypes.LPWSTR, wintypes.UINT]
        shell32.DragFinish.argtypes = [ctypes.c_void_p]
        self._old = None

        def proc(h, msg, wp, lp):
            if msg == WM_DROPFILES:
                n = shell32.DragQueryFileW(wp, 0xFFFFFFFF, None, 0)
                files = []
                for i in range(n):
                    buf = ctypes.create_unicode_buffer(1024)
                    shell32.DragQueryFileW(wp, i, buf, 1024)
                    files.append(buf.value)
                shell32.DragFinish(wp)
                self.root.after(0, self.start, files)
                return 0
            return user32.CallWindowProcW(self._old, h, msg, wp, lp)

        self._proc = WNDPROC(proc)            # 참조를 붙들어 둔다
        user32.DragAcceptFiles(hwnd, True)
        self._old = user32.SetWindowLongPtrW(hwnd, GWL_WNDPROC, ctypes.cast(self._proc, ctypes.c_void_p))


def main():
    root = tk.Tk()
    app = App(root)
    paths = [p for p in sys.argv[1:] if os.path.exists(p)]       # exe 위로 파일을 끌어다 놓아 연 경우
    if paths:
        root.after(300, app.start, paths)
    root.mainloop()


if __name__ == '__main__':
    main()
