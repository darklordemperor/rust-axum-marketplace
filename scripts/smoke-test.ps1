# Automated Post-Deploy Smoke Test for Rust Axum Marketplace
param(
  [string]$ApiBase = "http://localhost:8090",
  [string]$WebBase = "http://localhost:5173",
  [string]$GrafanaBase = "http://localhost:3005",
  [string]$LokiBase = "http://localhost:3100"
)

$ErrorActionPreference = "Stop"
$passed = 0

function Check($name, [scriptblock]$fn) {
  try {
    & $fn
    Write-Host "[PASS] $name" -ForegroundColor Green
    $script:passed++
  } catch {
    Write-Host "[FAIL] $name : $($_.Exception.Message)" -ForegroundColor Red
    exit 1
  }
}

Check "API /health/live returns 200" {
  $r = Invoke-RestMethod "$ApiBase/health/live"
  if ($r.status -ne "alive") { throw "Unexpected status: $($r.status)" }
}

Check "API /health/ready returns ready + DB up" {
  $r = Invoke-RestMethod "$ApiBase/health/ready"
  if ($r.status -ne "ready" -or $r.database -ne "up") { throw "Not ready: $($r | ConvertTo-Json -Compress)" }
}

Check "API /metrics/prometheus exposes RED & pool metrics" {
  $m = (Invoke-WebRequest -UseBasicParsing "$ApiBase/metrics/prometheus").Content
  if ($m -notmatch "marketplace_db_pool_connections" -or $m -notmatch "marketplace_auth_lockouts_total") {
    throw "Missing expected Prometheus metrics"
  }
}

Check "API /api/v1/categories supports ETag / 304 Not Modified" {
  $r1 = Invoke-WebRequest -UseBasicParsing "$ApiBase/api/v1/categories"
  $etag = $r1.Headers["ETag"]
  if (-not $etag) { throw "Missing ETag header" }
  try {
    $null = Invoke-WebRequest -UseBasicParsing "$ApiBase/api/v1/categories" -Headers @{ "If-None-Match" = $etag }
    throw "Expected 304 Not Modified"
  } catch {
    if ($_.Exception.Response.StatusCode.value__ -ne 304) { throw }
  }
}

Check "API /api/v1/products/suggest fuzzy search works" {
  $s = Invoke-RestMethod "$ApiBase/api/v1/products/suggest?q=keybord"
  if ($s.Count -lt 1) { throw "Expected fuzzy suggestions for 'keybord'" }
}

Check "Auth login succeeds for demo buyer" {
  $body = '{"email":"buyer@demo.local","password":"Password123!"}'
  $a = Invoke-RestMethod -Method Post -Uri "$ApiBase/api/v1/auth/login" -ContentType "application/json" -Body $body
  if (-not $a.access_token) { throw "Missing access_token" }
}

Check "Web frontend responds on $WebBase" {
  $w = Invoke-WebRequest -UseBasicParsing $WebBase
  if ($w.StatusCode -ne 200) { throw "Unexpected Web status $($w.StatusCode)" }
}

Check "Grafana & Loki observability stack reachable" {
  $ds = Invoke-RestMethod "$GrafanaBase/api/datasources"
  if ($ds.Count -lt 2) { throw "Expected >=2 Grafana datasources" }
  $ready = (Invoke-WebRequest -UseBasicParsing "$LokiBase/ready").Content
  if ($ready -notmatch "ready") { throw "Loki not ready" }
}

Write-Host "`nAll $passed smoke checks passed!" -ForegroundColor Cyan
