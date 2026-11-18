#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""X1 게임 디스크(.d88)의 "디스크 라이브러리"를 SD-1500A 용으로 고친다 (docs/09 §5).
   dome 계열 라이브러리(MB8877 을 직접 쓰는 읽기 루틴)의 복사본을 디스크 안에서 서명으로 찾아 tools/x1fdc_shim.py 의 코드로 바꿔 끼운다.
   복사본 두 종류:
     - 부트 본문 복사본: 부트 섹터가 올리는 본문(적재 주소 load, 시작 섹터 start) 안
     - 게임 본체 복사본: 디스크의 1024바이트 섹터에 들어 있다가 게임이 올리는 것 (적재 주소는 서명 안의 절대 주소로 알아냄)
   읽기 전용 .d88 만 대상(쓰기·포맷 호출은 쓰기 방지 오류를 돌려줌).
   사용: patch(d88바이트) -> (고친 바이트, 로그)"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import x1fdc_shim as SH          # noqa: E402

# 읽기 진입점 서명 (None = 아무 값). 게임 본체 복사본: DI / LD (nn),SP / CALL nn / LD A,C / LD (nn),A / CALL nn / LD A,2 / CALL nn
GAME_SIG = [0xF3, 0xED, 0x73, None, None, 0xCD, None, None, 0x79, 0x32, None, None, 0xCD, None, None, 0x3E, 0x02, 0xCD]
# 부트 본문 복사본: LD (nn),SP / CALL nn / LD A,C / LD (nn),A / CALL nn / JP NC / CALL nn / RET
BOOT_SIG = [0xED, 0x73, None, None, 0xCD, None, None, 0x79, 0x32, None, None, 0xCD, None, None, 0xD2, None, None, 0xCD]


def d88_sectors(d):
    """{(트랙 t, R): (파일 위치, 길이)}"""
    out = {}
    for t in range(164):
        o = struct.unpack_from('<I', d, 0x20 + 4 * t)[0]
        if not o:
            continue
        ns = struct.unpack_from('<H', d, o + 4)[0]
        p = o
        for _ in range(ns):
            ln = struct.unpack_from('<H', d, p + 14)[0]
            out.setdefault((t, d[p + 2]), (p + 16, ln))
            p += 16 + ln
    return out


def match(buf, sig, pos):
    return all(s is None or buf[pos + k] == s for k, s in enumerate(sig))


class Image:
    """RAM 주소 → 디스크 파일 안의 바이트. 메모리 조각 목록(주소, 파일 위치, 길이) 으로 만든다."""
    def __init__(self, d):
        self.d = d
        self.maps = []                 # (RAM 시작, 파일 위치, 길이)

    def add(self, ram, off, ln):
        self.maps.append((ram, off, ln))

    def write(self, addr, data):
        for i, b in enumerate(data):
            a = addr + i
            for r, off, ln in self.maps:
                if r <= a < r + ln:
                    self.d[off + a - r] = b
                    break
            else:
                raise SystemExit('RAM %04X 가 디스크에 없는 구간입니다' % a)

    def read(self, addr, n):
        out = bytearray()
        for i in range(n):
            a = addr + i
            for r, off, ln in self.maps:
                if r <= a < r + ln:
                    out.append(self.d[off + a - r])
                    break
            else:
                out.append(0)
        return bytes(out)


def apply_lib(img, entry, kind, log, name):
    """entry = 읽기 진입점의 RAM 주소. kind 'game' | 'boot'"""
    ivec = None
    if kind == 'game':
        s1, e1 = entry + 0xA4, entry + 0x2B0
        ivec = next(a for a in range(s1, e1) if a & 0xFF == 0xFF)           # IM 2 벡터(2바이트) 자리 = (I<<8)|FF — 게임이 지우지 않는 이 라이브러리 안에 둔다
        spans = [(s1, ivec - 1), (ivec + 2, e1), (entry + 0x30C, entry + 0x52F)]
        stubs = {entry: 'READ', entry + 0x9F: 'WRITE', entry + 0x2B1: 'STATUS', entry + 0x308: 'WRITE'}
        ch, sym = SH.make(spans)
        img.write(ivec, bytes([sym['IHAND'] & 255, sym['IHAND'] >> 8]))
        sym['IVEC'] = ivec
    else:
        spans = [(entry + 3, entry + 0x20A), (entry + 0x20F, entry + 0x25E), (entry + 0x260, entry + 0x2D2)]
        stubs = {entry: 'READ'}
        ch, sym = SH.make(spans, drop=('상태', '쓰기', '키 입력', '인터럽트 응답'))
    for a, c in ch:
        img.write(a, c)
    for a, sname in stubs.items():
        t = sym[sname]
        img.write(a, bytes([0xC3, t & 255, t >> 8]))
    if kind == 'boot':
        img.write(entry + 0x20B, bytes([0x06, 0xFF, 0xAF, 0xC9]))       # 상태: B = FF(디스크 번호 검사 안 함), A = 0
        img.write(entry + 0x25F, bytes([0xC9]))                          # 초기화(MB8877 복구 루프): 아무것도 안 함 (첫 읽기 때 복구)
    log.append('%s 라이브러리 교체: 읽기 진입점 %04X (%s 복사본), 코드 %d 바이트' % (name, entry, kind, sum(len(c) for _, c in ch)))
    return sym


