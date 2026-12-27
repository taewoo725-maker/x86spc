# 부팅 타이틀의 방 그림 굽기

X86MSX 의 굽기 도구(NEWmsx `docs/시스템보기_3D시안`, 2026-12-27)를 복사해 가운데 책상의 본체만 SPC-1000 으로 바꾼 것.
결과는 `crates/title/assets/room.png` (1920×1080 RGBA, 모니터는 꺼진 채, A = 모니터 화면 자리).

1. `python make_room.py <작업 폴더>\room.html` — 바탕은 `D:\클로드 작업\내 방 3D.html` (읽기만 함). 본체 모양은 `MSXSET` 의 "SPC-1000" 부분.
2. `python bake_server.py 8765 <작업 폴더>\out <작업 폴더>`
3. 브라우저에서 `http://127.0.0.1:8765/room.html#{"bake":1,"ui":0}` 를 열고 콘솔에서 `await window.titleShot({})`
   (함께 보일 기기는 `titleShot({show:[...]})`, 기본은 드라이브 A 하나) → `out` 에 `title_rgb.png`·`title_mask.png`
4. `python join.py <작업 폴더>\out ..\..\crates\title\assets\room.png`
5. `cargo test -p title` (모니터 화면 자리가 가운데에 있는지 등)

`preview.png` 는 QEMU 에서 찍은 타이틀 장면, `room_preview.jpg` 는 구운 방 그림.
