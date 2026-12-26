param(
  [string]$ContainerName = "rust-marketplace-postgres",
  [string]$DbUser = "marketplace",
  [string]$DbName = "marketplace",
  [string]$OutDir = "backups"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$ts = Get-Date -Format "yyyyMMdd-HHmmss"
$outFile = Join-Path $OutDir "marketplace-$ts.sql"

Write-Host "Backing up PostgreSQL database '$DbName' from container '$ContainerName' to $outFile ..."
docker exec $ContainerName pg_dump -U $DbUser -d $DbName --clean --if-exists | Set-Content -Path $outFile -Encoding UTF8
Write-Host "Backup complete: $outFile ($([math]::Round((Get-Item $outFile).Length / 1KB, 1)) KB)"