# 기본 패치 규칙. SAFE_RULES = X1 코드가 SPC-1500 에서 기계를 엉키게 하는 것(어떤 X1 디스크에도 적용), LIB_RULES = 디스크 라이브러리를 교체했을 때만(벡터가 그 안에 있음).
# 같은 형식으로 사용자가 x1rules/*.json 에 더할 수 있음 (tools/x1rules.py 설명)
SAFE_RULES = [
    {"name": "수직 귀선 대기 1A01 bit2 → bit7 (첫 단계)", "sig": "01 01 1A ED 78 CB 57", "repl": "?? ?? ?? ?? ?? CB 7F",
     "note": "SPC-1500 은 8255 포트 B bit7 이 CRTC vsync (bit2 는 항상 0 이라 영원히 기다림). 대기 루프는 프레임에 맞춰 도는 점만 같으면 됨"},
    {"name": "수직 귀선 대기 1A01 bit2 → bit7 (두 번째 단계)", "sig": "C2 .. .. ED 78 CB 57 CA", "repl": "?? ?? ?? ?? ?? CB 7F ??"},
    {"name": "수직 귀선 대기 1A01 bit2 → bit7 (LD D,A 가 끼어든 형, 첫 단계)", "sig": "01 01 1A .. ED 78 CB 57", "repl": "?? ?? ?? ?? ?? ?? ?? 7F"},
    {"name": "수직 귀선 대기 1A01 bit2 → bit7 (JR 형, 두 번째 단계)", "sig": "20 .. ED 78 CB 57 28", "repl": "?? ?? ?? ?? ?? 7F ??"},
    {"name": "글자 RAM 지우기를 0x2000 까지만", "sig": "01 00 40 AF 0B ED 79 78 B1 C2 .. ..", "repl": "?? ?? ?? ?? ?? ?? ?? ?? FE 21 30 F7",
     "note": "X1 은 포트 3FFF~0001 전부에 0 을 쓰지만 SPC-1500 은 1D/1E(ROM/RAM 선택)·08/0C(FDC)·1A(8255) 가 섞여 있어 ROM 이 보이거나 카드가 엉킴"},
    {"name": "글자 RAM 지우기(중첩 루프형 8x0800 포트)를 0x2000 부터 4 덩이만", "sig": "21 00 08 01 00 00 3E 08 F5 E5 C5 AF ED 79", "repl": "?? ?? ?? ?? 00 20 ?? 04 ?? ?? ?? ?? ?? ??",
     "note": "galaga 형: 포트 0000~3FFF 를 0 으로 채움 → 1D/1E(ROM/RAM 선택)·08/0C(FDC) 까지 써서 ROM 이 보이거나 멈춤. 2000~3FFF(글자·속성 RAM)만"},
]
LIB_RULES = [
    {"name": "IM 2 표 위치 I={IH} (LD HL / LD A,H / LD I,A 형)", "sig": "21 .. .. 7C ED 47", "repl": "?? 00 {IH} ?? ?? ??",
     "note": "SPC-1500 의 60Hz IRQ 는 버스 값 FF → (I<<8)|FF 를 읽음. 디스크 라이브러리 안(게임이 지우지 않는 곳)에 둔 벡터를 가리키게 ({IH} = 그 페이지)"},
    {"name": "IM 2 표 위치 I={IH} (LD HL / CALL 표 만들기 / IM 2 형)", "sig": "21 .. .. CD .. .. ED 5E", "repl": "?? 00 {IH} ?? ?? ?? ?? ??"},
]
BUILTIN_RULES = SAFE_RULES + LIB_RULES


