#!/usr/bin/env python3
"""X1 -> SPC-1500 변환기 (윈도우 프로그램). 창에 파일을 끌어다 놓거나 [파일 선택]으로 고르면 변환한다.
  .tap / .wav (X1 카세트)  -> SPC-1500 카세트 이미지 (_spc1500.tap)     [tools/x1tap2spc1500.py]
  .d88 / .2d (X1 디스크)    -> SPC-1500 디스크 이미지 (_spc1500.dsk)     [CP/M 2.2: tools/x1cpm2spc1500.py, 그 밖: tools/x1disk2spc1500.py]
결과 파일은 원본 옆에 만든다. X1 의 ank8.rom(8x8 글꼴)이 원본 옆이나 이 프로그램 옆에 있으면 카세트 변환에 자동으로 쓴다."""
import contextlib
import ctypes
import io
import os
import queue
import shutil
import sys
import tempfile
import threading
import zipfile
import tkinter as tk
import tkinter.font as tkfont
from ctypes import wintypes
from tkinter import filedialog, ttk

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import x1cpm2spc1500 as CPMD     # noqa: E402
import x1tap2spc1500 as TAPC     # noqa: E402
import x1disk2spc1500 as DISKC   # noqa: E402
import struct                    # noqa: E402

WM_DROPFILES = 0x0233
GWL_WNDPROC = -4
BG, CARD, ACCENT, TEXT, MUTED, OK, BAD = '#f3f5fa', '#ffffff', '#2f6fed', '#1f2937', '#6b7280', '#15803d', '#b91c1c'
NL = chr(10)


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
            buf.write(rc + NL)
            rc = 1
    except Exception as e:      # noqa: BLE001
        buf.write('오류: %r' % (e,) + NL)
        rc = 1
    finally:
        sys.argv = old
    return rc, buf.getvalue()


ZIP_EXTS = ('.tap', '.wav', '.cas', '.d88', '.2d', '.dsk')


def zip_members(path):
    """zip 안의 변환 대상 파일 이름들"""
    with zipfile.ZipFile(path) as zf:
        return [n for n in zf.namelist() if not n.endswith('/') and os.path.splitext(n)[1].lower() in ZIP_EXTS]


def convert(path, ank8=None):
    """파일 하나(또는 zip 한 개)를 변환. zip 이면 안의 변환 대상을 전부 풀어 변환하고 결과를 '<zip 이름>_spc1500' 폴더에 모은다.
       돌려주는 값: (결과 코드, 기록, 대표 결과 파일 경로). 하나라도 성공하면 성공"""
    if os.path.splitext(path)[1].lower() == '.zip':
        names = zip_members(path)
        if not names:
            return 1, 'zip 안에 변환할 파일(%s)이 없습니다.' % ' '.join(ZIP_EXTS) + NL, None
        outdir = os.path.splitext(path)[0] + '_spc1500'
        os.makedirs(outdir, exist_ok=True)
        log, first, nok = [], None, 0
        with zipfile.ZipFile(path) as zf, tempfile.TemporaryDirectory() as tmp:
            for i, n in enumerate(names):
                bn = os.path.basename(n.replace('\\', '/'))
                src = os.path.join(tmp, '%03d_%s' % (i, bn))
                with open(src, 'wb') as f:
                    f.write(zf.read(n))
                log.append('=== %s' % n)
                try:
                    rc, out, dst = convert_one(src, ank8)
                except BaseException as e:      # noqa: BLE001
                    rc, out, dst = 1, '오류: %r' % (e,) + NL, None
                log.append(out.rstrip())
                if rc == 0 and dst and os.path.exists(dst):
                    final = os.path.join(outdir, os.path.basename(dst)[4:])     # 앞의 '000_' 번호 떼기
                    shutil.move(dst, final)
                    nok += 1
                    first = first or final
                    log.append('-> %s' % final)
        log.append('%d / %d 개 변환' % (nok, len(names)))
        return (0 if nok else 1), NL.join(log) + NL, first
    return convert_one(path, ank8)


