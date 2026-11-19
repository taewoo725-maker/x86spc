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
