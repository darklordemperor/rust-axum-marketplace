import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Cpu } from 'lucide-react'

import { type HealthResponse, type MetricsResponse, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { SectionCard, StatBadge } from '../../shared/ui'

interface Props {
  token: string | null
  isSellerOrAdmin: boolean
  health?: HealthResponse
}

export function SreDbHealthPanel({ token, isSellerOrAdmin, health }: Props) {
  const queryClient = useQueryClient()

  const metrics = useQuery({
    queryKey: queryKeys.infra.metrics,
    queryFn: () => apiRequest<MetricsResponse>('/metrics'),
    refetchInterval: 5000,
  })

  const healthDigest = useQuery({
    queryKey: queryKeys.infra.healthDigest(token),
    queryFn: () =>
      apiRequest<{ status: string; availability_pct: number; outbox_pending: number }>(
        '/api/v1/admin/infra/health-digest',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const migHistory = useQuery({
    queryKey: queryKeys.infra.migHistory(token),
    queryFn: () =>
      apiRequest<{ version: number; description: string; execution_time_ms: number }[]>(
        '/api/v1/admin/db/migration-history',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const roleDist = useQuery({
    queryKey: queryKeys.infra.roleDist(token),
    queryFn: () =>
      apiRequest<{ roles: { role: string; count: number }[]; role_changes_30d: number }>(
        '/api/v1/admin/security/role-distribution',
        { token },
      ),
    enabled: Boolean(token) && isSellerOrAdmin,
    retry: false,
  })

  const autovacuumPressure = useQuery({
    queryKey: queryKeys.infra.autovacuumPressure(token),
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
    queryKey: queryKeys.infra.seqScanAudit(token),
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

  const resetCircuitBreaker = useMutation({
    mutationFn: (name: 'kafka' | 'storage' | 'mailer') =>
      apiRequest(`/api/v1/admin/infra/circuit-breakers/${name}/reset`, {
        method: 'POST',
        token,
      }),
    onSuccess: (_d, name) => {
      notifyToast({ title: `Circuit Breaker Reset (${name})`, subtitle: 'Forced to closed state' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.infra.metrics })
    },
  })

  const resetRouteStats = useMutation({
    mutationFn: () =>
      apiRequest<{ cleared_routes: number }>('/api/v1/admin/infra/reset-route-stats', {
        method: 'POST',
        token,
      }),
    onSuccess: (res) => {
      notifyToast({ title: 'Route Stats Reset', subtitle: `Cleared ${res.cleared_routes} route(s)` })
    },
  })

  const recordConsent = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/auth/me/consents', {
        method: 'POST',
        token,
        body: JSON.stringify({ consent_type: 'analytics', granted: true }),
      }),
    onSuccess: () => notifyToast({ title: 'PDPA Consent Recorded', tone: 'info' }),
  })

  return (
    <SectionCard
      title={
        <>
          <Cpu className="h-4 w-4 text-emerald-400" />
          Live Infrastructure, PostgreSQL 18 &amp; SRE Observability
        </>
      }
      className="space-y-3"
    >
      <div className="flex flex-wrap gap-2">
        {health && (
          <>
            <StatBadge tone={health.status === 'ok' ? 'emerald' : 'rose'}>
              API: {health.status.toUpperCase()}
            </StatBadge>
            <StatBadge tone={health.database === 'connected' ? 'emerald' : 'amber'}>
              PG18: {health.database}
            </StatBadge>
            <StatBadge tone={health.redis === 'connected' ? 'emerald' : 'amber'}>
              Redis: {health.redis}
            </StatBadge>
            <StatBadge tone={health.kafka === 'connected' ? 'emerald' : 'amber'}>
              Kafka: {health.kafka}
            </StatBadge>
          </>
        )}
        {metrics.data && (
          <StatBadge tone="sky">
            Requests: {metrics.data.total_requests} · Uptime {metrics.data.uptime_seconds}s
          </StatBadge>
        )}
      </div>

      <div className="flex flex-wrap items-center gap-2 text-xs">
        {healthDigest.data && (
          <StatBadge tone="emerald">
            SRE Digest: {healthDigest.data.status.toUpperCase()} ({healthDigest.data.availability_pct}
            %)
          </StatBadge>
        )}
        {migHistory.data && migHistory.data.length > 0 && (
          <StatBadge>
            Latest Migration: v{migHistory.data[0].version} ({migHistory.data[0].execution_time_ms}
            ms)
          </StatBadge>
        )}
        {roleDist.data && (
          <StatBadge tone="violet">
            Roles: {roleDist.data.roles.map((r) => `${r.role}:${r.count}`).join(' / ')}
          </StatBadge>
        )}
        {autovacuumPressure.data && autovacuumPressure.data.length > 0 && (
          <StatBadge tone="amber">
            Autovacuum Top: {autovacuumPressure.data[0].table_name} (dead{' '}
            {autovacuumPressure.data[0].n_dead_tup} / {autovacuumPressure.data[0].dead_tuple_pct}%)
          </StatBadge>
        )}
        {seqScanAudit.data && seqScanAudit.data.length > 0 && (
          <StatBadge tone="sky">
            Seq-Scan Top: {seqScanAudit.data[0].table_name} ({seqScanAudit.data[0].seq_scan} scans /{' '}
            {seqScanAudit.data[0].seq_scan_pct}%)
          </StatBadge>
        )}
      </div>

      <div className="flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2 text-[11px]">
        {isSellerOrAdmin && (
          <>
            <button
              type="button"
              onClick={() => resetRouteStats.mutate()}
              className="rounded border border-slate-700 px-2 py-0.5 font-mono text-amber-300 hover:bg-slate-800"
            >
              Reset Route Stats
            </button>
            {(['kafka', 'storage', 'mailer'] as const).map((cb) => (
              <button
                key={cb}
                type="button"
                onClick={() => resetCircuitBreaker.mutate(cb)}
                className="rounded border border-slate-700 px-2 py-0.5 font-mono text-sky-300 hover:bg-slate-800"
              >
                Reset {cb}
              </button>
            ))}
          </>
        )}
        {token && (
          <button
            type="button"
            onClick={() => recordConsent.mutate()}
            className="rounded border border-slate-700 px-2 py-0.5 text-emerald-300 hover:bg-slate-800"
          >
            Record PDPA Consent
          </button>
        )}
      </div>
    </SectionCard>
  )
}
