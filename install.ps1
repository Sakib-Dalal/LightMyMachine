# LightMyMachine installer for Windows.
#   irm https://raw.githubusercontent.com/Sakib-Dalal/LightMyMachine/main/install.ps1 | iex
# Drops lightmymachine.exe in %LOCALAPPDATA%\LightMyMachine and adds it to PATH.
$ErrorActionPreference = 'Stop'

$repo = 'Sakib-Dalal/LightMyMachine'
$bin  = 'lightmymachine'
$arch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'aarch64' } else { 'x86_64' }
$target = "$arch-pc-windows-msvc"

$dest = Join-Path $env:LOCALAPPDATA 'LightMyMachine'
New-Item -ItemType Directory -Force -Path $dest | Out-Null
$zip = Join-Path $env:TEMP "$bin-$target.zip"

Write-Host "  lightmymachine - windows $arch - installing to $dest"

$release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest"
$asset = $release.assets | Where-Object { $_.name -eq "$bin-$target.zip" } | Select-Object -First 1

if ($asset) {
    Invoke-WebRequest $asset.browser_download_url -OutFile $zip
    $unpack = Join-Path $env:TEMP "lmm-unpack"
    if (Test-Path $unpack) { Remove-Item -Recurse -Force $unpack }
    Expand-Archive -Force $zip $unpack
    # The zip keeps the target name as its top folder.
    $exe = Get-ChildItem -Path $unpack -Recurse -Filter "$bin.exe" | Select-Object -First 1
    if (-not $exe) { throw "archive had no $bin.exe inside" }
    Copy-Item $exe.FullName (Join-Path $dest "$bin.exe") -Force
    Write-Host "  installed the prebuilt binary"
} else {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "no release for $arch and no cargo. install rust from https://rustup.rs, then run this again"
    }
    Write-Host "  no prebuilt binary, building from source (about a minute)"
    $src = Join-Path $env:TEMP "lightmymachine-src"
    if (Test-Path $src) { Remove-Item -Recurse -Force $src }
    git clone --depth 1 "https://github.com/$repo.git" $src | Out-Null
    Push-Location $src
    cargo build --release --quiet
    Pop-Location
    Copy-Item (Join-Path $src "target\release\$bin.exe") (Join-Path $dest "$bin.exe") -Force
    Write-Host "  built from source"
}

# lmm.cmd keeps the short name working in cmd and powershell.
$shim = Join-Path $dest 'lmm.cmd'
Set-Content -Path $shim -Value "@echo off`r`n`"%~dp0$bin.exe`" %*" -Encoding ASCII

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($userPath -notlike "*$dest*") {
    [Environment]::SetEnvironmentVariable('Path', "$userPath;$dest", 'User')
    Write-Host "  added $dest to your user PATH (open a new terminal)"
}

Write-Host "  done. try: lmm"
