import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Download, Flame, ShieldCheck, Users, Wallet, Coins } from 'lucide-react'
import { useState } from 'react'

import { apiRequest } from '../lib/api'
import { notifyToast } from '../lib/toast'
import { Select } from './Select'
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
  is_verified?: boolean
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
  const [userSearch, setUserSearch] = useState('')
  const [userRoleFilter, setUserRoleFilter] = useState('')
  const [userPage, setUserPage] = useState(1)
  const [auditFilter, setAuditFilter] = useState('')
  const [giftCode, setGiftCode] = useState('')
  const [createdGiftCode, setCreatedGiftCode] = useState<string | null>(null)

  const loyaltyTier = useQuery({
    queryKey: ['wallet-tier', token],
    queryFn: () =>
      apiRequest<{
        tier: string
        cashback_pct: number
        lifetime_spend_cents: number
        next_tier: string | null
        cents_to_next_tier: number
      }>('/api/v1/wallet/tier', { token }),
    enabled: Boolean(token),
  })

  const myVouchers = useQuery({
    queryKey: ['my-vouchers', token],
    queryFn: () =>
      apiRequest<
        {
          id: string
          code: string
          discount_type: string
          discount_percent: number
          fixed_discount_cents: number
          is_private: boolean
        }[]
      >('/api/v1/coupons/mine', { token }),
    enabled: Boolean(token),
  })

  const liveAuctions = useQuery({
    queryKey: ['live-auctions'],
    queryFn: () =>
      apiRequest<
        {
          id: string
          product_title: string
          current_price_cents: number
          min_increment_cents: number
          ends_at: string
        }[]
      >('/api/v1/auctions'),
  })

  const placeBid = useMutation({
    mutationFn: ({ id, amount_cents }: { id: string; amount_cents: number }) =>
      apiRequest(`/api/v1/auctions/${id}/bid`, {
        method: 'POST',
        token,
        body: JSON.stringify({ amount_cents }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Bid Placed!' })
      void queryClient.invalidateQueries({ queryKey: ['live-auctions'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Bid Failed', subtitle: e.message, tone: 'error' }),
  })

  const mySubs = useQuery({
    queryKey: ['my-subscriptions', token],
    queryFn: () =>
      apiRequest<
        {
          id: string
          product_title: string
          quantity: number
          interval_days: number
          status: string
          next_run_at: string
        }[]
      >('/api/v1/subscriptions', { token }),
    enabled: Boolean(token),
  })

  const redeemPoints = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/wallet/redeem-points', {
        method: 'POST',
        token,
        body: JSON.stringify({ points: 100 }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Redeemed 100 pts → +10 THB' })
      void queryClient.invalidateQueries({ queryKey: ['wallet'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Redeem Failed', subtitle: e.message, tone: 'error' }),
  })

  const myWarranties = useQuery({
    queryKey: ['my-warranties', token],
    queryFn: () =>
      apiRequest<
        { id: string; product_title: string; serial_number: string; expires_at: string }[]
      >('/api/v1/warranties', { token }),
    enabled: Boolean(token),
  })

  const flashPolls = useQuery({
    queryKey: ['flash-polls'],
    queryFn: () =>
      apiRequest<{ id: string; question: string; votes_count: number; ends_at: string }[]>(
        '/api/v1/polls',
      ),
  })

  const votePoll = useMutation({
    mutationFn: (pollId: string) =>
      apiRequest(`/api/v1/polls/${pollId}/vote`, { method: 'POST', token }),
    onSuccess: () => {
      notifyToast({ title: 'Vote Recorded!' })
      void queryClient.invalidateQueries({ queryKey: ['flash-polls'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Vote Failed', subtitle: e.message, tone: 'error' }),
  })

  const [transferEmail, setTransferEmail] = useState('')
  const [transferThb, setTransferThb] = useState('50')
  const transferWallet = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/wallet/transfer', {
        method: 'POST',
        token,
        body: JSON.stringify({
          recipient_email: transferEmail.trim(),
          amount_cents: Math.round(Number(transferThb) * 100),
        }),
      }),
    onSuccess: () => {
      setTransferEmail('')
      notifyToast({ title: 'Wallet Credit Transferred', subtitle: `Sent ${transferThb} THB` })
      void queryClient.invalidateQueries({ queryKey: ['wallet'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Transfer Failed', subtitle: e.message, tone: 'error' }),
  })

  const shippingVouchers = useQuery({
    queryKey: ['shipping-vouchers'],
    queryFn: () =>
      apiRequest<
        { id: string; code: string; title: string; max_discount_cents: number; claimed_count: number; max_claims: number }[]
      >('/api/v1/shipping-vouchers'),
  })

  const claimShippingVoucher = useMutation({
    mutationFn: (id: string) =>
      apiRequest(`/api/v1/shipping-vouchers/${id}/claim`, { method: 'POST', token }),
    onSuccess: () => {
      notifyToast({ title: 'Free Shipping Voucher Claimed!' })
      void queryClient.invalidateQueries({ queryKey: ['shipping-vouchers'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Claim Failed', subtitle: e.message, tone: 'error' }),
  })

  const [withdrawBank, setWithdrawBank] = useState('')
  const [withdrawThb, setWithdrawThb] = useState('200')
  const requestWithdrawal = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/wallet/withdrawals', {
        method: 'POST',
        token,
        body: JSON.stringify({
          bank_account: withdrawBank.trim(),
          amount_cents: Math.round(Number(withdrawThb) * 100),
        }),
      }),
    onSuccess: () => {
      setWithdrawBank('')
      notifyToast({ title: 'Withdrawal Requested', subtitle: `${withdrawThb} THB pending admin approval` })
      void queryClient.invalidateQueries({ queryKey: ['wallet'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Withdrawal Failed', subtitle: e.message, tone: 'error' }),
  })

  const checkinStatus = useQuery({
    queryKey: ['wallet-checkin', token],
    queryFn: () =>
      apiRequest<{ checked_in_today: boolean; streak_days: number; points_awarded_today: number }>(
        '/api/v1/wallet/checkin',
        { token },
      ),
    enabled: Boolean(token),
  })

  const shopFeed = useQuery({
    queryKey: ['following-shop-feed', token],
    queryFn: () =>
      apiRequest<{ id: string; shop_name: string; title: string; body: string; created_at: string }[]>(
        '/api/v1/feed',
        { token },
      ),
    enabled: Boolean(token),
  })

  const doDailyCheckin = useMutation({
    mutationFn: () =>
      apiRequest<{ streak_days: number; points_awarded_today: number }>('/api/v1/wallet/checkin', {
        method: 'POST',
        token,
      }),
    onSuccess: (res) => {
      notifyToast({
        title: `Day ${res.streak_days} Check-In!`,
        subtitle: `Earned +${res.points_awarded_today} loyalty points`,
      })
      void queryClient.invalidateQueries({ queryKey: ['wallet-checkin'] })
      void queryClient.invalidateQueries({ queryKey: ['wallet'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Check-In Failed', subtitle: e.message, tone: 'error' }),
  })

  const adminUsers = useQuery({
    queryKey: ['admin-users', token, userSearch, userRoleFilter, userPage],
    queryFn: () => {
      const p = new URLSearchParams()
      p.set('page', String(userPage))
      p.set('page_size', '10')
      if (userSearch.trim()) p.set('q', userSearch.trim())
      if (userRoleFilter) p.set('role', userRoleFilter)
      return apiRequest<{
        items: {
          id: string
          email: string
          display_name: string
          role: string
          is_suspended?: boolean
        }[]
        total: number
        page: number
        page_size: number
      }>(`/api/v1/admin/users?${p.toString()}`, { token })
    },
    enabled: Boolean(token && role === 'admin'),
  })

  const toggleUserSuspend = useMutation({
    mutationFn: ({ id, is_suspended }: { id: string; is_suspended: boolean }) =>
      apiRequest(`/api/v1/admin/users/${id}/suspend`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ is_suspended }),
      }),
    onSuccess: (_d, vars) => {
      notifyToast({
        title: vars.is_suspended ? 'User Suspended' : 'User Unsuspended',
        tone: vars.is_suspended ? 'info' : 'success',
      })
      void queryClient.invalidateQueries({ queryKey: ['admin-users'] })
      void queryClient.invalidateQueries({ queryKey: ['audit-logs'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Suspend Action Failed', subtitle: e.message, tone: 'error' }),
  })

  const toggleShopVerify = useMutation({
    mutationFn: ({ id, is_verified }: { id: string; is_verified: boolean }) =>
      apiRequest(`/api/v1/admin/shops/${id}/verify`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ is_verified }),
      }),
    onSuccess: (_d, vars) => {
      notifyToast({
        title: vars.is_verified ? 'Shop Verified' : 'Shop Unverified',
        tone: 'success',
      })
      void queryClient.invalidateQueries({ queryKey: ['admin-shops'] })
      void queryClient.invalidateQueries({ queryKey: ['shops'] })
      void queryClient.invalidateQueries({ queryKey: ['audit-logs'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Verify Failed', subtitle: e.message, tone: 'error' }),
  })

  const issueGiftCard = useMutation({
    mutationFn: () =>
      apiRequest<{ code: string; initial_cents: number }>('/api/v1/gift-cards', {
        method: 'POST',
        token,
        body: JSON.stringify({ amount_cents: 50_000 }),
      }),
    onSuccess: (res) => {
      setCreatedGiftCode(res.code)
      setGiftCode(res.code)
      notifyToast({
        title: 'Gift Card Issued (500 THB)',
        subtitle: res.code,
      })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Issue Failed', subtitle: e.message, tone: 'error' }),
  })

  const redeemGiftCard = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/gift-cards/redeem', {
        method: 'POST',
        token,
        body: JSON.stringify({ code: giftCode }),
      }),
    onSuccess: () => {
      setGiftCode('')
      notifyToast({
        title: 'Gift Card Redeemed',
        subtitle: 'Wallet balance credited immediately',
      })
      void queryClient.invalidateQueries({ queryKey: ['wallet'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Redeem Failed', subtitle: e.message, tone: 'error' }),
  })

  const updateUserRole = useMutation({
    mutationFn: ({ id, nextRole }: { id: string; nextRole: string }) =>
      apiRequest(`/api/v1/admin/users/${id}/role`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ role: nextRole }),
      }),
    onSuccess: (_d, vars) => {
      notifyToast({ title: 'User Role Updated', subtitle: `Role set to ${vars.nextRole}` })
      void queryClient.invalidateQueries({ queryKey: ['admin-users'] })
      void queryClient.invalidateQueries({ queryKey: ['admin-audit-logs'] })
    },
  })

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
          {liveAuctions.data && liveAuctions.data.length > 0 && (
            <div className="mt-4 border-t border-slate-800 pt-3 space-y-2 text-xs">
              <p className="font-semibold text-violet-300">
                Live Product Auctions ({liveAuctions.data.length})
              </p>
              {liveAuctions.data.slice(0, 3).map((a) => (
                <div
                  key={a.id}
                  className="flex items-center justify-between gap-2 rounded-lg border border-violet-500/30 bg-violet-950/20 px-3 py-2"
                >
                  <div className="min-w-0">
                    <p className="truncate font-semibold text-slate-100">{a.product_title}</p>
                    <p className="font-mono text-[11px] text-violet-300">
                      Current: {(a.current_price_cents / 100).toLocaleString()} THB
                    </p>
                  </div>
                  {token && (
                    <button
                      type="button"
                      disabled={placeBid.isPending}
                      onClick={() =>
                        placeBid.mutate({
                          id: a.id,
                          amount_cents: a.current_price_cents + a.min_increment_cents,
                        })
                      }
                      className="shrink-0 rounded bg-violet-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950"
                    >
                      Bid +{a.min_increment_cents / 100} THB
                    </button>
                  )}
                </div>
              ))}
            </div>
          )}
          {mySubs.data && mySubs.data.length > 0 && (
            <div className="mt-4 border-t border-slate-800 pt-3 space-y-1.5 text-xs">
              <p className="font-semibold text-sky-300">
                Auto-Reorder Subscriptions ({mySubs.data.length})
              </p>
              {mySubs.data.slice(0, 3).map((s) => (
                <p key={s.id} className="font-mono text-[11px] text-slate-300">
                  {s.product_title} · every {s.interval_days}d ({s.status})
                </p>
              ))}
            </div>
          )}
          {myWarranties.data && myWarranties.data.length > 0 && (
            <div className="mt-4 border-t border-slate-800 pt-3 space-y-1.5 text-xs">
              <p className="font-semibold text-emerald-300">
                Digital Product Warranties ({myWarranties.data.length})
              </p>
              {myWarranties.data.slice(0, 3).map((w) => (
                <p key={w.id} className="font-mono text-[11px] text-slate-300">
                  {w.product_title} · S/N {w.serial_number} · exp{' '}
                  {new Date(w.expires_at).toLocaleDateString()}
                </p>
              ))}
            </div>
          )}
          {flashPolls.data && flashPolls.data.length > 0 && (
            <div className="mt-4 border-t border-slate-800 pt-3 space-y-2 text-xs">
              <p className="font-semibold text-amber-300">
                Community Flash Polls ({flashPolls.data.length})
              </p>
              {flashPolls.data.slice(0, 3).map((poll) => (
                <div
                  key={poll.id}
                  className="flex items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
                >
                  <span className="truncate text-slate-200">
                    {poll.question} ({poll.votes_count} votes)
                  </span>
                  {token && (
                    <button
                      type="button"
                      disabled={votePoll.isPending}
                      onClick={() => votePoll.mutate(poll.id)}
                      className="shrink-0 rounded bg-amber-500/20 px-2.5 py-0.5 text-[11px] font-semibold text-amber-300 hover:bg-amber-500/30"
                    >
                      Vote
                    </button>
                  )}
                </div>
              ))}
            </div>
          )}
          {shippingVouchers.data && shippingVouchers.data.length > 0 && (
            <div className="mt-4 border-t border-slate-800 pt-3 space-y-2 text-xs">
              <p className="font-semibold text-emerald-300">
                Free Shipping Vouchers ({shippingVouchers.data.length})
              </p>
              {shippingVouchers.data.slice(0, 3).map((sv) => (
                <div
                  key={sv.id}
                  className="flex items-center justify-between gap-2 rounded-lg border border-emerald-700/40 bg-emerald-950/20 px-3 py-2"
                >
                  <span className="truncate text-slate-200">
                    <strong className="font-mono text-emerald-300">{sv.code}</strong> · {sv.title}
                  </span>
                  {token && (
                    <button
                      type="button"
                      disabled={claimShippingVoucher.isPending}
                      onClick={() => claimShippingVoucher.mutate(sv.id)}
                      className="shrink-0 rounded bg-emerald-500 px-2.5 py-0.5 text-[11px] font-semibold text-slate-950"
                    >
                      Claim
                    </button>
                  )}
                </div>
              ))}
            </div>
          )}
          {shopFeed.data && shopFeed.data.length > 0 && (
            <div className="mt-4 border-t border-slate-800 pt-3 space-y-1.5 text-xs">
              <p className="font-semibold text-sky-300">
                Following Shops Feed ({shopFeed.data.length})
              </p>
              {shopFeed.data.slice(0, 3).map((post) => (
                <div key={post.id} className="rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2">
                  <p className="font-semibold text-slate-200">
                    {post.shop_name}: {post.title}
                  </p>
                  <p className="text-[11px] text-slate-400">{post.body}</p>
                </div>
              ))}
            </div>
          )}
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <div className="mb-3 flex items-center justify-between">
            <h3 className="flex items-center gap-2 text-sm font-semibold">
              <Wallet className="h-4 w-4 text-emerald-400" />
              Loyalty Points &amp; Wallet
            </h3>
            {token && (
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={checkinStatus.data?.checked_in_today || doDailyCheckin.isPending}
                  onClick={() => doDailyCheckin.mutate()}
                  className="rounded-lg bg-amber-500/20 px-3 py-1 text-xs font-semibold text-amber-300 hover:bg-amber-500/30 disabled:opacity-50"
                >
                  {checkinStatus.data?.checked_in_today
                    ? `Checked In (${checkinStatus.data.streak_days}d)`
                    : `Daily Check-In (${checkinStatus.data?.streak_days ?? 0}d)`}
                </button>
                <button
                  type="button"
                  onClick={() => topupMutation.mutate()}
                  className="rounded-lg bg-emerald-500 px-3 py-1 text-xs font-semibold text-slate-950"
                >
                  +500 THB Dev Top-Up
                </button>
              </div>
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
                  <div className="flex items-center justify-between gap-2">
                    <div>
                      <p className="text-[11px] text-slate-400">Loyalty Points</p>
                      <p className="font-mono text-lg font-bold text-amber-300">
                        {wallet.data?.points ?? 0} pts
                      </p>
                    </div>
                    {(wallet.data?.points ?? 0) >= 100 && (
                      <button
                        type="button"
                        disabled={redeemPoints.isPending}
                        onClick={() => redeemPoints.mutate()}
                        className="rounded bg-amber-500/20 px-2 py-1 text-[10px] font-semibold text-amber-300 hover:bg-amber-500/30"
                      >
                        Redeem 100 → 10 THB
                      </button>
                    )}
                  </div>
                </div>
              </div>
              {loyaltyTier.data && (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-xs">
                  <span className="font-semibold text-amber-300">
                    Tier: {loyaltyTier.data.tier} ({loyaltyTier.data.cashback_pct}% cashback)
                  </span>
                  <span className="font-mono text-[11px] text-slate-300">
                    {loyaltyTier.data.next_tier
                      ? `${(loyaltyTier.data.cents_to_next_tier / 100).toLocaleString()} THB to ${loyaltyTier.data.next_tier}`
                      : 'Max tier unlocked!'}
                  </span>
                </div>
              )}
              {myVouchers.data && myVouchers.data.length > 0 && (
                <div className="flex flex-wrap gap-1.5 text-[11px]">
                  {myVouchers.data.slice(0, 4).map((v) => (
                    <span
                      key={v.id}
                      className="rounded-md border border-emerald-700/50 bg-emerald-950/30 px-2 py-0.5 font-mono text-emerald-300"
                    >
                      {v.code}{' '}
                      {v.discount_type === 'fixed'
                        ? `(-${(v.fixed_discount_cents / 100).toLocaleString()} THB)`
                        : `(-${v.discount_percent}%)`}
                    </span>
                  ))}
                </div>
              )}
              <div className="flex flex-wrap gap-2 border-t border-slate-800 pt-2 text-xs">
                <input
                  value={transferEmail}
                  onChange={(e) => setTransferEmail(e.target.value)}
                  placeholder="Transfer to email..."
                  className="flex-1 rounded border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs"
                />
                <input
                  type="number"
                  min="1"
                  value={transferThb}
                  onChange={(e) => setTransferThb(e.target.value)}
                  className="w-20 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-xs"
                />
                <button
                  type="button"
                  disabled={!transferEmail.trim() || transferWallet.isPending}
                  onClick={() => transferWallet.mutate()}
                  className="rounded bg-sky-500 px-2.5 py-1 text-xs font-semibold text-slate-950 disabled:opacity-40"
                >
                  Send THB
                </button>
              </div>
              <div className="flex flex-wrap gap-2 text-xs">
                <input
                  value={withdrawBank}
                  onChange={(e) => setWithdrawBank(e.target.value)}
                  placeholder="Bank acct (e.g. KBank 123-456)"
                  className="flex-1 rounded border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs"
                />
                <input
                  type="number"
                  min="100"
                  value={withdrawThb}
                  onChange={(e) => setWithdrawThb(e.target.value)}
                  className="w-20 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-xs"
                />
                <button
                  type="button"
                  disabled={withdrawBank.trim().length < 6 || requestWithdrawal.isPending}
                  onClick={() => requestWithdrawal.mutate()}
                  className="rounded bg-amber-500 px-2.5 py-1 text-xs font-semibold text-slate-950 disabled:opacity-40"
                >
                  Withdraw
                </button>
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

      {token && (
        <section className="rounded-xl border border-emerald-800/40 bg-slate-900/60 p-5 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-sm font-semibold text-emerald-300">
              Digital Gift Cards (Issue &amp; Redeem to Wallet)
            </h3>
            <button
              type="button"
              disabled={issueGiftCard.isPending}
              onClick={() => issueGiftCard.mutate()}
              className="rounded-lg bg-emerald-500/20 px-3 py-1 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/30"
            >
              + Issue 500 THB Gift Card
            </button>
          </div>
          {createdGiftCode && (
            <p className="font-mono text-xs text-sky-300">
              Latest Issued Code: <strong>{createdGiftCode}</strong>
            </p>
          )}
          <div className="flex gap-2">
            <input
              value={giftCode}
              onChange={(e) => setGiftCode(e.target.value)}
              placeholder="Enter Gift Card code (e.g. GIFT-XXXX-XXXX)"
              className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 font-mono text-xs uppercase"
            />
            <button
              type="button"
              disabled={giftCode.trim().length < 6 || redeemGiftCard.isPending}
              onClick={() => redeemGiftCard.mutate()}
              className="rounded-lg bg-emerald-500 px-4 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400 disabled:opacity-40"
            >
              Redeem
            </button>
          </div>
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
                  {shop.is_verified && (
                    <span className="ml-1.5 rounded bg-emerald-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-300">
                      VERIFIED
                    </span>
                  )}
                </span>
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    onClick={() =>
                      toggleShopVerify.mutate({
                        id: shop.id,
                        is_verified: !shop.is_verified,
                      })
                    }
                    className="rounded bg-sky-500/20 px-2 py-0.5 text-sky-300"
                  >
                    {shop.is_verified ? 'Unverify' : 'Verify'}
                  </button>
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
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="flex items-center gap-2 text-sm font-semibold">
              <Users className="h-4 w-4 text-sky-400" />
              Admin User Directory ({adminUsers.data?.total ?? 0} Users)
            </h3>
            <div className="flex flex-wrap items-center gap-2">
              <input
                value={userSearch}
                onChange={(e) => {
                  setUserSearch(e.target.value)
                  setUserPage(1)
                }}
                placeholder="Search email or name..."
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs"
              />
              <Select
                ariaLabel="Filter user role"
                size="sm"
                value={userRoleFilter}
                onChange={(v) => {
                  setUserRoleFilter(v)
                  setUserPage(1)
                }}
                options={[
                  { value: '', label: 'All Roles' },
                  { value: 'admin', label: 'Admin' },
                  { value: 'seller', label: 'Seller' },
                  { value: 'buyer', label: 'Buyer' },
                ]}
              />
            </div>
          </div>
          {adminUsers.isLoading ? (
            <CardListSkeleton rows={4} />
          ) : (
            <ul className="space-y-1.5 text-xs">
              {adminUsers.data?.items.map((u) => (
                <li
                  key={u.id}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
                >
                  <div>
                    <span className="font-semibold text-slate-100">{u.display_name}</span>{' '}
                    <span className="font-mono text-slate-400">({u.email})</span>
                    {u.is_suspended && (
                      <span className="ml-1.5 rounded bg-rose-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-rose-300">
                        SUSPENDED
                      </span>
                    )}
                  </div>
                  <div className="flex items-center gap-2">
                    <span className="rounded bg-slate-800 px-2 py-0.5 uppercase text-emerald-300">
                      {u.role}
                    </span>
                    <button
                      type="button"
                      onClick={() =>
                        toggleUserSuspend.mutate({
                          id: u.id,
                          is_suspended: !u.is_suspended,
                        })
                      }
                      className={`rounded px-2 py-0.5 text-[11px] font-medium ${
                        u.is_suspended
                          ? 'bg-emerald-500/20 text-emerald-300 hover:bg-emerald-500/30'
                          : 'bg-rose-500/20 text-rose-300 hover:bg-rose-500/30'
                      }`}
                    >
                      {u.is_suspended ? 'Unsuspend' : 'Suspend'}
                    </button>
                    <Select
                      ariaLabel={`Change role for ${u.email}`}
                      size="sm"
                      menuAlign="right"
                      value={u.role}
                      onChange={(nextRole) => updateUserRole.mutate({ id: u.id, nextRole })}
                      options={[
                        { value: 'buyer', label: 'buyer' },
                        { value: 'seller', label: 'seller' },
                        { value: 'admin', label: 'admin' },
                      ]}
                    />
                  </div>
                </li>
              ))}
            </ul>
          )}
          {adminUsers.data && adminUsers.data.total > 10 && (
            <div className="flex items-center justify-between text-xs text-slate-400">
              <span>
                Page {userPage} / {Math.ceil(adminUsers.data.total / 10)}
              </span>
              <div className="flex gap-2">
                <button
                  type="button"
                  disabled={userPage <= 1}
                  onClick={() => setUserPage((p) => Math.max(1, p - 1))}
                  className="rounded border border-slate-700 px-2.5 py-1 disabled:opacity-40"
                >
                  Prev
                </button>
                <button
                  type="button"
                  disabled={userPage * 10 >= adminUsers.data.total}
                  onClick={() => setUserPage((p) => p + 1)}
                  className="rounded border border-slate-700 px-2.5 py-1 disabled:opacity-40"
                >
                  Next
                </button>
              </div>
            </div>
          )}
        </section>
      )}

      {role === 'admin' && (
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="flex items-center gap-2 text-sm font-semibold">
              <ShieldCheck className="h-4 w-4 text-amber-400" />
              Immutable Admin &amp; Seller Audit Log ({auditLogs.data?.length ?? 0})
            </h3>
            <div className="flex items-center gap-2">
              <input
                value={auditFilter}
                onChange={(e) => setAuditFilter(e.target.value)}
                placeholder="Filter action..."
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs"
              />
              <button
                type="button"
                onClick={async () => {
                  if (!token) return
                  const res = await fetch('/api/v1/admin/audit-logs/export.csv', {
                    headers: { Authorization: `Bearer ${token}` },
                  })
                  if (!res.ok) return
                  const csv = await res.text()
                  const blob = new Blob([csv], { type: 'text/csv;charset=utf-8' })
                  const url = URL.createObjectURL(blob)
                  const a = document.createElement('a')
                  a.href = url
                  a.download = 'audit-logs.csv'
                  a.click()
                  URL.revokeObjectURL(url)
                  notifyToast({ title: 'Audit CSV Exported', subtitle: 'audit-logs.csv' })
                }}
                className="inline-flex items-center gap-1 rounded bg-slate-800 px-2.5 py-1 text-xs text-slate-200 hover:bg-slate-700"
              >
                <Download className="h-3 w-3 text-amber-400" />
                Export CSV
              </button>
            </div>
          </div>
          {auditLogs.data?.length === 0 ? (
            <p className="text-xs text-slate-400">No audit events recorded yet.</p>
          ) : (
            <ul className="space-y-1.5 text-xs">
              {auditLogs.data
                ?.filter(
                  (log) =>
                    !auditFilter.trim() ||
                    log.action.toLowerCase().includes(auditFilter.toLowerCase()),
                )
                .slice(0, 15)
                .map((log) => (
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
