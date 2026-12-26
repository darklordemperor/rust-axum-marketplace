param(
  [string]$ApiUrl = "http://localhost:8090",
  [switch]$Offline
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$specPath = Join-Path $root "shared\openapi.json"
New-Item -ItemType Directory -Force -Path (Split-Path $specPath) | Out-Null

if ($Offline) {
  Write-Host "Exporting OpenAPI spec offline via cargo run --bin export_openapi ..."
  $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:LOCALAPPDATA\Microsoft\WinGet\Links;$env:PATH"
  Push-Location (Join-Path $root "backend")
  cargo run --bin export_openapi -- $specPath
  Pop-Location
} else {
  Write-Host "Fetching OpenAPI spec from $ApiUrl/api-docs/openapi.json ..."
  try {
    Invoke-WebRequest -Uri "$ApiUrl/api-docs/openapi.json" -OutFile $specPath
  } catch {
    Write-Host "Live API unreachable; falling back to offline export_openapi binary..."
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:LOCALAPPDATA\Microsoft\WinGet\Links;$env:PATH"
    Push-Location (Join-Path $root "backend")
    cargo run --bin export_openapi -- $specPath
    Pop-Location
  }
}

Write-Host "Generating TypeScript types for web and mobile..."
npx --yes openapi-typescript $specPath -o (Join-Path $root "web\src\lib\openapi.d.ts")
npx --yes openapi-typescript $specPath -o (Join-Path $root "mobile\src\lib\openapi.d.ts")
Write-Host "Done! Updated shared/openapi.json, web/src/lib/openapi.d.ts, and mobile/src/lib/openapi.d.ts"
