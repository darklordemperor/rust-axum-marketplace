# CI Quality Gate Script for Rust Axum Modular Monolith Marketplace
$ErrorActionPreference = 'Stop'

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:LOCALAPPDATA\Microsoft\WinGet\Links;$env:PATH"
$root = Split-Path -Parent $PSScriptRoot

Write-Host "`n=== [1/4] Rust Clippy (-D warnings) ===" -ForegroundColor Cyan
Push-Location (Join-Path $root 'backend')
cargo clippy --all-targets -- -D warnings
if ($LASTEXITCODE -ne 0) { Pop-Location; exit 1 }
Pop-Location

Write-Host "`n=== [2/4] Web Lint (oxlint) & Unit Tests (vitest) ===" -ForegroundColor Cyan
Push-Location (Join-Path $root 'web')
npm run lint
if ($LASTEXITCODE -ne 0) { Pop-Location; exit 1 }
npx vitest run
if ($LASTEXITCODE -ne 0) { Pop-Location; exit 1 }

Write-Host "`n=== [3/4] Web TypeScript & Production Build ===" -ForegroundColor Cyan
npm run build
if ($LASTEXITCODE -ne 0) { Pop-Location; exit 1 }
Pop-Location

Write-Host "`n=== [4/4] Live 8-Point Smoke Test ===" -ForegroundColor Cyan
& (Join-Path $PSScriptRoot 'smoke-test.ps1')
if ($LASTEXITCODE -ne 0) { exit 1 }

Write-Host "`nALL CI QUALITY GATES PASSED!" -ForegroundColor Green
