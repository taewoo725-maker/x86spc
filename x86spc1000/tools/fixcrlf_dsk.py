import sys
# 텍스트 모드 전송(LF -> CRLF)으로 망가진 이미지 복구: CRLF -> LF, 줄어든 만큼 0 으로 채움 (끝의 0 이 잘려 크기가 맞춰졌던 것)
b = open(sys.argv[1], 'rb').read()
n = b.count(b'\r\n')
print('size', len(b), 'CRLF pairs', n, 'lone LF', b.count(b'\n') - n, 'lone CR', b.count(b'\r') - n)
f = b.replace(b'\r\n', b'\n')
f = f + bytes(max(0, 327680 - len(f)))
open(sys.argv[2], 'wb').write(f[:327680])
print('boot:', f[:24].hex(' '))
