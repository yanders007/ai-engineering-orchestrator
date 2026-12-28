# AI Engineering Orchestrator — one-line install (Windows), OpenCode-style:
#   irm https://raw.githubusercontent.com/yanders007/ai-engineering-orchestrator/main/install.ps1 | iex
# Downloads the prebuilt Rust binary from GitHub Releases. No Python, no pip.
$ErrorActionPreference = "Stop"
$Repo = "yanders007/ai-engineering-orchestrator"
$Dest = if ($env:ORCHESTRATOR_INSTALL_DIR) { $env:ORCHESTRATOR_INSTALL_DIR }
        else { Join-Path $env:LOCALAPPDATA "Programs\orchestrator" }
$Asset = "orchestrator-x86_64-pc-windows-msvc.zip"
$Url = "https://github.com/$Repo/releases/latest/download/$Asset"
$Tmp = Join-Path $env:TEMP "orchestrator-install.zip"
Write-Host "==> Downloading orchestrator from GitHub Releases"
try { Invoke-WebRequest -Uri $Url -OutFile $Tmp }
catch {
  Write-Host "No release binary yet. Build from source:"
  Write-Host "  cargo install --git https://github.com/$Repo orchestrator-cli"
  exit 1
}
New-Item -ItemType Directory -Force -Path $Dest | Out-Null
Expand-Archive -Force $Tmp $Dest
Remove-Item $Tmp
Write-Host "Done: $Dest\orchestrator.exe"
if ($env:PATH -notlike "*$Dest*") { Write-Host "Add to PATH: $Dest" }
Write-Host "Try: orchestrator --help"