def convert_one(path, ank8=None):
    ext = os.path.splitext(path)[1].lower()
    base = os.path.splitext(path)[0]
    if ext in ('.tap', '.wav', '.cas'):
        dst = base + '_spc1500.tap'
        args = [path, dst]
        if ank8:
            args += ['--ank8', ank8]
        rc, out = run_cli(TAPC, args)
    elif ext in ('.d88', '.2d', '.dsk'):
        dst = base + '_spc1500.dsk'
        mixed = False
        try:
            raw, info = DISKC.read_raw(path)                       # info 가 있으면 섹터 크기가 섞인 D88 (결과도 .d88)
            mixed = info is not None
            load, exe = struct.unpack_from('<HH', raw, 0x14)
            is_cpm = raw[0] == 1 and load == 0xD400 and exe == 0xEA00
        except SystemExit:
            is_cpm = False
        if mixed:
            dst = base + '_spc1500.d88'
        if is_cpm and ext == '.d88':
            rc, out = run_cli(CPMD, [path, dst])
        else:
            rc, out = run_cli(DISKC, [path, dst])
    else:
        return 1, '지원하지 않는 형식입니다: %s (.tap .wav .d88 .2d)' % ext + NL, None
    return rc, out, dst


TAB_KINDS = {
    'tap': ('카세트  (.tap  .wav)', '.tap  .wav  .zip   —   X1 카세트 게임', ('.tap', '.wav', '.cas', '.zip')),
    'disk': ('디스크  (.d88  .2d)', '.d88  .2d  .zip   —   X1 플로피 디스크(게임·CP/M)', ('.d88', '.2d', '.dsk', '.zip')),
}


