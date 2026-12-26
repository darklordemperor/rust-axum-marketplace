param(
  [Parameter(Mandatory = $true)]
  [string]$BackupFile,
  [string]$ContainerName = "rust-marketplace-postgres",
  [string]$DbUser = "marketplace",
  [string]$DbName = "marketplace"
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path $BackupFile)) {
  throw "Backup file not found: $BackupFile"
}

Write-Host "Restoring PostgreSQL database '$DbName' from $BackupFile ..."
Get-Content -Path $BackupFile -Raw | docker exec -i $ContainerName psql -U $DbUser -d $DbName
Write-Host "Restore complete!"
