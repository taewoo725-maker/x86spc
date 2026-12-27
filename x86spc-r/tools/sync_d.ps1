# H: 작업 저장소를 D: 사본에 똑같이 저장한다 (docs/17 §4). 커밋한 뒤에 돌린다.
#   powershell -NoProfile -ExecutionPolicy Bypass -File x86spc-r\tools\sync_d.ps1
# 옮기는 것: 커밋·태그(git), x86spc-r\usb, 판 폴더(X86SPC_R*). D: 에만 있는 파일은 지우지 않는다.
param([string]$To = 'D:\에뮬만들기\SPC-1000')
$ErrorActionPreference = 'Stop'
$top = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not (Test-Path "$To\.git")) { throw "사본 저장소가 없음: $To" }
if ((Resolve-Path $To).Path -eq (Resolve-Path $top).Path) { throw '같은 폴더' }
function Invoke-Git { git -c safe.directory=* @args; if ($LASTEXITCODE -ne 0) { throw "git 실패: $args" } }

# 폴더를 옮겨 둔 것(삭제로만 보임)은 그대로 둔다. 그 밖의 변경이 있으면 멈춤
$other = @(Invoke-Git -C $To status --porcelain --untracked-files=no | Where-Object { $_ -notmatch '^ D ' })
if ($other.Count) { throw "$To 에 커밋하지 않은 변경이 있음 — 먼저 확인하세요" }
Invoke-Git -C $To fetch -q --force --tags $top main
Invoke-Git -C $To reset -q --mixed FETCH_HEAD
# H: 에 없는 맨 위 폴더(옮겨 둔 것)는 D: 에도 되살리지 않는다
$skip = @(Invoke-Git -C $top ls-tree -d --name-only HEAD | Where-Object { -not (Test-Path (Join-Path $top $_)) })
$paths = @('.') + @($skip | ForEach-Object { ":(exclude)$_" })
Invoke-Git -C $To checkout -q -- @paths
Invoke-Git -C $To update-ref refs/remotes/origin/main FETCH_HEAD
Invoke-Git -C $To config user.email '337934259+taewoo725-maker@users.noreply.github.com'

$dirs = @('x86spc-r\usb') + @(Get-ChildItem $top -Directory -Filter 'X86SPC_R*' | ForEach-Object Name)
foreach ($d in $dirs) {
    if (-not (Test-Path "$top\$d")) { continue }
    robocopy "$top\$d" "$To\$d" /E /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "복사 실패: $d" }
    $bad = @(Get-ChildItem "$top\$d" -Recurse -File -Force | Where-Object {
        $o = Join-Path "$To\$d" $_.FullName.Substring("$top\$d".Length + 1)
        -not (Test-Path -LiteralPath $o) -or (Get-FileHash -LiteralPath $o).Hash -ne (Get-FileHash -LiteralPath $_.FullName).Hash
    })
    if ($bad.Count) { throw "내용이 다름: $d ($($bad.Count)개)" }
    "$d : 같음"
}
"D: 저장 끝 — $(Invoke-Git -C $To log -1 --format='%h %s')"