class Panel(tk.Frame):
    """탭 하나: 끌어놓기 영역 + 결과 목록 + 변환 기록"""

    def __init__(self, app, parent, kind):
        super().__init__(parent, bg=BG)
        self.app, self.kind = app, kind
        self.results = {}
        title, hint, _ = TAB_KINDS[kind]
        self.hint = hint
        self.zone = tk.Canvas(self, height=120, bg=BG, highlightthickness=0, cursor='hand2')
        self.zone.pack(fill='x', padx=4, pady=(12, 8))
        self.zone.bind('<Configure>', self.draw_zone)
        self.zone.bind('<Button-1>', lambda e: app.pick(kind))
        mid = tk.Frame(self, bg=BG)
        mid.pack(fill='both', expand=True, padx=4)
        self.tree = ttk.Treeview(mid, columns=('state', 'out'), show='tree headings', height=5, selectmode='browse')
        self.tree.heading('#0', text='원본 파일', anchor='w')
        self.tree.heading('state', text='상태', anchor='w')
        self.tree.heading('out', text='결과 파일', anchor='w')
        self.tree.column('#0', width=250)
        self.tree.column('state', width=80, stretch=False)
        self.tree.column('out', width=300)
        self.tree.tag_configure('ok', foreground=OK)
        self.tree.tag_configure('bad', foreground=BAD)
        self.tree.tag_configure('run', foreground=ACCENT)
        self.tree.pack(fill='both', expand=True)
        self.tree.bind('<<TreeviewSelect>>', self.show_log)
        self.tree.bind('<Double-1>', self.open_folder)
        tk.Label(self, text='선택한 줄의 변환 기록 (더블클릭: 결과 폴더 열기)', font=app.f_small, bg=BG, fg=MUTED).pack(anchor='w', padx=4, pady=(8, 2))
        self.log = tk.Text(self, height=7, font=('Consolas', 9), bg=CARD, fg=TEXT, relief='flat', padx=10, pady=8, wrap='word')
        self.log.pack(fill='x', padx=4, pady=(0, 6))
        if kind == 'tap':
            self.set_log('카세트 이미지는 SPC-1500 에뮬레이터 부팅 메뉴에서 C(카세트 시스템)로 읽습니다.' + NL +
                         '글자를 PCG 로 그리는 게임은 X1 의 ank8.rom 이 필요합니다.')
        else:
            self.set_log('디스크 이미지는 SPC-1500 에뮬레이터에 꽂고 부팅 메뉴에서 F(플로피 시스템)로 읽습니다.' + NL +
                         'X1 CP/M 2.2 디스크는 BIOS 를 SPC-1500 용으로 고쳐 주고, 다른 게임 디스크는 부트 섹터와 흔한 X1 관용구만 고칩니다.' + NL +
                         '게임마다 더 고쳐야 할 수 있습니다.')

    def draw_zone(self, _e=None):
        c = self.zone
        c.delete('all')
        w, h = c.winfo_width(), c.winfo_height()
        c.create_rectangle(2, 2, w - 2, h - 2, outline=ACCENT, dash=(6, 4), width=2, fill='#eef3ff')
        c.create_text(w // 2, h // 2 - 12, text='여기에 파일을 끌어다 놓으세요', font=(self.app.fam, 14, 'bold'), fill=ACCENT)
        c.create_text(w // 2, h // 2 + 18, text=self.hint + '   (클릭해서 고르기)', font=self.app.f_body, fill=MUTED)

    def set_log(self, text):
        self.log.config(state='normal')
        self.log.delete('1.0', 'end')
        self.log.insert('end', text)
        self.log.config(state='disabled')

    def show_log(self, _e=None):
        sel = self.tree.selection()
        if sel and sel[0] in self.results:
            self.set_log(self.results[sel[0]][0])

    def selected_path(self):
        sel = self.tree.selection()
        path = self.results.get(sel[0], (None, None))[1] if sel else None
        if not path:
            done = [v[1] for v in self.results.values() if v[1]]
            path = done[-1] if done else None
        return path

    def open_folder(self, _e=None):
        path = self.selected_path()
        if path and os.path.exists(path) and os.name == 'nt':
            os.startfile(os.path.dirname(path))      # noqa: S606

    def add(self, path):
        iid = self.tree.insert('', 'end', text=os.path.basename(path), values=('대기…', ''), tags=('run',))
        self.app.jobs.put((self, iid, path))

    def finish(self, iid, out, dst, ok):
        self.results[iid] = (out, dst)
        self.tree.item(iid, values=('완료' if ok else '실패', os.path.basename(dst) if ok else ''), tags=('ok' if ok else 'bad',))
        self.tree.selection_set(iid)
        self.show_log()


class App:
    def __init__(self, root):
        self.root = root
        root.title('X1 → SPC-1500 변환기')
        root.geometry('780x720')
        root.minsize(660, 660)
        root.configure(bg=BG)
        fam = 'Malgun Gothic' if 'Malgun Gothic' in tkfont.families() else 'Segoe UI'
        self.fam = fam
        self.f_title, self.f_body, self.f_small = (fam, 18, 'bold'), (fam, 10), (fam, 9)
        st = ttk.Style()
        st.theme_use('clam')
        st.configure('Treeview', rowheight=28, font=self.f_body, background=CARD, fieldbackground=CARD, borderwidth=0)
        st.configure('Treeview.Heading', font=(fam, 9, 'bold'), background='#e8ecf6', foreground=MUTED, relief='flat')
        st.map('Treeview', background=[('selected', '#dbe7ff')], foreground=[('selected', TEXT)])
        st.configure('Accent.TButton', font=(fam, 10, 'bold'), background=ACCENT, foreground='white', borderwidth=0, padding=(16, 8))
        st.map('Accent.TButton', background=[('active', '#2459c7')])
        st.configure('Plain.TButton', font=self.f_body, background='#e8ecf6', foreground=TEXT, borderwidth=0, padding=(14, 8))
        st.map('Plain.TButton', background=[('active', '#d8deee')])
        st.configure('TNotebook', background=BG, borderwidth=0)
        st.configure('TNotebook.Tab', font=(fam, 10, 'bold'), padding=(18, 8), background='#e8ecf6', foreground=MUTED)
        st.map('TNotebook.Tab', background=[('selected', CARD)], foreground=[('selected', ACCENT)])
        self.ank8 = None
        if os.path.exists(os.path.join(app_dir(), 'ank8.rom')):
            self.ank8 = os.path.join(app_dir(), 'ank8.rom')
        self.jobs, self.done, self.drops = queue.Queue(), queue.Queue(), queue.Queue()
        threading.Thread(target=self.worker, daemon=True).start()
        root.after(100, self.poll)

        head = tk.Frame(root, bg=BG)
        head.pack(fill='x', padx=24, pady=(20, 8))
        tk.Label(head, text='X1 → SPC-1500 변환기', font=self.f_title, bg=BG, fg=TEXT).pack(anchor='w')
        tk.Label(head, text='X1 카세트와 플로피 디스크 이미지를 SPC-1500용으로 바꿉니다. 창에 파일을 놓으면 종류를 알아서 구분합니다.', font=self.f_body, bg=BG, fg=MUTED).pack(anchor='w', pady=(2, 0))

        self.nb = ttk.Notebook(root)
        self.nb.pack(fill='both', expand=True, padx=24)
        self.panels = {}
        for kind in ('tap', 'disk'):
            pn = Panel(self, self.nb, kind)
            self.panels[kind] = pn
            self.nb.add(pn, text=TAB_KINDS[kind][0])

        foot = tk.Frame(root, bg=BG)
        foot.pack(fill='x', padx=24, pady=14)
        ttk.Button(foot, text='파일 선택…', style='Accent.TButton', command=lambda: self.pick(None)).pack(side='left')
        ttk.Button(foot, text='ank8.rom 선택…', style='Plain.TButton', command=self.pick_ank8).pack(side='left', padx=8)
        ttk.Button(foot, text='결과 폴더 열기', style='Plain.TButton', command=lambda: self.current().open_folder()).pack(side='left')
        self.ank_lbl = tk.Label(foot, text=self.ank_text(), font=self.f_small, bg=BG, fg=MUTED, anchor='e')
        self.ank_lbl.pack(side='right', fill='x', expand=True)
        self.enable_drop()

    def current(self):
        return self.nb.nametowidget(self.nb.select())

    def ank_text(self):
        return 'ank8.rom: ' + (os.path.basename(self.ank8) if self.ank8 else '없음 (원본 옆에서 찾음)')

    def pick(self, kind):
        kind = kind or self.current().kind
        exts = ' '.join('*' + e for e in TAB_KINDS[kind][2])
        ps = filedialog.askopenfilenames(title='변환할 X1 파일', filetypes=[('X1 파일', exts), ('모든 파일', '*.*')])
        if ps:
            self.start(list(ps))

    def pick_ank8(self):
        p = filedialog.askopenfilename(title='X1 ank8.rom', filetypes=[('ROM', '*.rom'), ('모든 파일', '*.*')])
        if p:
            self.ank8 = p
            self.ank_lbl.config(text=self.ank_text())

    def start(self, paths):
        """확장자로 탭을 정해 넣는다"""
        for p in paths:
            ext = os.path.splitext(p)[1].lower()
            if ext == '.zip':                                   # zip 은 안에 든 것으로 탭을 정함 (디스크 이미지가 하나라도 있으면 디스크)
                try:
                    kind = 'disk' if any(os.path.splitext(n)[1].lower() in ('.d88', '.2d', '.dsk') for n in zip_members(p)) else 'tap'
                except Exception:      # noqa: BLE001
                    kind = 'disk'
            else:
                kind = 'disk' if ext in TAB_KINDS['disk'][2] else 'tap'
            self.nb.select(self.panels[kind])
            self.panels[kind].add(p)

    def worker(self):
        """변환 모듈이 sys.argv·표준출력을 쓰므로 한 번에 하나씩 처리한다"""
        while True:
            panel, iid, p = self.jobs.get()
            ank = self.ank8
            if not ank:
                for d in (os.path.dirname(p), app_dir()):
                    c = os.path.join(d, 'ank8.rom')
                    if os.path.exists(c):
                        ank = c
                        break
            try:
                lf = getattr(sys, '_x1log', None)
                if lf:
                    lf.write('변환 시작: %s\n' % p)
                rc, out, dst = convert(p, ank)
                if lf:
                    lf.write('변환 끝: rc=%s\n' % rc)
            except BaseException as e:      # noqa: BLE001  (어떤 오류든 일꾼 스레드가 죽지 않게: 죽으면 끌어다 놓은 파일이 결과 없이 사라진 것처럼 보임)
                import traceback
                rc, out, dst = 1, '변환 중 오류: %r' % (e,) + NL + traceback.format_exc(), None
                if getattr(sys, '_x1log', None):
                    sys._x1log.write(out)
            ok = rc == 0 and bool(dst)
            self.done.put((panel, iid, out, dst if ok else None, ok))

    def poll(self):
        while True:                                    # 끌어다 놓은 파일 (창 메시지 처리기가 넣어 둠)
            try:
                files = self.drops.get_nowait()
            except queue.Empty:
                break
            self.start(files)
        while True:
            try:
                panel, iid, out, dst, ok = self.done.get_nowait()
            except queue.Empty:
                break
            panel.finish(iid, out, dst, ok)
        self.root.after(100, self.poll)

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
                self.drops.put(files)            # 창 메시지 처리 안에서는 Tk 를 부르지 않는다(Tk 이벤트 안에서 root.after 를 부르면 파이썬 GIL 오류로 프로세스가 통째로 죽음) — poll() 이 꺼내 처리
                return 0
            return user32.CallWindowProcW(self._old, h, msg, wp, lp)

        self._proc = WNDPROC(proc)            # 참조를 붙들어 둔다
        shell32.DragAcceptFiles(hwnd, True)
        self._old = user32.SetWindowLongPtrW(hwnd, GWL_WNDPROC, ctypes.cast(self._proc, ctypes.c_void_p))


def setup_crash_log():
    """오류 없이 창이 사라지는 경우를 잡기 위해 모든 실패(파이썬 예외·스레드 예외·창 콜백 예외·네이티브 충돌)를 프로그램 옆 x1conv_log.txt 에 남긴다"""
    import datetime
    import faulthandler
    import traceback
    path = os.path.join(app_dir(), 'x1conv_log.txt')
    try:
        f = open(path, 'a', encoding='utf-8', buffering=1)
    except OSError:
        return None
    f.write('=== %s 시작 ===\n' % datetime.datetime.now().strftime('%Y-%m-%d %H:%M:%S'))
    faulthandler.enable(file=f, all_threads=True)               # 네이티브 충돌(접근 위반 등)도 파이썬 호출 위치와 함께 기록
    def hook(et, ev, tb):
        f.write(''.join(traceback.format_exception(et, ev, tb)))
    sys.excepthook = hook
    threading.excepthook = lambda a: hook(a.exc_type, a.exc_value, a.exc_traceback)
    return f, hook


def main():
    root = tk.Tk()
    cl = setup_crash_log()
    sys._x1log = cl[0] if cl else None
    if cl:
        root.report_callback_exception = lambda et, ev, tb: cl[1](et, ev, tb)   # 창 안 콜백에서 난 예외
    app = App(root)
    paths = [p for p in sys.argv[1:] if os.path.exists(p)]       # exe 위로 파일을 끌어다 놓아 연 경우
    if paths:
        root.after(300, app.start, paths)
    root.mainloop()


if __name__ == '__main__':
    main()