def patch_keyget(d, secs, addr, skip=()):
    """X1 보조 CPU 키 읽기(응답 두 바이트): 'LD BC,1900 / LD A,E6 / OUT (C),A' 뒤 응답 두 번을 받아 'LD C,A / LD B,D' 까지의 구간(두 가지 모양:
       대기 루프가 JR 이거나 JP)을 'CALL KEYGET' + NOP 으로 바꾼다. KEYGET 은 BC = (상태, 키 코드)를 돌려줌 (HL·DE 보존)."""
    sigs = [
        [0x01, 0x00, 0x19, 0x3E, 0xE6, 0xED, 0x79, 0x01, 0x01, 0x1A, 0xED, 0x78, 0xCB, 0x6F, 0x20, None, 0x01, 0x00, 0x19, 0xED, 0x78, 0x57,
         0x01, 0x01, 0x1A, 0xED, 0x78, 0xCB, 0x6F, 0x20, None, 0x01, 0x00, 0x19, 0xED, 0x78, 0x4F, 0x42],
        [0x01, 0x00, 0x19, 0x3E, 0xE6, 0xED, 0x79, 0x01, 0x01, 0x1A, 0xED, 0x78, 0xCB, 0x6F, 0xC2, None, None, 0x01, 0x00, 0x19, 0xED, 0x78, 0x57,
         0x01, 0x01, 0x1A, 0xED, 0x78, 0xCB, 0x6F, 0xC2, None, None, 0x01, 0x00, 0x19, 0xED, 0x78, 0x4F, 0x42],
    ]
    n = 0
    for (t, r), (off, ln) in secs.items():
        if (t, r) in skip:                                  # 부트 본문은 KEYGET 이 올라오기 전에 돌므로 건드리지 않음
            continue
        buf = bytes(d[off:off + ln])
        for sig in sigs:
            for i in range(0, ln - len(sig) + 1):
                if match(buf, sig, i):
                    d[off + i:off + i + len(sig)] = bytes([0xCD, addr & 255, addr >> 8]) + bytes(len(sig) - 3)
                    n += 1
    return n


def insn_len(b, i):
    """Z80 명령 길이 (i 위치). 상대 점프(JR/DJNZ)면 None — 옮길 수 없는 명령"""
    op = b[i]
    if op in (0x10, 0x18, 0x20, 0x28, 0x30, 0x38):
        return None
    if op in (0xCB,):
        return 2
    if op == 0xED:
        return 4 if b[i + 1] in (0x43, 0x4B, 0x53, 0x5B, 0x63, 0x6B, 0x73, 0x7B) else 2
    if op in (0xDD, 0xFD):
        o2 = b[i + 1]
        if o2 == 0xCB:
            return 4
        if o2 in (0x21, 0x22, 0x2A):
            return 4
        if o2 == 0x36:
            return 4
        if o2 in (0x34, 0x35, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x77, 0x46, 0x4E, 0x56, 0x5E, 0x66, 0x6E, 0x7E, 0x86, 0x8E, 0x96, 0x9E, 0xA6, 0xAE, 0xB6, 0xBE):
            return 3
        return 2
    if op in (0x06, 0x0E, 0x16, 0x1E, 0x26, 0x2E, 0x36, 0x3E, 0xC6, 0xCE, 0xD6, 0xDE, 0xE6, 0xEE, 0xF6, 0xFE, 0xD3, 0xDB):
        return 2
    if op in (0x01, 0x11, 0x21, 0x31, 0x22, 0x2A, 0x32, 0x3A) or (op & 0xC7) in (0xC2, 0xC4) or op in (0xC3, 0xCD):
        return 3
    return 1


def irq_stub(img, body, load, size, exe, log):
    """X1 게임은 인터럽트를 거의 안 쓰는데(CTC·보조 CPU 가 설정할 때만), SPC-1500 은 60Hz IRQ 가 항상 와서 EI 를 하는 순간 RST 38(0038)로 감.
       0038 이 비어 있으면 폭주하므로 실행 시작 직후에 IM 1 + 0038 = EI/RETI 를 깔아 준다 (부트 본문 안의 빈 자리에 작은 코드를 두고 실행 주소에서 점프)."""
    off = exe - load
    if not 0 <= off < size - 8:
        log.append('인터럽트 보호 못 함: 실행 주소가 본문 밖')
        return
    n = 0
    while n < 3:
        ln = insn_len(body, off + n)
        if ln is None:
            log.append('인터럽트 보호 못 함: 실행 주소의 명령을 옮길 수 없음(상대 점프)')
            return
        n += ln
    moved = body[off:off + n]
    # IM 2, I = FA, 버스 값 FF → 벡터 표 FAFF(2바이트) = FB10, 핸들러 FB10 = EI / RETI. 게임이 0038 쪽 RAM 을 덮어써도 안전
    code = bytes([0xF5,
                  0x3E, 0xFB, 0x32, 0x10, 0xFB, 0x3E, 0xED, 0x32, 0x11, 0xFB, 0x3E, 0x4D, 0x32, 0x12, 0xFB,
                  0x3E, 0x10, 0x32, 0xFF, 0xFA, 0x3E, 0xFB, 0x32, 0x00, 0xFB,
                  0x3E, 0xFA, 0xED, 0x47, 0xED, 0x5E, 0xF1]) + moved + bytes([0xC3, (exe + n) & 255, (exe + n) >> 8])
    need = len(code)
    pos = -1
    for i in range(0, size - need):
        if abs((load + i) - exe) < need + 8 and load + i < exe + n:
            continue
        if body[i:i + need] == bytes(need):
            pos = i
            break
    if pos < 0:
        log.append('인터럽트 보호 못 함: 본문에 빈 자리(%d 바이트)가 없음' % need)
        return
    stub = load + pos
    img.write(stub, code)
    img.write(exe, bytes([0xC3, stub & 255, stub >> 8]) + bytes(n - 3))
    log.append('인터럽트 보호: 실행 주소 %04X → %04X(IM 1, 0038=EI/RETI)' % (exe, stub))


