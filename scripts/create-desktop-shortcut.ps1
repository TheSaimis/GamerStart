# Creates a Desktop shortcut to the built GamerStart app (Windows).
# Run after: npm run tauri build   (or: cargo build --release -p tauri-app in src-tauri)
$ErrorActionPreference = "Stop"
$projectRoot = Split-Path -Parent $PSScriptRoot

$exeCandidates = @(
  (Join-Path $projectRoot "src-tauri\target\release\GamerStart.exe")
  (Join-Path $projectRoot "src-tauri\target\release\tauri-app.exe")
  (Join-Path $projectRoot "src-tauri\target\debug\GamerStart.exe")
  (Join-Path $projectRoot "src-tauri\target\debug\tauri-app.exe")
)

$exe = $null
foreach ($c in $exeCandidates) {
  if (Test-Path -LiteralPath $c) {
    $exe = (Resolve-Path -LiteralPath $c).Path
    break
  }
}

if (-not $exe) {
  Write-Host ""
  Write-Host "Nerasta sukompiliuota programa (GamerStart.exe / tauri-app.exe)." -ForegroundColor Red
  Write-Host "Pirmiausia projekto šaknyje paleiskite: npm run tauri build" -ForegroundColor Yellow
  Write-Host ""
  exit 1
}

$WshShell = New-Object -ComObject WScript.Shell
# Geriau veikia su OneDrive / peradresuotu Desktop nei GetFolderPath
$desktop = $WshShell.SpecialFolders.Item("Desktop")
if (-not $desktop) {
  $desktop = Join-Path $env:USERPROFILE "Desktop"
}
if (-not (Test-Path -LiteralPath $desktop)) {
  try {
    New-Item -ItemType Directory -Force -Path $desktop | Out-Null
  } catch {}
}
if (-not (Test-Path -LiteralPath $desktop)) {
  # Jei OneDrive Desktop neegzistuoja – vietinis Desktop
  $desktop = Join-Path $env:USERPROFILE "Desktop"
  New-Item -ItemType Directory -Force -Path $desktop | Out-Null
}

$shortcutPath = Join-Path $desktop "GamerStart.lnk"
$shortcut = $WshShell.CreateShortcut($shortcutPath)
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = Split-Path -Parent $exe
$shortcut.Description = "GamerStart"
try {
  $shortcut.Save()
} catch {
  # OneDrive / peradresavimas kartais sugadina kelią – bandoma kita vieta
  $fallbacks = @(
    (Join-Path $env:USERPROFILE "Desktop")
    (Join-Path $env:PUBLIC "Desktop")
  )
  $saved = $false
  foreach ($dir in $fallbacks) {
    try {
      if (-not (Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
      }
      $shortcutPath = Join-Path $dir "GamerStart.lnk"
      $sc = $WshShell.CreateShortcut($shortcutPath)
      $sc.TargetPath = $exe
      $sc.WorkingDirectory = Split-Path -Parent $exe
      $sc.Description = "GamerStart"
      $sc.Save()
      $saved = $true
      break
    } catch {
      continue
    }
  }
  if (-not $saved) {
    throw
  }
}

Write-Host ""
Write-Host "Darbalaukio nuoroda sukurta:" -ForegroundColor Green
Write-Host "  $shortcutPath"
Write-Host "  -> $exe"
Write-Host ""
