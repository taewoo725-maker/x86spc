X1 시험 스크립트 모음 (WSL 에서 `wsl -e bash <스크립트>`; Git Bash 에서 부를 땐 MSYS_NO_PATHCONV=1)
이 PC 의 경로(C:\Users\user\Desktop\X1 = ROM, ...\AppData\Local\Temp\x1g = 압축을 푼 게임 디스크, /mnt/h/SPC-1000)가 박혀 있으니
집 PC 에서는 각 스크립트 맨 위의 D=, SRC=, B= 경로를 바꿔서 쓸 것.
  x1reg.sh     디스크 전체를 예전 x1run(x1run_old)과 새 x1run 으로 돌려 그래픽 도달 비교 (퇴보 확인)
  x1game.sh    게임(폴더) 단위, turbo, 첫 디스크 A + 둘째 B
  x1game2.sh   부팅 디스크(첫 바이트 01)를 A 로 다시
  tg.sh        turbo IPL(32KB)이 필요한 20개 게임 (키 F,0,0)
  fe7.sh       프런트엔드(fehost)로 디스크 꽂고 키 입력해 화면 저장
  vcmp.sh      30개 표본 디스크 화면 전후 비교
  mk2.sh       FAT16 하드 이미지(+300KB 파일) 만들기, wt3.sh 하드 쓰기 시험(300KB 복사·SHA-1)
  x1regr.sh    기준 커밋(인자, 기본 c838871)과 지금 소스의 x1run 을 같은 디스크 602개·7000프레임으로 돌려 최종 화면(ppm)·레지스터 덤프를 바이트 단위로 견줌 (경로는 /mnt/h/SPC-1000, 작업 폴더 W= 환경변수)
  x1regrt.sh   turbo 판 회귀 시험: 32KB turbo IPL + 한자 ROM 으로 게임 폴더 299개(첫 디스크 A·둘째 B, 키 F·0·0)를 기준·지금으로 돌려 견주고, 다른 것은 R15 한 줄을 뺀 변형으로 자동 재시험 (x1regr.sh 를 먼저 돌려 디스크를 풀어 둘 것)
  spcregr.sh   SPC-1000(spctape)·SPC-1500(spc15run) 카세트 게임 회귀 시험: 기준 커밋과 지금 빌드를 같은 테이프로 돌려 텍스트·상태·최종 화면을 견줌 (wrote 경로 줄은 제외). 테이프 이름에 공백·괄호가 있어도 됨
  x1regr2.sh   x1regr.sh 에서 달라진 디스크만, 의심 가는 한 줄(R15 읽기)을 뺀 변형 빌드로 다시 돌려 원인이 그 한 줄뿐인지 확인
  galagacheck.sh / galagafe.sh  갤러그 제목에서 Space 로 LEVEL 선택이 나오는지 (헤드리스 / 프런트엔드)
  propshots.sh menushots.sh runmenu.sh cmtshot.sh cmtplay.sh resetpress.sh x1devshot.sh  프런트엔드 화면 캡처 (속성 창·메뉴·데이터 레코더·리셋·장치 상태)