def patch(data, disk_path=None):
    d = bytearray(data)
    log = []
    secs = d88_sectors(d)
    # 1) 게임 본체 복사본: 1024바이트 섹터마다 서명을 찾는다. 적재 주소는 서명 속 절대 주소(CALL 의 대상 = 진입점 + 0x14A)에서 구함
    found = 0
    key_addr = None
    ivec = None
    boot_keys = set()
    for (t, r), (off, ln) in sorted(secs.items()):
        if ln < 256:
            continue
        for pos in range(0, ln - len(GAME_SIG)):
            if match(d[off:off + ln], GAME_SIG, pos):
                a1 = d[off + pos + 6] | d[off + pos + 7] << 8
                entry = a1 - 0x14A
                base = entry - pos                         # 이 섹터가 올라가는 RAM 주소
                img = Image(d)
                # 연속한 섹터(같은 트랙, R+1...)를 이어서 올라간다고 보고 함께 매핑 (진입점 뒤 0x530 바이트 필요)
                rr, a = r, base
                while a < entry + 0x530 and (t, rr) in secs:
                    o2, l2 = secs[(t, rr)]
                    img.add(a, o2, l2)
                    a += l2
                    rr += 1
                gsym = apply_lib(img, entry, 'game', log, '트랙 %d R%d 의' % (t, r))
                key_addr, ivec = gsym.get('KEYGET'), gsym.get('IVEC')
                found += 1
                break
    # 2) 부트 본문 복사본: 부트 섹터 머리(크기·적재·시작)로 본문을 매핑
    b = secs.get((0, 1))
    if b:
        boff = b[0]
        size, load, start = struct.unpack_from('<H', d, boff + 0x12)[0], struct.unpack_from('<H', d, boff + 0x14)[0], struct.unpack_from('<H', d, boff + 0x1E)[0]
        img = Image(d)
        for k in range((size + 255) // 256):
            s_ = start + k
            key = (s_ // 16, s_ % 16 + 1)
            if key in secs and secs[key][1] == 256:
                img.add(load + k * 256, secs[key][0], 256)
                boot_keys.add(key)
        body = img.read(load, size)
        exe = struct.unpack_from('<H', d, boff + 0x16)[0]
        for pos in range(0, size - len(BOOT_SIG)):
            if match(body, BOOT_SIG, pos):
                apply_lib(img, load + pos, 'boot', log, '부트 본문')
                irq_stub(img, img.read(load, size), load, size, exe, log)
                found += 1
                break
    import x1rules as RU
    if found and key_addr:
        n = patch_keyget(d, secs, key_addr, boot_keys)
        log.append('X1 보조 CPU 키 읽기(E6) %d 곳을 SPC-1500 키 행렬 읽기(%04X)로 교체' % (n, key_addr))
    ih = '%02X' % ((ivec >> 8) if ivec else 0xFA)
    rl = []
    for r in (SAFE_RULES + (LIB_RULES if found else [])):           # 안전 규칙은 어떤 X1 디스크에도, IM 2 표 규칙은 라이브러리를 바꿨을 때만
        r = dict(r)
        for k in ('name', 'repl', 'note'):
            if k in r:
                r[k] = r[k].replace('{IH}', ih)
        rl.append(RU.Rule(r, '기본'))
    nsafe = RU.apply(d, secs, rl, log)
    if not found:
        log.append('디스크 라이브러리 서명을 못 찾음 (dome 계열 라이브러리가 아님) — 디스크 읽기 루틴은 그대로(이 로더는 따로 분석해야 함)')
    user, errs = RU.find_rules(disk_path, os.path.dirname(os.path.abspath(__file__)))
    log += errs
    nuser = RU.apply(d, secs, user, log) if user else 0
    if user and not nuser:
        log.append('사용자 규칙 %d 개를 읽었지만 맞는 곳이 없음' % len(user))
    result = bytes(d) if (found or nuser or nsafe) else bytes(data)
    RU.scan(d, secs, log)                       # 남은 X1 전용 접근 보고
    return result, log


if __name__ == '__main__':
    src = sys.argv[1]
    out, lg = patch(open(src, 'rb').read(), src)
    for line in lg:
        print(line)
    if len(sys.argv) > 2:
        open(sys.argv[2], 'wb').write(out)
