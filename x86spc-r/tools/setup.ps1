# 새 컴퓨터에서 X86SPC R 작업 준비 (docs/17 §2). 저장소를 clone 한 뒤 저장소 폴더에서:
#   powershell -NoProfile -ExecutionPolicy Bypass -File x86spc-r\tools\setup.ps1 -RomDir <ROM 이 있는 폴더>
# 하는 일: 커밋 이메일 설정, 저장소에 없는 usb\DRV·usb\fonts 를 GitHub 릴리스에서 채움, ROM 복사, 도구 확인.
# 이미 있는 파일은 덮어쓰지 않는다.
param(
    [string]$RomDir = '',   # spcall.rom, MC6847.ROM, sd725a.bin 이 있는 폴더 (없으면 건너뜀)
    [string]$Zip = ''       # 받아 둔 릴리스 zip (없으면 내려받음)
)
$ErrorActionPreference = 'Stop'
$r = Split-Path -Parent $PSScriptRoot          # x86spc-r
$top = Split-Path -Parent $r
$usb = Join-Path $r 'usb'
$url = 'https://github.com/taewoo725-maker/x86spc/releases/download/x86spc-r-v0.0.1/X86SPC-R_v0.0.1_usb.zip'
$sha = '0B1C6BB52142EF73CFE14CD5FA24DC198BCE853DDAF778F55751D6FF29C039F9'

# 1. 커밋 이메일 (이 저장소에만)
if (Get-Command git -ErrorAction SilentlyContinue) {
    git -C $top config user.email '337934259+taewoo725-maker@users.noreply.github.com'
    if (-not (git -C $top config user.name)) { git -C $top config user.name "Kim.T.W's Workshop" }
    'git: 커밋 이메일 설정함'
}

# 2. 드라이버 블록·글꼴
if ((Test-Path "$usb\DRV") -and (Test-Path "$usb\fonts")) {
    'usb\DRV, usb\fonts: 이미 있음'
} else {
    $tmp = Join-Path $env:TEMP ('x86spc_setup_' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force $tmp | Out-Null
    if (-not $Zip) {
        $Zip = Join-Path $tmp 'usb.zip'
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -Uri $url -OutFile $Zip -UseBasicParsing
    }
    if ((Get-FileHash $Zip -Algorithm SHA256).Hash -ne $sha) { throw "릴리스 zip 의 해시가 다름: $Zip" }
    Expand-Archive -Path $Zip -DestinationPath "$tmp\x"
    foreach ($d in 'DRV', 'fonts') {
        if (-not (Test-Path "$usb\$d")) {
            New-Item -ItemType Directory -Force $usb | Out-Null
            Copy-Item -Recurse "$tmp\x\$d" "$usb\$d"
            "usb\$d : 채움"
        }
    }
}
New-Item -ItemType Directory -Force "$usb\EFI\BOOT", "$usb\Machines\SPC-1000" | Out-Null

# 3. ROM
foreach ($n in 'spcall.rom', 'MC6847.ROM', 'sd725a.bin') {
    $to = "$usb\Machines\SPC-1000\$n"
    if (-not (Test-Path $to) -and $RomDir -and (Test-Path (Join-Path $RomDir $n))) { Copy-Item (Join-Path $RomDir $n) $to }
    if (Test-Path $to) { "ROM $n : 있음" } else { "ROM $n : 없음 — usb\Machines\SPC-1000\ 에 넣으세요" }
}

# 4. 도구
foreach ($c in 'git', 'cargo', 'gh', 'wsl') {
    if (Get-Command $c -ErrorAction SilentlyContinue) { "도구 $c : 있음" } else { "도구 $c : 없음 (docs\17 §2.1)" }
}
'준비 끝. 빌드는 docs\17 §3.'
