param(
  [string]$ApiUrl = "http://localhost:8090"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$specPath = Join-Path $root "shared\openapi.json"
New-Item -ItemType Directory -Force -Path (Split-Path $specPath) | Out-Null

Write-Host "Fetching OpenAPI spec from $ApiUrl/api-docs/openapi.json ..."
Invoke-WebRequest -Uri "$ApiUrl/api-docs/openapi.json" -OutFile $specPath

Write-Host "Generating TypeScript types for web and mobile..."
npx --yes openapi-typescript $specPath -o (Join-Path $root "web\src\lib\openapi.d.ts")
npx --yes openapi-typescript $specPath -o (Join-Path $root "mobile\src\lib\openapi.d.ts")
Write-Host "Done! Updated web/src/lib/openapi.d.ts and mobile/src/lib/openapi.d.ts"
