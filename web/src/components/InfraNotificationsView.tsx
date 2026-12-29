import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Bell, CheckCheck, Cpu, Mail, Radio } from 'lucide-react'

import {
  type HealthResponse,
  type MetricsResponse,
  type NotificationDto,
  type OutboxEventDto,
  apiRequest,
} from '../lib/api'
import { notifyToast } from '../lib/toast'
import { CardListSkeleton } from './Skeleton'

interface Props {
  token: string | null
  isSellerOrAdmin: boolean
  health?: HealthResponse
}

export function InfraNotificationsView({ token, isSellerOrAdmin, health }: Props) {
  const queryClient = useQueryClient()

  const metrics = useQuery({
    queryKey: ['metrics'],
    queryFn: () => apiRequest<MetricsResponse>('/metrics'),
    refetchInterval: 5000,
  })

  const notifications = useQuery({
    queryKey: ['notifications', token],
    queryFn: () => apiRequest<NotificationDto[]>('/api/v1/notifications', { token }),
    enabled: Boolean(token),
    refetchInterval: 5000,
  })

  const outbox = useQuery({
    queryKey: ['outbox', token],
    queryFn: () => apiRequest<OutboxEventDto[]>('/api/v1/system/outbox', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    refetchInterval: 5000,
  })

  const dbStatus = useQuery({
    queryKey: ['admin-db-status', token],
    queryFn: () =>
      apiRequest<{
        applied_migrations: number
        latest_migration_version: number
        database_size_mb: number
        active_connections: number
      }>('/api/v1/admin/db/status', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const sessions = useQuery({
    queryKey: ['auth-sessions', token],
    queryFn: () =>
      apiRequest<{ id: string; created_at: string; expires_at: string }[]>(
        '/api/v1/auth/sessions',
        { token },
      ),
    enabled: Boolean(token),
  })

  const deadLetters = useQuery({
    queryKey: ['admin-outbox-dlq', token],
    queryFn: () =>
      apiRequest<{ id: string; event_type: string; topic: string; attempts: number; last_error: string | null }[]>(
        '/api/v1/admin/outbox/dead-letter',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const dbIndexHealth = useQuery({
    queryKey: ['admin-db-indexes-health', token],
    queryFn: () =>
      apiRequest<{
        cache_hit_ratio_pct: number
        unused_indexes: { table_name: string; index_name: string; index_size_kb: number; idx_scan: number }[]
      }>('/api/v1/admin/db/indexes-health', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const depsHealth = useQuery({
    queryKey: ['admin-dependencies-health', token],
    queryFn: () =>
      apiRequest<{
        postgres_up: boolean
        postgres_latency_ms: number
        redis_configured: boolean
      }>('/api/v1/admin/system/dependencies', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const securitySummary = useQuery({
    queryKey: ['admin-security-summary', token],
    queryFn: () =>
      apiRequest<{
        auth_lockouts_total: number
        blocked_ips_count: number
        failed_logins_24h: number
      }>('/api/v1/admin/security/summary', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const runtimeInfo = useQuery({
    queryKey: ['admin-runtime-info', token],
    queryFn: () =>
      apiRequest<{
        app_env: string
        crate_version: string
        error_rate_5xx_pct: number
      }>('/api/v1/admin/system/runtime', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const tableSizes = useQuery({
    queryKey: ['admin-db-table-sizes', token],
    queryFn: () =>
      apiRequest<{ table_name: string; total_size_kb: number }[]>('/api/v1/admin/db/table-sizes', {
        token,
      }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const trafficSummary = useQuery({
    queryKey: ['admin-traffic-summary', token],
    queryFn: () =>
      apiRequest<{ avg_latency_ms: number; slow_queries_total: number }>(
        '/api/v1/admin/system/traffic-summary',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const apiKeysAudit = useQuery({
    queryKey: ['admin-api-keys-audit', token],
    queryFn: () =>
      apiRequest<{ active_keys: number; revoked_keys: number; stale_30d_keys: number }>(
        '/api/v1/admin/security/api-keys-audit',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const activeDbQueries = useQuery({
    queryKey: ['admin-db-active-queries', token],
    queryFn: () =>
      apiRequest<{ active_queries: number; waiting_locks: number; longest_running_secs: number }>(
        '/api/v1/admin/db/active-queries',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const securityCheckup = useQuery({
    queryKey: ['auth-security-checkup', token],
    queryFn: () =>
      apiRequest<{
        score: number
        totp_enabled: boolean
        email_verified: boolean
        active_sessions: number
      }>('/api/v1/auth/security-checkup', { token }),
    enabled: Boolean(token),
  })

  const dbConns = useQuery({
    queryKey: ['admin-db-conns', token],
    queryFn: () =>
      apiRequest<{ state: string; count: number }[]>('/api/v1/admin/db/connections-summary', {
        token,
      }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const slowEndpoints = useQuery({
    queryKey: ['admin-slow-endpoints', token],
    queryFn: () =>
      apiRequest<{
        budget_ms: number
        total_slow_requests: number
        recent: { method: string; path: string; status: number; elapsed_ms: number }[]
      }>('/api/v1/admin/infra/slow-endpoints', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const cacheEfficiency = useQuery({
    queryKey: ['admin-db-cache-efficiency', token],
    queryFn: () =>
      apiRequest<{
        table_cache_hit_pct: number
        index_cache_hit_pct: number
        top_seq_scan_tables: { table_name: string; seq_scan: number; idx_scan: number }[]
      }>('/api/v1/admin/db/cache-efficiency', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const repeatBuyers = useQuery({
    queryKey: ['admin-repeat-buyers', token],
    queryFn: () =>
      apiRequest<{
        total_buyers: number
        repeat_buyers: number
        repeat_buyer_rate_pct: number
        repeat_revenue_share_pct: number
        avg_days_between_orders: number
      }>('/api/v1/admin/analytics/repeat-buyers', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const routeStats = useQuery({
    queryKey: ['admin-route-stats', token],
    queryFn: () =>
      apiRequest<
        { route: string; requests: number; errors_4xx: number; errors_5xx: number; avg_ms: number }[]
      >('/api/v1/admin/infra/route-stats', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const idleTx = useQuery({
    queryKey: ['admin-db-idle-tx', token],
    queryFn: () =>
      apiRequest<{
        idle_in_tx_count: number
        long_idle_over_5s_count: number
        max_idle_secs: number
      }>('/api/v1/admin/db/idle-transactions', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const outboxHealth = useQuery({
    queryKey: ['admin-outbox-health', token],
    queryFn: () =>
      apiRequest<{
        pending_count: number
        failed_count: number
        published_last_hour: number
        oldest_pending_age_secs: number
      }>('/api/v1/admin/infra/outbox-health', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const walStats = useQuery({
    queryKey: ['admin-db-wal-stats', token],
    queryFn: () =>
      apiRequest<{
        current_wal_lsn: string
        buffers_clean: number
        buffers_alloc: number
      }>('/api/v1/admin/db/wal-stats', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const configSummary = useQuery({
    queryKey: ['admin-config-summary', token],
    queryFn: () =>
      apiRequest<{
        app_env: string
        max_inflight_requests: number
        request_timeout_secs: number
        read_replica_configured: boolean
        redis_configured: boolean
        kafka_configured: boolean
      }>('/api/v1/admin/infra/config-summary', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const analyzeFreshness = useQuery({
    queryKey: ['admin-db-analyze-freshness', token],
    queryFn: () =>
      apiRequest<{ table_name: string; mod_since_analyze: number }[]>(
        '/api/v1/admin/db/analyze-freshness',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const aovTrend = useQuery({
    queryKey: ['admin-aov-trend', token],
    queryFn: () =>
      apiRequest<{ month: string; order_count: number; aov_cents: number }[]>(
        '/api/v1/admin/analytics/aov-trend',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const sloStatus = useQuery({
    queryKey: ['admin-slo-status', token],
    queryFn: () =>
      apiRequest<{
        target_availability_pct: number
        availability_pct: number
        error_budget_remaining_pct: number
        slo_breached: boolean
      }>('/api/v1/admin/infra/slo-status', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const lockSummary = useQuery({
    queryKey: ['admin-db-lock-summary', token],
    queryFn: () =>
      apiRequest<{ mode: string; granted: boolean; count: number }[]>(
        '/api/v1/admin/db/lock-summary',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const latencyPct = useQuery({
    queryKey: ['admin-latency-percentiles', token],
    queryFn: () =>
      apiRequest<{ sample_count: number; p50_ms: number; p95_ms: number; p99_ms: number }>(
        '/api/v1/admin/infra/latency-percentiles',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const dbTxStats = useQuery({
    queryKey: ['admin-db-tx-stats', token],
    queryFn: () =>
      apiRequest<{
        xact_commit: number
        xact_rollback: number
        rollback_ratio_pct: number
        deadlocks: number
      }>('/api/v1/admin/db/tx-stats', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const accountHygiene = useQuery({
    queryKey: ['admin-account-hygiene', token],
    queryFn: () =>
      apiRequest<{
        total_users: number
        unverified_accounts: number
        totp_adoption_pct: number
      }>('/api/v1/admin/security/account-hygiene', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const poolHealth = useQuery({
    queryKey: ['admin-pool-health', token],
    queryFn: () =>
      apiRequest<{
        pool_size: number
        pool_active: number
        pool_utilization_pct: number
      }>('/api/v1/admin/infra/pool-health', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const indexCoverage = useQuery({
    queryKey: ['admin-db-index-coverage', token],
    queryFn: () =>
      apiRequest<{ table_name: string; index_usage_pct: number }[]>(
        '/api/v1/admin/db/index-coverage',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const securityIncidents = useQuery({
    queryKey: ['admin-security-incidents', token],
    queryFn: () =>
      apiRequest<{ suspended_users_count: number; recent_security_events_count: number }>(
        '/api/v1/admin/security/incidents',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const errorRoutes = useQuery({
    queryKey: ['admin-error-routes', token],
    queryFn: () =>
      apiRequest<{ route: string; errors_4xx: number; errors_5xx: number; error_rate_pct: number }[]>(
        '/api/v1/admin/infra/error-routes',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const dbStorage = useQuery({
    queryKey: ['admin-db-storage-summary', token],
    queryFn: () =>
      apiRequest<{
        total_db_mb: number
        tables_mb: number
        indexes_mb: number
        index_to_table_pct: number
      }>('/api/v1/admin/db/storage-summary', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const webhooksAudit = useQuery({
    queryKey: ['admin-webhooks-audit', token],
    queryFn: () =>
      apiRequest<{ total_webhooks: number; non_https_webhooks: number }>(
        '/api/v1/admin/security/webhooks-audit',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const appCacheEff = useQuery({
    queryKey: ['admin-app-cache-eff', token],
    queryFn: () =>
      apiRequest<{ hit_rate_pct: number; cache_coalesced: number }>(
        '/api/v1/admin/infra/cache-efficiency',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const bloatCandidates = useQuery({
    queryKey: ['admin-db-bloat', token],
    queryFn: () =>
      apiRequest<{ table_name: string; dead_ratio_pct: number }[]>(
        '/api/v1/admin/db/top-bloat-candidates',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const refreshSummary = useQuery({
    queryKey: ['admin-refresh-tokens-summary', token],
    queryFn: () =>
      apiRequest<{ active_tokens: number; revoked_tokens: number }>(
        '/api/v1/admin/security/refresh-tokens-summary',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const healthDigest = useQuery({
    queryKey: ['admin-health-digest', token],
    queryFn: () =>
      apiRequest<{ status: string; availability_pct: number; outbox_pending: number }>(
        '/api/v1/admin/infra/health-digest',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const migHistory = useQuery({
    queryKey: ['admin-db-mig-history', token],
    queryFn: () =>
      apiRequest<{ version: number; description: string; execution_time_ms: number }[]>(
        '/api/v1/admin/db/migration-history',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const roleDist = useQuery({
    queryKey: ['admin-role-dist', token],
    queryFn: () =>
      apiRequest<{ roles: { role: string; count: number }[]; role_changes_30d: number }>(
        '/api/v1/admin/security/role-distribution',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const autovacuumPressure = useQuery({
    queryKey: ['admin-db-autovacuum-pressure', token],
    queryFn: () =>
      apiRequest<
        {
          table_name: string
          n_live_tup: number
          n_dead_tup: number
          dead_tuple_pct: number
          autovacuum_count: number
        }[]
      >('/api/v1/admin/infra/db-autovacuum-pressure', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const seqScanAudit = useQuery({
    queryKey: ['admin-db-seq-scan-audit', token],
    queryFn: () =>
      apiRequest<
        {
          table_name: string
          seq_scan: number
          idx_scan: number
          seq_scan_pct: number
          seq_tup_read: number
        }[]
      >('/api/v1/admin/infra/db-seq-scan-audit', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const resetRouteStats = useMutation({
    mutationFn: () =>
      apiRequest<{ cleared_routes: number }>('/api/v1/admin/infra/reset-route-stats', {
        method: 'POST',
        token,
      }),
    onSuccess: (res) => {
      notifyToast({ title: 'Route Stats Reset', subtitle: `Cleared ${res.cleared_routes} route(s)` })
      void queryClient.invalidateQueries({ queryKey: ['admin-route-stats'] })
    },
  })

  const resetCircuitBreaker = useMutation({
    mutationFn: (name: 'kafka' | 'storage' | 'mailer') =>
      apiRequest(`/api/v1/admin/infra/circuit-breakers/${name}/reset`, {
        method: 'POST',
        token,
      }),
    onSuccess: (_d, name) => {
      notifyToast({ title: `Circuit Breaker Reset (${name})`, subtitle: 'Forced to closed state' })
      void queryClient.invalidateQueries({ queryKey: ['metrics'] })
    },
  })

  const [profileName, setProfileName] = useState('')
  const [profileBio, setProfileBio] = useState('')
  const updateProfile = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/auth/me/profile', {
        method: 'PATCH',
        token,
        body: JSON.stringify({
          display_name: profileName.trim() || undefined,
          bio: profileBio.trim() || undefined,
        }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Profile Updated' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Profile Update Failed', subtitle: e.message, tone: 'error' }),
  })

  const recordConsent = useMutation({
    mutationFn: (granted: boolean) =>
      apiRequest('/api/v1/auth/me/consents', {
        method: 'POST',
        token,
        body: JSON.stringify({
          consent_type: 'marketing_email',
          policy_version: 'v1.0',
          granted,
        }),
      }),
    onSuccess: (_d, granted) => {
      notifyToast({
        title: 'PDPA Consent Recorded',
        subtitle: granted ? 'Marketing email opted-in' : 'Marketing email opted-out',
        tone: 'info',
      })
    },
  })

  const maintenance = useQuery({
    queryKey: ['system-maintenance'],
    queryFn: () => apiRequest<{ enabled: boolean }>('/api/v1/admin/system/maintenance'),
  })

  const toggleMaintenance = useMutation({
    mutationFn: (enabled: boolean) =>
      apiRequest<{ enabled: boolean }>('/api/v1/admin/system/maintenance', {
        method: 'POST',
        token,
        body: JSON.stringify({ enabled }),
      }),
    onSuccess: (res) => {
      notifyToast({
        title: res.enabled ? 'Maintenance Mode ENABLED' : 'Maintenance Mode DISABLED',
        tone: res.enabled ? 'info' : 'success',
      })
      void queryClient.invalidateQueries({ queryKey: ['system-maintenance'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Maintenance Toggle Failed', subtitle: e.message, tone: 'error' }),
  })

  const notifPrefs = useQuery({
    queryKey: ['notification-prefs', token],
    queryFn: () =>
      apiRequest<{
        order_updates: boolean
        price_drops: boolean
        back_in_stock: boolean
        promotions: boolean
      }>('/api/v1/notifications/preferences', { token }),
    enabled: Boolean(token),
  })

  const updateNotifPrefs = useMutation({
    mutationFn: (prefs: {
      order_updates: boolean
      price_drops: boolean
      back_in_stock: boolean
      promotions: boolean
    }) =>
      apiRequest('/api/v1/notifications/preferences', {
        method: 'PUT',
        token,
        body: JSON.stringify(prefs),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Notification Preferences Saved' })
      void queryClient.invalidateQueries({ queryKey: ['notification-prefs'] })
    },
  })

  const featureFlags = useQuery({
    queryKey: ['admin-feature-flags'],
    queryFn: () =>
      apiRequest<{ key: string; enabled: boolean; description: string }[]>(
        '/api/v1/admin/feature-flags',
      ),
  })

  const toggleFeatureFlag = useMutation({
    mutationFn: ({ key, enabled }: { key: string; enabled: boolean }) =>
      apiRequest(`/api/v1/admin/feature-flags/${key}`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ enabled }),
      }),
    onSuccess: (_d, vars) => {
      notifyToast({
        title: `Flag ${vars.key}`,
        subtitle: vars.enabled ? 'Enabled' : 'Disabled',
        tone: 'info',
      })
      void queryClient.invalidateQueries({ queryKey: ['admin-feature-flags'] })
    },
  })

  const [curPw, setCurPw] = useState('')
  const [newPw, setNewPw] = useState('')
  const changePassword = useMutation({
    mutationFn: () =>
      apiRequest<{ revoked_sessions: number }>('/api/v1/auth/change-password', {
        method: 'POST',
        token,
        body: JSON.stringify({ current_password: curPw, new_password: newPw }),
      }),
    onSuccess: (res) => {
      setCurPw('')
      setNewPw('')
      notifyToast({
        title: 'Password Updated',
        subtitle: `Revoked ${res.revoked_sessions} old refresh sessions`,
      })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Password Change Failed', subtitle: e.message, tone: 'error' }),
  })

  const tickets = useQuery({
    queryKey: ['support-tickets', token],
    queryFn: () =>
      apiRequest<{ id: string; subject: string; category: string; status: string; created_at: string }[]>(
        '/api/v1/tickets',
        { token },
      ),
    enabled: Boolean(token),
  })

  const [ticketSubj, setTicketSubj] = useState('')
  const [ticketBody, setTicketBody] = useState('')
  const createTicket = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/tickets', {
        method: 'POST',
        token,
        body: JSON.stringify({ subject: ticketSubj, category: 'general', message: ticketBody }),
      }),
    onSuccess: () => {
      setTicketSubj('')
      setTicketBody('')
      notifyToast({ title: 'Support Ticket Opened' })
      void queryClient.invalidateQueries({ queryKey: ['support-tickets'] })
    },
  })

  const loginHistory = useQuery({
    queryKey: ['auth-login-history', token],
    queryFn: () =>
      apiRequest<{ id: string; ip_address: string; outcome: string; created_at: string }[]>(
        '/api/v1/auth/login-history',
        { token },
      ),
    enabled: Boolean(token),
  })

  const [taxEntity, setTaxEntity] = useState('')
  const [taxId, setTaxId] = useState('')
  const [taxAddr, setTaxAddr] = useState('')
  const saveTaxProfile = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/auth/me/tax-profile', {
        method: 'PUT',
        token,
        body: JSON.stringify({
          entity_name: taxEntity,
          tax_id: taxId,
          branch_code: '00000',
          billing_address: taxAddr,
        }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Tax Invoice Profile Saved' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Tax Profile Error', subtitle: e.message, tone: 'error' }),
  })

  const invalidateCache = useMutation({
    mutationFn: (prefix: string) =>
      apiRequest<{ prefix: string; invalidated: boolean }>('/api/v1/admin/cache/invalidate', {
        method: 'POST',
        token,
        body: JSON.stringify({ prefix }),
      }),
    onSuccess: (res) => {
      notifyToast({
        title: `Cache Flushed (${res.prefix})`,
        subtitle: res.invalidated ? 'Redis prefix cleared' : 'Redis not connected',
        tone: 'info',
      })
    },
  })

  const revokeSession = useMutation({
    mutationFn: (id: string) =>
      apiRequest<void>(`/api/v1/auth/sessions/${id}`, { method: 'DELETE', token }),
    onSuccess: () => {
      notifyToast({ title: 'Session Revoked', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: ['auth-sessions'] })
    },
  })

  const logoutAllDevices = useMutation({
    mutationFn: () =>
      apiRequest<{ revoked_count: number }>('/api/v1/auth/logout-all', {
        method: 'POST',
        token,
      }),
    onSuccess: (res) => {
      notifyToast({
        title: 'Logged Out All Devices',
        subtitle: `Revoked ${res.revoked_count} active refresh sessions`,
        tone: 'info',
      })
      void queryClient.invalidateQueries({ queryKey: ['auth-sessions'] })
    },
  })

  const bulkReplayDlq = useMutation({
    mutationFn: () =>
      apiRequest<{ replayed_count: number }>('/api/v1/admin/outbox/replay', {
        method: 'POST',
        token,
        body: JSON.stringify({}),
      }),
    onSuccess: (res) => {
      notifyToast({
        title: 'DLQ Replayed',
        subtitle: `Re-queued ${res.replayed_count} dead-letter events`,
      })
      void queryClient.invalidateQueries({ queryKey: ['admin-outbox-dlq'] })
      void queryClient.invalidateQueries({ queryKey: ['outbox'] })
    },
  })

  const markAllRead = useMutation({
    mutationFn: () =>
      apiRequest<void>('/api/v1/notifications/read-all', {
        method: 'POST',
        token,
      }),
    onSuccess: () => {
      notifyToast({ title: 'Inbox Cleared', subtitle: 'All notifications marked read', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: ['notifications'] })
    },
  })

  const replayOutbox = useMutation({
    mutationFn: (id: string) =>
      apiRequest<OutboxEventDto>(`/api/v1/admin/outbox/${id}/retry`, {
        method: 'POST',
        token,
      }),
    onSuccess: () => {
      notifyToast({ title: 'Outbox Replayed', subtitle: 'Event queued for Kafka redelivery' })
      void queryClient.invalidateQueries({ queryKey: ['outbox'] })
    },
  })

  const services = [
    { name: 'PostgreSQL 18', status: health?.database ?? 'unknown' },
    { name: 'Redis 7 Cache', status: health?.redis ?? 'unknown' },
    { name: 'Apache Kafka (KRaft)', status: health?.kafka ?? 'unknown' },
    { name: 'SeaweedFS S3', status: health?.storage ?? 'unknown' },
  ]

  return (
    <div className="space-y-6">
      <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
        <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
          <h3 className="flex items-center gap-2 text-base font-semibold">
            <Cpu className="h-4 w-4 text-emerald-400" />
            Modular Monolith Infrastructure Health
          </h3>
          <div className="flex flex-wrap gap-2">
            <a
              href="http://localhost:3005/d/rust-axum-marketplace-red"
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-700/60 bg-emerald-500/10 px-3 py-1 text-xs font-medium text-emerald-300 hover:bg-emerald-500/20"
            >
              <Cpu className="h-3.5 w-3.5" />
              Grafana RED + Logs (:3005)
            </a>
            <a
              href="http://localhost:8035"
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 px-3 py-1 text-xs text-sky-300 hover:bg-slate-800"
            >
              <Mail className="h-3.5 w-3.5" />
              Open Mailpit Inbox (:8035)
            </a>
          </div>
        </div>

        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
          {services.map((svc) => (
            <div
              key={svc.name}
              className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-4 py-3 text-xs"
            >
              <span className="font-medium text-slate-200">{svc.name}</span>
              <span
                className={`rounded-full px-2 py-0.5 font-semibold uppercase ${
                  svc.status === 'up'
                    ? 'bg-emerald-500/15 text-emerald-300'
                    : 'bg-amber-500/15 text-amber-300'
                }`}
              >
                {svc.status}
              </span>
            </div>
          ))}
        </div>

        {metrics.data && (
          <div className="mt-4 space-y-3">
            <div className="grid gap-2.5 sm:grid-cols-2 lg:grid-cols-4 text-xs">
              <div className="rounded-lg border border-slate-800 bg-slate-950/60 p-3">
                <p className="text-[11px] text-slate-400">PostgreSQL Pool</p>
                <p className="font-mono font-semibold text-emerald-300">
                  Active {Math.max(0, (metrics.data.db_pool_size ?? 0) - (metrics.data.db_pool_idle ?? 0))} / Size {metrics.data.db_pool_size ?? 0} (Idle {metrics.data.db_pool_idle ?? 0})
                </p>
              </div>
              <div className="rounded-lg border border-slate-800 bg-slate-950/60 p-3">
                <p className="text-[11px] text-slate-400">Circuit Breakers</p>
                <p className="font-mono text-[11px] text-sky-300">
                  Kafka:{metrics.data.kafka_circuit ?? 'closed'} · S3:{metrics.data.storage_circuit ?? 'closed'} · Mail:{metrics.data.mailer_circuit ?? 'closed'}
                </p>
              </div>
              <div className="rounded-lg border border-slate-800 bg-slate-950/60 p-3">
                <p className="text-[11px] text-slate-400">Cache &amp; Singleflight</p>
                <p className="font-mono font-semibold text-violet-300">
                  Hits {metrics.data.cache_hits ?? 0} · Miss {metrics.data.cache_misses ?? 0} · Coalesced {metrics.data.cache_coalesced ?? 0}
                </p>
              </div>
              <div className="rounded-lg border border-slate-800 bg-slate-950/60 p-3">
                <p className="text-[11px] text-slate-400">Resilience Guards</p>
                <p className="font-mono font-semibold text-amber-300">
                  LoadShed {metrics.data.load_shed_total ?? 0} · Timeouts {metrics.data.timeouts_total ?? 0} · DLQ {metrics.data.outbox_dead_letter ?? 0}
                </p>
              </div>
            </div>
            <div className="flex flex-wrap gap-6 text-xs text-slate-400">
              <span>Uptime: {metrics.data.uptime_seconds}s</span>
              <span>HTTP Requests: {metrics.data.total_requests}</span>
              <span>Kafka Outbox Published: {metrics.data.outbox_published}</span>
              <span>Outbox Pending: {metrics.data.outbox_pending}</span>
              {dbStatus.data && (
                <span className="font-mono text-emerald-300">
                  DB: {dbStatus.data.applied_migrations} migrations (v{dbStatus.data.latest_migration_version}) ·{' '}
                  {dbStatus.data.database_size_mb} MB · {dbStatus.data.active_connections} conn
                </span>
              )}
              {dbIndexHealth.data && (
                <span className="font-mono text-sky-300">
                  PG Cache Hit: {dbIndexHealth.data.cache_hit_ratio_pct}% · Unused idx:{' '}
                  {dbIndexHealth.data.unused_indexes.length}
                </span>
              )}
              {depsHealth.data && (
                <span className="font-mono text-violet-300">
                  PG Ping: {depsHealth.data.postgres_latency_ms}ms
                </span>
              )}
              {securitySummary.data && (
                <span className="font-mono text-rose-300">
                  Sec: {securitySummary.data.blocked_ips_count} IP bans ·{' '}
                  {securitySummary.data.failed_logins_24h} failed logins (24h)
                </span>
              )}
              {runtimeInfo.data && (
                <span className="font-mono text-slate-300">
                  v{runtimeInfo.data.crate_version} ({runtimeInfo.data.app_env}) · 5xx:{' '}
                  {runtimeInfo.data.error_rate_5xx_pct}%
                </span>
              )}
              {tableSizes.data && tableSizes.data.length > 0 && (
                <span className="font-mono text-amber-300">
                  Top Table: {tableSizes.data[0].table_name} ({tableSizes.data[0].total_size_kb}{' '}
                  KB)
                </span>
              )}
              {trafficSummary.data && (
                <span className="font-mono text-sky-300">
                  Avg Latency: {trafficSummary.data.avg_latency_ms}ms · Slow:{' '}
                  {trafficSummary.data.slow_queries_total}
                </span>
              )}
              {apiKeysAudit.data && (
                <span className="font-mono text-emerald-300">
                  API Keys: {apiKeysAudit.data.active_keys} active · {apiKeysAudit.data.stale_30d_keys}{' '}
                  stale
                </span>
              )}
              {activeDbQueries.data && (
                <span className="font-mono text-sky-300">
                  DB Active: {activeDbQueries.data.active_queries} · Locks:{' '}
                  {activeDbQueries.data.waiting_locks}
                </span>
              )}
              {securityCheckup.data && (
                <span className="font-mono text-emerald-300">
                  Account Security: {securityCheckup.data.score}/100
                </span>
              )}
              {dbConns.data && dbConns.data.length > 0 && (
                <span className="font-mono text-slate-300">
                  PG Conns: {dbConns.data.map((c) => `${c.state}:${c.count}`).join(' · ')}
                </span>
              )}
              {cacheEfficiency.data && (
                <span className="font-mono text-emerald-300">
                  PG Buffer Hit: {cacheEfficiency.data.table_cache_hit_pct}% tbl /{' '}
                  {cacheEfficiency.data.index_cache_hit_pct}% idx
                </span>
              )}
              {slowEndpoints.data && (
                <span className="font-mono text-amber-300">
                  Slow (&gt;{slowEndpoints.data.budget_ms}ms):{' '}
                  {slowEndpoints.data.total_slow_requests} ({slowEndpoints.data.recent.length} recent)
                </span>
              )}
              {repeatBuyers.data && (
                <span className="font-mono text-violet-300">
                  Repeat Buyers: {repeatBuyers.data.repeat_buyer_rate_pct}% ({repeatBuyers.data.repeat_buyers}/
                  {repeatBuyers.data.total_buyers}) · Rev Share:{' '}
                  {repeatBuyers.data.repeat_revenue_share_pct}%
                </span>
              )}
              {idleTx.data && (
                <span className="font-mono text-amber-300">
                  Idle-in-Tx: {idleTx.data.idle_in_tx_count} (&gt;5s:{' '}
                  {idleTx.data.long_idle_over_5s_count}, max {idleTx.data.max_idle_secs}s)
                </span>
              )}
              {routeStats.data && routeStats.data.length > 0 && (
                <span className="font-mono text-sky-300">
                  Top Route: {routeStats.data[0].route} ({routeStats.data[0].requests} req,{' '}
                  {routeStats.data[0].avg_ms}ms)
                </span>
              )}
              {outboxHealth.data && (
                <span className="font-mono text-emerald-300">
                  Outbox: {outboxHealth.data.pending_count} pend (oldest{' '}
                  {outboxHealth.data.oldest_pending_age_secs}s) ·{' '}
                  {outboxHealth.data.published_last_hour}/hr pub
                </span>
              )}
              {walStats.data && (
                <span className="font-mono text-slate-300">
                  WAL LSN: {walStats.data.current_wal_lsn} · BufAlloc: {walStats.data.buffers_alloc}
                </span>
              )}
              {configSummary.data && (
                <span className="font-mono text-sky-300">
                  Cfg: {configSummary.data.max_inflight_requests} inflight ·{' '}
                  {configSummary.data.request_timeout_secs}s timeout · Redis:
                  {configSummary.data.redis_configured ? 'on' : 'off'} · Kafka:
                  {configSummary.data.kafka_configured ? 'on' : 'off'}
                </span>
              )}
              {analyzeFreshness.data && analyzeFreshness.data.length > 0 && (
                <span className="font-mono text-amber-300">
                  Most Modified Table: {analyzeFreshness.data[0].table_name} (
                  {analyzeFreshness.data[0].mod_since_analyze} mods)
                </span>
              )}
              {aovTrend.data && aovTrend.data.length > 0 && (
                <span className="font-mono text-emerald-300">
                  Latest AOV ({aovTrend.data[0].month}):{' '}
                  {(aovTrend.data[0].aov_cents / 100).toLocaleString()} THB
                </span>
              )}
              {sloStatus.data && (
                <span
                  className={`font-mono ${
                    sloStatus.data.slo_breached ? 'text-rose-400' : 'text-emerald-300'
                  }`}
                >
                  SLO {sloStatus.data.target_availability_pct}%: {sloStatus.data.availability_pct}%
                  (Budget {sloStatus.data.error_budget_remaining_pct}%)
                </span>
              )}
              {lockSummary.data && lockSummary.data.length > 0 && (
                <span className="font-mono text-slate-300">
                  PG Locks: {lockSummary.data.reduce((s, l) => s + l.count, 0)} (waiting:{' '}
                  {lockSummary.data.filter((l) => !l.granted).reduce((s, l) => s + l.count, 0)})
                </span>
              )}
              {latencyPct.data && (
                <span className="font-mono text-sky-300">
                  Latency p50/p95/p99: ≤{latencyPct.data.p50_ms}/{latencyPct.data.p95_ms}/
                  {latencyPct.data.p99_ms}ms
                </span>
              )}
              {dbTxStats.data && (
                <span className="font-mono text-amber-300">
                  PG Tx Rollback: {dbTxStats.data.rollback_ratio_pct}% · Deadlocks:{' '}
                  {dbTxStats.data.deadlocks}
                </span>
              )}
              {accountHygiene.data && (
                <span className="font-mono text-emerald-300">
                  2FA Adoption: {accountHygiene.data.totp_adoption_pct}% · Unverified:{' '}
                  {accountHygiene.data.unverified_accounts}
                </span>
              )}
              {poolHealth.data && (
                <span className="font-mono text-sky-300">
                  DB Pool: {poolHealth.data.pool_active}/{poolHealth.data.pool_size} (
                  {poolHealth.data.pool_utilization_pct}%)
                </span>
              )}
              {indexCoverage.data && indexCoverage.data.length > 0 && (
                <span className="font-mono text-amber-300">
                  Lowest Idx Cov: {indexCoverage.data[0].table_name} (
                  {indexCoverage.data[0].index_usage_pct}%)
                </span>
              )}
              {securityIncidents.data && (
                <span className="font-mono text-rose-300">
                  SecOps: {securityIncidents.data.suspended_users_count} suspended ·{' '}
                  {securityIncidents.data.recent_security_events_count} recent events
                </span>
              )}
              {dbStorage.data && (
                <span className="font-mono text-slate-300">
                  DB Disk: {dbStorage.data.total_db_mb}MB (Tbl {dbStorage.data.tables_mb} / Idx{' '}
                  {dbStorage.data.indexes_mb}MB)
                </span>
              )}
              {errorRoutes.data && errorRoutes.data.length > 0 && (
                <span className="font-mono text-rose-300">
                  Top Err Route: {errorRoutes.data[0].route} ({errorRoutes.data[0].error_rate_pct}%)
                </span>
              )}
              {webhooksAudit.data && (
                <span className="font-mono text-amber-300">
                  Webhooks: {webhooksAudit.data.total_webhooks} (non-TLS:{' '}
                  {webhooksAudit.data.non_https_webhooks})
                </span>
              )}
              {appCacheEff.data && (
                <span className="font-mono text-emerald-300">
                  App Cache Hit: {appCacheEff.data.hit_rate_pct}% (coalesced:{' '}
                  {appCacheEff.data.cache_coalesced})
                </span>
              )}
              {bloatCandidates.data && bloatCandidates.data.length > 0 && (
                <span className="font-mono text-amber-300">
                  Top Dead Ratio: {bloatCandidates.data[0].table_name} (
                  {bloatCandidates.data[0].dead_ratio_pct}%)
                </span>
              )}
              {refreshSummary.data && (
                <span className="font-mono text-sky-300">
                  Tokens: {refreshSummary.data.active_tokens} active ·{' '}
                  {refreshSummary.data.revoked_tokens} revoked
                </span>
              )}
              {healthDigest.data && (
                <span className="font-mono text-emerald-300">
                  SRE Digest: {healthDigest.data.status.toUpperCase()} ({healthDigest.data.availability_pct}%)
                </span>
              )}
              {migHistory.data && migHistory.data.length > 0 && (
                <span className="font-mono text-slate-300">
                  Latest Migration: v{migHistory.data[0].version} ({migHistory.data[0].execution_time_ms}ms)
                </span>
              )}
              {roleDist.data && (
                <span className="font-mono text-violet-300">
                  Roles: {roleDist.data.roles.map((r) => `${r.role}:${r.count}`).join(' / ')}
                </span>
              )}
              {autovacuumPressure.data && autovacuumPressure.data.length > 0 && (
                <span className="font-mono text-amber-300">
                  Autovacuum Top: {autovacuumPressure.data[0].table_name} (dead{' '}
                  {autovacuumPressure.data[0].n_dead_tup} / {autovacuumPressure.data[0].dead_tuple_pct}
                  %)
                </span>
              )}
              {seqScanAudit.data && seqScanAudit.data.length > 0 && (
                <span className="font-mono text-sky-300">
                  Seq-Scan Top: {seqScanAudit.data[0].table_name} ({seqScanAudit.data[0].seq_scan}{' '}
                  scans / {seqScanAudit.data[0].seq_scan_pct}%)
                </span>
              )}
              {isSellerOrAdmin && (
                <button
                  type="button"
                  onClick={() => resetRouteStats.mutate()}
                  className="rounded border border-slate-700 px-1.5 py-0.5 font-mono text-[10px] text-amber-300 hover:bg-slate-800"
                >
                  Reset Route Stats
                </button>
              )}
              {isSellerOrAdmin && (
                <span className="inline-flex items-center gap-1">
                  {(['kafka', 'storage', 'mailer'] as const).map((cb) => (
                    <button
                      key={cb}
                      type="button"
                      onClick={() => resetCircuitBreaker.mutate(cb)}
                      className="rounded border border-slate-700 px-1.5 py-0.5 font-mono text-[10px] text-sky-300 hover:bg-slate-800"
                    >
                      Reset {cb}
                    </button>
                  ))}
                </span>
              )}
              {token && (
                <button
                  type="button"
                  onClick={() => recordConsent.mutate(true)}
                  className="rounded border border-slate-700 px-2 py-0.5 text-[11px] text-emerald-300 hover:bg-slate-800"
                >
                  Record PDPA Consent
                </button>
              )}
              {isSellerOrAdmin && maintenance.data && (
                <button
                  type="button"
                  disabled={toggleMaintenance.isPending}
                  onClick={() => toggleMaintenance.mutate(!maintenance.data.enabled)}
                  className={`rounded px-2 py-0.5 text-[11px] font-semibold ${
                    maintenance.data.enabled
                      ? 'bg-rose-500/20 text-rose-300'
                      : 'bg-slate-800 text-slate-300 hover:bg-slate-700'
                  }`}
                >
                  Maintenance: {maintenance.data.enabled ? 'ON' : 'OFF'}
                </button>
              )}
            </div>
          </div>
        )}
      </section>

      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <div className="mb-3 flex items-center justify-between">
            <h3 className="flex items-center gap-2 text-sm font-semibold">
              <Bell className="h-4 w-4 text-amber-400" />
              Notification Inbox ({notifications.data?.length ?? 0})
            </h3>
            {token && (
              <button
                type="button"
                onClick={() => markAllRead.mutate()}
                className="inline-flex items-center gap-1 text-xs text-sky-400 hover:underline"
              >
                <CheckCheck className="h-3.5 w-3.5" />
                Mark all read
              </button>
            )}
          </div>

          {!token ? (
            <p className="text-xs text-slate-400">
              Sign in to view notifications triggered by Kafka/Outbox events.
            </p>
          ) : notifications.isLoading ? (
            <CardListSkeleton rows={3} />
          ) : notifications.data?.length === 0 ? (
            <p className="text-xs text-slate-400">No notifications yet.</p>
          ) : (
            <ul className="space-y-2 text-xs">
              {notifications.data?.map((n) => (
                <li
                  key={n.id}
                  className={`rounded-lg border p-3 ${
                    n.is_read
                      ? 'border-slate-800 bg-slate-950/40 text-slate-400'
                      : 'border-amber-500/40 bg-amber-500/10 text-slate-100'
                  }`}
                >
                  <p className="font-semibold">{n.title}</p>
                  <p className="mt-0.5 text-slate-300">{n.body}</p>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <h3 className="mb-3 flex items-center gap-2 text-sm font-semibold">
            <Radio className="h-4 w-4 text-violet-400" />
            Transactional Outbox → Kafka Stream
          </h3>
          {!isSellerOrAdmin ? (
            <p className="text-xs text-slate-400">
              Sign in as Seller or Admin to inspect live Outbox → Kafka events.
            </p>
          ) : outbox.isLoading ? (
            <CardListSkeleton rows={3} />
          ) : (
            <ul className="space-y-2 text-xs">
              {outbox.data?.map((ev) => (
                <li
                  key={ev.id}
                  className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
                >
                  <div>
                    <p className="font-medium text-slate-200">{ev.event_type}</p>
                    <p className="font-mono text-[11px] text-slate-400">
                      topic: {ev.topic} · {ev.aggregate_type}:{ev.aggregate_id.slice(0, 8)}
                    </p>
                  </div>
                  <div className="flex items-center gap-2">
                    <span
                      className={`rounded px-2 py-0.5 uppercase ${
                        ev.status === 'published'
                          ? 'bg-emerald-500/15 text-emerald-300'
                          : 'bg-amber-500/15 text-amber-300'
                      }`}
                    >
                      {ev.status}
                    </span>
                    <button
                      type="button"
                      onClick={() => replayOutbox.mutate(ev.id)}
                      className="rounded border border-slate-700 px-2 py-0.5 text-[11px] text-sky-300 hover:bg-slate-800"
                    >
                      Replay
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>

      {/* Batch 16: Active Device Sessions & Outbox Dead-Letter Inspector */}
      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
          <div className="flex items-center justify-between gap-2">
            <h3 className="text-sm font-semibold text-slate-100">
              Active Login Sessions ({sessions.data?.length ?? 0})
            </h3>
            {token && (
              <button
                type="button"
                disabled={logoutAllDevices.isPending}
                onClick={() => logoutAllDevices.mutate()}
                className="rounded-lg border border-rose-700/60 bg-rose-500/10 px-2.5 py-1 text-[11px] font-semibold text-rose-300 hover:bg-rose-500/20"
              >
                Logout All Devices
              </button>
            )}
          </div>
          {!token ? (
            <p className="text-xs text-slate-400">Sign in to manage active refresh sessions.</p>
          ) : sessions.data?.length === 0 ? (
            <p className="text-xs text-slate-400">No active refresh sessions.</p>
          ) : (
            <ul className="space-y-1.5 text-xs">
              {sessions.data?.slice(0, 6).map((s) => (
                <li
                  key={s.id}
                  className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
                >
                  <span className="font-mono text-[11px] text-slate-300">
                    {s.id.slice(0, 8)} · exp {new Date(s.expires_at).toLocaleDateString()}
                  </span>
                  <button
                    type="button"
                    onClick={() => revokeSession.mutate(s.id)}
                    className="rounded bg-slate-800 px-2 py-0.5 text-[11px] text-rose-300 hover:bg-slate-700"
                  >
                    Revoke
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
          <div className="flex items-center justify-between gap-2">
            <h3 className="text-sm font-semibold text-slate-100">
              Admin Outbox Dead-Letter Queue ({deadLetters.data?.length ?? 0})
            </h3>
            {isSellerOrAdmin && (deadLetters.data?.length ?? 0) > 0 && (
              <button
                type="button"
                disabled={bulkReplayDlq.isPending}
                onClick={() => bulkReplayDlq.mutate()}
                className="rounded-lg bg-emerald-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950"
              >
                Replay All DLQ
              </button>
            )}
          </div>
          {!isSellerOrAdmin ? (
            <p className="text-xs text-slate-400">Admin role required to inspect DLQ.</p>
          ) : !deadLetters.data || deadLetters.data.length === 0 ? (
            <p className="text-xs text-emerald-400">Zero dead-letter events — pipeline healthy.</p>
          ) : (
            <ul className="space-y-1.5 text-xs">
              {deadLetters.data.slice(0, 6).map((d) => (
                <li
                  key={d.id}
                  className="rounded-lg border border-rose-900/50 bg-rose-950/20 px-3 py-2"
                >
                  <p className="font-mono text-rose-200">
                    {d.event_type} · {d.attempts} attempts
                  </p>
                  {d.last_error && (
                    <p className="truncate text-[11px] text-rose-300/80">{d.last_error}</p>
                  )}
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>

      {/* Batch 18: Notification Preferences, Change Password & Runtime Feature Flags */}
      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
          <h3 className="text-sm font-semibold text-slate-100">
            Notification Preferences &amp; Password Security
          </h3>
          {token && notifPrefs.data && (
            <div className="grid grid-cols-2 gap-2 text-xs">
              {(
                [
                  ['order_updates', 'Order Updates'],
                  ['price_drops', 'Price Drops'],
                  ['back_in_stock', 'Back in Stock'],
                  ['promotions', 'Promotions'],
                ] as const
              ).map(([field, label]) => (
                <label
                  key={field}
                  className="flex items-center gap-2 rounded-lg border border-slate-800 bg-slate-950/60 px-2.5 py-2 text-slate-200"
                >
                  <input
                    type="checkbox"
                    checked={notifPrefs.data[field]}
                    onChange={(e) =>
                      updateNotifPrefs.mutate({
                        ...notifPrefs.data,
                        [field]: e.target.checked,
                      })
                    }
                  />
                  {label}
                </label>
              ))}
            </div>
          )}
          {token && (
            <>
              <div className="flex flex-wrap gap-2 pt-2 border-t border-slate-800">
                <input
                  value={profileName}
                  onChange={(e) => setProfileName(e.target.value)}
                  placeholder="Display name..."
                  className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
                />
                <input
                  value={profileBio}
                  onChange={(e) => setProfileBio(e.target.value)}
                  placeholder="Short bio..."
                  className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
                />
                <button
                  type="button"
                  disabled={(!profileName.trim() && !profileBio.trim()) || updateProfile.isPending}
                  onClick={() => updateProfile.mutate()}
                  className="rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950 disabled:opacity-40"
                >
                  Save Profile
                </button>
              </div>
              <div className="flex flex-wrap gap-2 pt-2 border-t border-slate-800">
                <input
                  type="password"
                  value={curPw}
                  onChange={(e) => setCurPw(e.target.value)}
                  placeholder="Current password"
                  className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
                />
                <input
                  type="password"
                  value={newPw}
                  onChange={(e) => setNewPw(e.target.value)}
                  placeholder="New password (8+ chars)"
                  className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
                />
                <button
                  type="button"
                  disabled={!curPw || newPw.length < 8 || changePassword.isPending}
                  onClick={() => changePassword.mutate()}
                  className="rounded-lg bg-sky-500 px-3 py-1.5 text-xs font-semibold text-slate-950 disabled:opacity-40"
                >
                  Update Password
                </button>
              </div>
            </>
          )}
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-2.5">
          <h3 className="text-sm font-semibold text-slate-100">
            Runtime Feature Flags ({featureFlags.data?.length ?? 0})
          </h3>
          <ul className="space-y-1.5 text-xs">
            {featureFlags.data?.map((f) => (
              <li
                key={f.key}
                className="flex items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
              >
                <div className="min-w-0">
                  <p className="font-mono font-semibold text-slate-200">{f.key}</p>
                  <p className="truncate text-[11px] text-slate-400">{f.description}</p>
                </div>
                <button
                  type="button"
                  disabled={!isSellerOrAdmin || toggleFeatureFlag.isPending}
                  onClick={() => toggleFeatureFlag.mutate({ key: f.key, enabled: !f.enabled })}
                  className={`shrink-0 rounded px-2.5 py-1 text-[11px] font-semibold ${
                    f.enabled
                      ? 'bg-emerald-500/20 text-emerald-300'
                      : 'bg-slate-800 text-slate-400'
                  }`}
                >
                  {f.enabled ? 'ON' : 'OFF'}
                </button>
              </li>
            ))}
          </ul>
          {isSellerOrAdmin && (
            <div className="flex flex-wrap gap-1.5 pt-2 border-t border-slate-800">
              {['catalog:', 'shop:', 'facets:'].map((prefix) => (
                <button
                  key={prefix}
                  type="button"
                  onClick={() => invalidateCache.mutate(prefix)}
                  className="rounded border border-slate-700 bg-slate-950 px-2.5 py-1 font-mono text-[11px] text-amber-300 hover:bg-slate-800"
                >
                  Flush {prefix}
                </button>
              ))}
            </div>
          )}
        </section>
      </div>

      {/* Batch 19: Support Tickets, Tax Invoice Profile & Login Audit History */}
      {token && (
        <div className="grid gap-6 lg:grid-cols-2">
          <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
            <h3 className="text-sm font-semibold text-slate-100">
              Support Tickets ({tickets.data?.length ?? 0})
            </h3>
            <div className="space-y-2">
              <input
                value={ticketSubj}
                onChange={(e) => setTicketSubj(e.target.value)}
                placeholder="Ticket subject..."
                className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
              />
              <div className="flex gap-2">
                <input
                  value={ticketBody}
                  onChange={(e) => setTicketBody(e.target.value)}
                  placeholder="Describe your issue..."
                  className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
                />
                <button
                  type="button"
                  disabled={ticketSubj.trim().length < 3 || ticketBody.trim().length < 3 || createTicket.isPending}
                  onClick={() => createTicket.mutate()}
                  className="rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950 disabled:opacity-40"
                >
                  Open Ticket
                </button>
              </div>
            </div>
            <ul className="space-y-1.5 text-xs">
              {tickets.data?.slice(0, 5).map((t) => (
                <li
                  key={t.id}
                  className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-1.5"
                >
                  <span className="truncate text-slate-200">{t.subject}</span>
                  <span className="rounded bg-sky-500/15 px-2 py-0.5 text-[10px] uppercase text-sky-300">
                    {t.status}
                  </span>
                </li>
              ))}
            </ul>
          </section>

          <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
            <h3 className="text-sm font-semibold text-slate-100">
              Tax Invoice Profile &amp; Recent Login History
            </h3>
            <div className="grid grid-cols-2 gap-2 text-xs">
              <input
                value={taxEntity}
                onChange={(e) => setTaxEntity(e.target.value)}
                placeholder="Company / Full Name"
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5"
              />
              <input
                value={taxId}
                onChange={(e) => setTaxId(e.target.value)}
                placeholder="13-digit Tax ID"
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 font-mono"
              />
              <input
                value={taxAddr}
                onChange={(e) => setTaxAddr(e.target.value)}
                placeholder="Registered billing address"
                className="col-span-2 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5"
              />
              <button
                type="button"
                disabled={taxEntity.trim().length < 2 || taxId.trim().length < 10 || saveTaxProfile.isPending}
                onClick={() => saveTaxProfile.mutate()}
                className="col-span-2 rounded-lg bg-amber-500 px-3 py-1.5 font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Tax Profile
              </button>
            </div>
            {loginHistory.data && loginHistory.data.length > 0 && (
              <ul className="space-y-1 border-t border-slate-800 pt-2 text-[11px] font-mono">
                {loginHistory.data.slice(0, 4).map((h) => (
                  <li key={h.id} className="flex justify-between text-slate-400">
                    <span>
                      {h.ip_address} · {h.outcome}
                    </span>
                    <span>{new Date(h.created_at).toLocaleString()}</span>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </div>
      )}
    </div>
  )
}
