import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Download, Flame, ShieldCheck, Wallet, Coins } from 'lucide-react'

import { apiRequest } from '../lib/api'
import { notifyToast } from '../lib/toast'
import { CardListSkeleton, WalletSkeleton } from './Skeleton'

interface FlashSaleDto {
  id: string
  product_id: string
  product_title: string
  original_price_cents: number
  sale_price_cents: number
  max_qty: number
  sold_qty: number
  ends_at: string
}

interface WalletResponse {
  balance_cents: number
  points: number
  ledger: {
    id: string
    delta_cents: number
    delta_points: number
    reason: string
    created_at: string
  }[]
}

interface SettlementDto {
  id: string
  shop_name: string
  order_id: string
  kind?: string
  gross_cents: number
  platform_fee_cents: number
  net_payout_cents: number
  status: string
  payout_reference?: string | null
}

interface AdminShopDto {
  id: string
  name: string
  slug: string
  status: string
}

interface AuditLogDto {
  id: string
  actor_role: string
  action: string
  resource_type: string
  resource_id: string | null
  metadata: Record<string, unknown>
  created_at: string
}

interface Props {
  token: string | null
  role?: 'buyer' | 'seller' | 'admin'
}

export function CommerceHubView({ token, role }: Props) {
  const queryClient = useQueryClient()

  const flashSales = useQuery({
    queryKey: ['flash-sales'],
    queryFn: () => apiRequest<FlashSaleDto[]>('/api/v1/flash-sales'),
  })

  const wallet = useQuery({
    queryKey: ['wallet', token],
    queryFn: () => apiRequest<WalletResponse>('/api/v1/wallet', { token }),
    enabled: Boolean(token),
  })

  const settlements = useQuery({
    queryKey: ['settlements', token],
    queryFn: () => apiRequest<SettlementDto[]>('/api/v1/seller/settlements', { token }),
    enabled: Boolean(token && (role === 'seller' || role === 'admin')),
  })

  const adminShops = useQuery({
    queryKey: ['admin-shops', token],
    queryFn: () => apiRequest<AdminShopDto[]>('/api/v1/admin/shops', { token }),
    enabled: Boolean(token && role === 'admin'),
  })

  const auditLogs = useQuery({
    queryKey: ['admin-audit-logs', token],
    queryFn: () => apiRequest<AuditLogDto[]>('/api/v1/admin/audit-logs', { token }),
    enabled: Boolean(token && role === 'admin'),
  })

  const topupMutation = useMutation({
    mutationFn: () =>
      apiRequest<WalletResponse>('/api/v1/wallet/topup', {
        method: 'POST',
        token,
        body: JSON.stringify({ amount_cents: 50000 }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Wallet Topped Up', subtitle: '+500 THB credited to your wallet' })
      void queryClient.invalidateQueries({ queryKey: ['wallet'] })
    },
  })

  const moderateShop = useMutation({
    mutationFn: ({ id, status }: { id: string; status: string }) =>
      apiRequest<AdminShopDto>(`/api/v1/admin/shops/${id}/status`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ status }),
      }),
    onSuccess: (_data, vars) => {
      notifyToast({ title: 'Shop Moderated', subtitle: `Status set to ${vars.status}` })
      void queryClient.invalidateQueries({ queryKey: ['admin-shops'] })
      void queryClient.invalidateQueries({ queryKey: ['admin-audit-logs'] })
    },
  })

  const updateSettlementStatus = useMutation({
    mutationFn: ({ id, status }: { id: string; status: 'approved' | 'paid_out' }) =>
      apiRequest<SettlementDto>(`/api/v1/admin/settlements/${id}/status`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ status }),
      }),
    onSuccess: (_data, vars) => {
      notifyToast({ title: 'Settlement Updated', subtitle: `Marked as ${vars.status}` })
      void queryClient.invalidateQueries({ queryKey: ['settlements'] })
      void queryClient.invalidateQueries({ queryKey: ['admin-audit-logs'] })
    },
  })

  const handleExportCsv = async (path: string, filename: string) => {
    if (!token) return
    const res = await fetch(path, {
      headers: { Authorization: `Bearer ${token}` },
    })
    const text = await res.text()
    const blob = new Blob([text], { type: 'text/csv;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = filename
    a.click()
    URL.revokeObjectURL(url)
  }

  return (
    <div className="space-y-6">
      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <h3 className="mb-3 flex items-center gap-2 text-sm font-semibold">
            <Flame className="h-4 w-4 text-orange-400" />
            Active Flash Sales ({flashSales.data?.length ?? 0})
          </h3>
          {flashSales.isLoading ? (
            <CardListSkeleton rows={2} />
          ) : flashSales.data?.length === 0 ? (
            <p className="text-xs text-slate-400">No active flash sales right now.</p>
          ) : (
            <ul className="space-y-2.5 text-xs">
              {flashSales.data?.map((fs) => (
                <li
                  key={fs.id}
                  className="flex items-center justify-between rounded-lg border border-orange-500/30 bg-orange-500/10 p-3"
                >
                  <div>
                    <p className="font-semibold text-slate-100">{fs.product_title}</p>
                    <p className="text-slate-400">
                      Claimed {fs.sold_qty}/{fs.max_qty} · Ends{' '}
                      {new Date(fs.ends_at).toLocaleString()}
                    </p>
                  </div>
                  <div className="text-right font-mono">
                    <p className="text-[11px] text-slate-500 line-through">
                      {(fs.original_price_cents / 100).toLocaleString()} THB
                    </p>
                    <p className="text-sm font-bold text-orange-300">
                      {(fs.sale_price_cents / 100).toLocaleString()} THB
                    </p>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <div className="mb-3 flex items-center justify-between">
            <h3 className="flex items-center gap-2 text-sm font-semibold">
              <Wallet className="h-4 w-4 text-emerald-400" />
              Loyalty Points &amp; Wallet
            </h3>
            {token && (
              <button
                type="button"
                onClick={() => topupMutation.mutate()}
                className="rounded-lg bg-emerald-500 px-3 py-1 text-xs font-semibold text-slate-950"
              >
                +500 THB Dev Top-Up
              </button>
            )}
          </div>
          {!token ? (
            <p className="text-xs text-slate-400">Sign in to view your wallet and loyalty points.</p>
          ) : wallet.isLoading ? (
            <WalletSkeleton />
          ) : (
            <div className="space-y-3">
              <div className="grid grid-cols-2 gap-3">
                <div className="rounded-lg border border-slate-800 bg-slate-950/60 p-3">
                  <p className="text-[11px] text-slate-400">Wallet Balance</p>
                  <p className="font-mono text-lg font-bold text-emerald-400">
                    {((wallet.data?.balance_cents ?? 0) / 100).toLocaleString()} THB
                  </p>
                </div>
                <div className="rounded-lg border border-slate-800 bg-slate-950/60 p-3">
                  <p className="text-[11px] text-slate-400">Loyalty Points</p>
                  <p className="font-mono text-lg font-bold text-amber-300">
                    {wallet.data?.points ?? 0} pts
                  </p>
                </div>
              </div>
              <ul className="space-y-1.5 text-xs">
                {wallet.data?.ledger.slice(0, 5).map((l) => (
                  <li
                    key={l.id}
                    className="flex justify-between rounded bg-slate-950/50 px-3 py-1.5 text-slate-300"
                  >
                    <span>{l.reason}</span>
                    <span className="font-mono">
                      {l.delta_cents !== 0 ? `${(l.delta_cents / 100).toFixed(0)} THB ` : ''}
                      {l.delta_points !== 0 ? `+${l.delta_points} pts` : ''}
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </section>
      </div>

      {(role === 'seller' || role === 'admin') && (
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
            <h3 className="flex items-center gap-2 text-sm font-semibold">
              <Coins className="h-4 w-4 text-sky-400" />
              Seller Payout Settlements &amp; Refund Reconciliation (5% Fee)
            </h3>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() =>
                  void handleExportCsv('/api/v1/seller/settlements/export-csv', 'seller-payouts.csv')
                }
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 px-3 py-1 text-xs text-slate-200 hover:bg-slate-800"
              >
                <Download className="h-3.5 w-3.5" />
                Export Payouts CSV
              </button>
              <button
                type="button"
                onClick={() =>
                  void handleExportCsv('/api/v1/seller/orders/export-csv', 'seller-orders.csv')
                }
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 px-3 py-1 text-xs text-slate-200 hover:bg-slate-800"
              >
                <Download className="h-3.5 w-3.5" />
                Export Orders CSV
              </button>
            </div>
          </div>
          {settlements.isLoading ? (
            <CardListSkeleton rows={3} />
          ) : settlements.data?.length === 0 ? (
            <p className="text-xs text-slate-400">
              Deliver a shipped parcel to generate payout settlements.
            </p>
          ) : (
            <ul className="space-y-2 text-xs">
              {settlements.data?.map((s) => (
                <li
                  key={s.id}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
                >
                  <div className="flex items-center gap-2">
                    <span>
                      {s.shop_name} · Order {s.order_id.slice(0, 8)}
                    </span>
                    <span
                      className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
                        s.kind === 'refund_clawback'
                          ? 'bg-rose-500/20 text-rose-300'
                          : 'bg-sky-500/20 text-sky-300'
                      }`}
                    >
                      {s.kind ?? 'order_payout'}
                    </span>
                  </div>
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-emerald-300">
                      Gross {(s.gross_cents / 100).toLocaleString()} − Fee{' '}
                      {(s.platform_fee_cents / 100).toLocaleString()} = Net{' '}
                      {(s.net_payout_cents / 100).toLocaleString()} THB ({s.status})
                      {s.payout_reference ? ` · ${s.payout_reference}` : ''}
                    </span>
                    {role === 'admin' && s.status === 'pending' && (
                      <button
                        type="button"
                        onClick={() =>
                          updateSettlementStatus.mutate({ id: s.id, status: 'approved' })
                        }
                        className="rounded bg-sky-500/20 px-2 py-0.5 text-[11px] text-sky-300 hover:bg-sky-500/30"
                      >
                        Approve
                      </button>
                    )}
                    {role === 'admin' && (s.status === 'pending' || s.status === 'approved') && (
                      <button
                        type="button"
                        onClick={() =>
                          updateSettlementStatus.mutate({ id: s.id, status: 'paid_out' })
                        }
                        className="rounded bg-emerald-500/20 px-2 py-0.5 text-[11px] text-emerald-300 hover:bg-emerald-500/30"
                      >
                        Mark Paid Out
                      </button>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}

      {role === 'admin' && (
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <h3 className="mb-3 flex items-center gap-2 text-sm font-semibold">
            <ShieldCheck className="h-4 w-4 text-violet-400" />
            Admin Shop Moderation ({adminShops.data?.length ?? 0})
          </h3>
          <ul className="space-y-2 text-xs">
            {adminShops.data?.map((shop) => (
              <li
                key={shop.id}
                className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
              >
                <span>
                  {shop.name} (/{shop.slug}) — <strong>{shop.status}</strong>
                </span>
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    onClick={() => moderateShop.mutate({ id: shop.id, status: 'active' })}
                    className="rounded bg-emerald-500/20 px-2 py-0.5 text-emerald-300"
                  >
                    Approve
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      moderateShop.mutate({ id: shop.id, status: 'suspended' })
                    }
                    className="rounded bg-rose-500/20 px-2 py-0.5 text-rose-300"
                  >
                    Suspend
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}

      {role === 'admin' && (
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <h3 className="mb-3 flex items-center gap-2 text-sm font-semibold">
            <ShieldCheck className="h-4 w-4 text-amber-400" />
            Immutable Admin &amp; Seller Audit Log ({auditLogs.data?.length ?? 0})
          </h3>
          {auditLogs.data?.length === 0 ? (
            <p className="text-xs text-slate-400">No audit events recorded yet.</p>
          ) : (
            <ul className="space-y-1.5 text-xs">
              {auditLogs.data?.slice(0, 15).map((log) => (
                <li
                  key={log.id}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
                >
                  <span>
                    <span className="font-mono text-amber-300">{log.action}</span>{' '}
                    <span className="text-slate-400">
                      ({log.actor_role} → {log.resource_type}
                      {log.resource_id ? ` ${log.resource_id.slice(0, 8)}` : ''})
                    </span>
                  </span>
                  <span className="font-mono text-[11px] text-slate-500">
                    {new Date(log.created_at).toLocaleString()}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
    </div>
  )
}
