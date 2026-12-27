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
        </section>
      </div>
    </div>
  )
}
