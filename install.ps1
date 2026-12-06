# EveryFinder 一键安装（portable，不需要 NSIS）
# 用法：irm https://raw.githubusercontent.com/hailuo1122/everyfinder/main/install.ps1 | iex
$ErrorActionPreference = 'Stop'

$Version = '0.1.0'
$Repo = 'hailuo1122/everyfinder'
$Url = "https://github.com/$Repo/releases/download/v$Version/EveryFinder-$Version-portable.zip"
$InstallDir = Join-Path $env:LOCALAPPDATA 'EveryFinder'
$Zip = Join-Path $env:TEMP 'everyfinder-portable.zip'

Write-Host '正在下载 EveryFinder…' -ForegroundColor Cyan
Invoke-WebRequest -Uri $Url -OutFile $Zip

Write-Host "解压到 $InstallDir …" -ForegroundColor Cyan
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Expand-Archive -Path $Zip -DestinationPath $InstallDir -Force
Remove-Item $Zip -Force -ErrorAction SilentlyContinue

$Exe = Join-Path $InstallDir 'everyfinder.exe'
if (-not (Test-Path $Exe)) { throw '安装失败：找不到 everyfinder.exe' }

# 开始菜单快捷方式
$StartMenu = [Environment]::GetFolderPath('StartMenu')
$Programs = Join-Path $StartMenu 'Programs'
New-Item -ItemType Directory -Force -Path $Programs | Out-Null
$Shortcut = Join-Path $Programs 'EveryFinder.lnk'
$Shell = New-Object -ComObject WScript.Shell
$Link = $Shell.CreateShortcut($Shortcut)
$Link.TargetPath = $Exe
$Link.WorkingDirectory = $InstallDir
$Link.Description = 'EveryFinder — 访达式文件管理器 + AI 磁盘上下文层'
$Link.Save()

Write-Host ''
Write-Host "✅ 已安装到 $InstallDir" -ForegroundColor Green
Write-Host "   开始菜单已添加 EveryFinder 快捷方式" -ForegroundColor Green
Write-Host ''
Write-Host '下一步（可选）：npx -y github:hailuo1122/everyfinder install' -ForegroundColor Cyan
Write-Host '  自动把 MCP 配置写进 Claude Code / Cursor / Windsurf / Cline 等 harness。' -ForegroundColor Cyan
