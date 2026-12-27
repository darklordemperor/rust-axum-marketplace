# Run EXPLAIN (ANALYZE, BUFFERS) on hot-path marketplace queries to audit PostgreSQL 18 index usage.
param(
  [string]$Container = "rust-marketplace-postgres",
  [string]$User = "marketplace",
  [string]$Database = "marketplace"
)

$queries = @(
  "EXPLAIN (ANALYZE, BUFFERS) SELECT id, title, price_cents FROM products WHERE is_active = TRUE ORDER BY id DESC LIMIT 20;",
  "EXPLAIN (ANALYZE, BUFFERS) SELECT id, status, subtotal_cents FROM orders ORDER BY created_at DESC LIMIT 20;",
  "EXPLAIN (ANALYZE, BUFFERS) SELECT id, title, is_read FROM notifications WHERE is_read = FALSE ORDER BY created_at DESC LIMIT 20;",
  "EXPLAIN (ANALYZE, BUFFERS) SELECT id, event_type, status FROM outbox_events WHERE status = 'pending' AND next_attempt_at <= NOW() ORDER BY next_attempt_at ASC LIMIT 20;"
)

foreach ($q in $queries) {
  Write-Host "`n=== QUERY: $q ===" -ForegroundColor Cyan
  docker exec $Container psql -U $User -d $Database -c $q
}
