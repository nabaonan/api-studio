# Package the Windows executable as a portable ZIP.
#
# Usage: scripts/package-windows.ps1 -Version 1.0.1 [-Binary target\release\apifox-studio.exe] [-OutDir dist]
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$Binary = "target\release\apifox-studio.exe",
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

if (-not (Test-Path $Binary)) {
    throw "package-windows: no executable at $Binary"
}

$Stage = Join-Path "build" "RustAPI-Studio-$Version-windows-x86_64"
if (Test-Path $Stage) {
    Remove-Item -Recurse -Force $Stage
}
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Copy-Item $Binary (Join-Path $Stage "rustapi-studio.exe")

$Readme = @"
RustAPI Studio（Windows x86_64）

运行要求
  - Windows 10 1809 或更新版本

直接运行
  双击 rustapi-studio.exe
  第一次运行时 Windows SmartScreen 可能提示未知发布者，选择“更多信息 → 仍要运行”。

提示
  本程序是便携版，不需要安装；删除整个文件夹即可卸载。
"@
Set-Content -Path (Join-Path $Stage "README.txt") -Value $Readme -Encoding utf8

$Zip = Join-Path $OutDir "RustAPI-Studio-$Version-windows-x86_64.zip"
if (Test-Path $Zip) {
    Remove-Item -Force $Zip
}
Compress-Archive -Path (Join-Path $Stage "*") -DestinationPath $Zip -CompressionLevel Optimal

Write-Host "package-windows: wrote $Zip"
