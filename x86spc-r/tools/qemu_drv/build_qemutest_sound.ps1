# made in Kim.T.W. 수정일 : 2026-12-20
# [시험용 소스] diag 전용 — 제품판·개인판에 들어가면 안 됨
# QEMU 시험 소리 블록 QEMUTESTSND 만들기: drivers\qemutest_sound_v1 의 파일 셋(v1 됨 · v2 init 실패 · v3 init 에서 멈춤)을 .DRV 로 빌드해
# rust\target_drv\qemutest_sound\ 에 넣는다 (빌드 산출물 폴더 — 제품 블록 폴더 `블록\SOUND\` 와 떨어뜨려 릴리스에 섞이지 않게). BLOCK.INI 는 drv_gate.sh 가 만든다.
#
# 쓰는 법 (rust 폴더에서):
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\qemu_drv\build_qemutest_sound.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)   # ...\rust
$out = Join-Path $root 'target_drv\qemutest_sound'

Push-Location $root
try {
    $env:RUSTFLAGS = '-C link-arg=/Brepro'
    & cargo build --locked --release -p drv-qemutest-sound-v1 --features diag --target x86_64-unknown-uefi --target-dir target_drv --bins
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
} finally {
    Remove-Item Env:\RUSTFLAGS -ErrorAction SilentlyContinue
    Pop-Location
}
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($v in 1..3) {
    $built = Join-Path $root "target_drv\x86_64-unknown-uefi\release\QEMUTESTSND_v$v.efi"
    Copy-Item -Force $built (Join-Path $out "QEMUTESTSND_v$v.DRV")
}
Get-ChildItem $out | ForEach-Object { '{0,-24} {1,8} bytes  {2}' -f $_.Name, $_.Length, (Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLower() }
