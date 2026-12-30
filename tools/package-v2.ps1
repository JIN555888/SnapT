# 2.0(Tauri) Windows 배포용 zip 을 release\v2 폴더에 만든다. 먼저 app 폴더에서 "npx tauri build --no-bundle" 로 빌드한다.
# 1.x 자동 업데이트가 2.0 을 찾을 수 있게 1.x 와 같은 이름 두 가지로 같은 내용을 담는다.
#   SnapTranslate-<버전>-win-x64.zip                : 1.x 작은 배포본·2.x 가 받는 이름
#   SnapTranslate-<버전>-win-x64-self-contained.zip : 1.x 런타임 포함판이 받는 이름(내용 같음)
# Visual C++ 런타임 DLL 을 실행 파일 옆에 같이 넣는다(런타임이 설치되지 않은 PC 에서도 돌도록, 앱 로컬 배포).
# 사용: pwsh -File tools\package-v2.ps1
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot -Parent
$conf = Get-Content (Join-Path $root 'app\src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$version = $conf.version
$exe = Join-Path $root 'app\src-tauri\target\release\snaptranslate.exe'
if (-not (Test-Path $exe)) { throw "빌드한 실행 파일이 없습니다: $exe" }

$out = Join-Path $root 'release\v2'
$stage = Join-Path $out 'stage'
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null

Copy-Item $exe (Join-Path $stage 'SnapTranslate.exe')
Copy-Item (Join-Path $root 'README.md') $stage
Copy-Item (Join-Path $root 'LICENSE') (Join-Path $stage 'LICENSE.txt')
Copy-Item (Join-Path $root 'THIRD-PARTY-NOTICES.md') $stage

# Visual Studio 에 들어 있는 재배포용 C++ 런타임(x64)
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -property installationPath
$crt = Get-ChildItem (Join-Path $vs 'VC\Redist\MSVC') -Directory |
    Sort-Object Name -Descending |
    ForEach-Object { Get-ChildItem (Join-Path $_.FullName 'x64') -Directory -Filter 'Microsoft.VC*.CRT' -ErrorAction SilentlyContinue } |
    Select-Object -First 1
if (-not $crt) { throw 'Visual C++ 재배포 런타임 폴더를 찾지 못했습니다.' }
foreach ($dll in 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll') {
    Copy-Item (Join-Path $crt.FullName $dll) $stage
}

$files = Get-ChildItem $stage -File
foreach ($name in "SnapTranslate-$version-win-x64", "SnapTranslate-$version-win-x64-self-contained") {
    $zip = Join-Path $out "$name.zip"
    Compress-Archive -Path $files.FullName -DestinationPath $zip -Force
    $size = [Math]::Round((Get-Item $zip).Length / 1MB, 1)
    "$name.zip  ${size} MB  (" + (($files | ForEach-Object Name) -join ', ') + ")"
}
