import { useMutation, useQueryClient } from '@tanstack/react-query'
import { CheckCircle2, Minus, Plus, Share2, ShoppingCart, Tag } from 'lucide-react'
import { useState } from 'react'

import {
  type CheckoutResponse,
  apiRequest,
} from '../lib/api'
import { trackFunnelEvent } from '../lib/analytics'
import { type CartItem, cartLineKey } from '../lib/cart'
import { type DisplayCurrency, formatDisplayPrice } from '../lib/i18n'
import { notifyToast } from '../lib/toast'
import { Select } from './Select'

interface Props {
  token: string | null
  items: CartItem[]
  currency?: DisplayCurrency
  rates?: Record<string, number>
  onUpdateQty: (lineKey: string, delta: number) => void
  onClear: () => void
  onBrowseCatalog?: () => void
}

export function CartView({
  token,
  items,
  currency = 'THB',
  rates = { THB: 1, USD: 0.029, JPY: 4.45, EUR: 0.027 },
  onUpdateQty,
  onClear,
  onBrowseCatalog,
}: Props) {
  const queryClient = useQueryClient()
  const [checkoutStep, setCheckoutStep] = useState<1 | 2 | 3>(1)
  const [couponCode, setCouponCode] = useState('WELCOME10')
  const [useWallet, setUseWallet] = useState(false)
  const [paymentMode, setPaymentMode] = useState<'instant' | 'intent'>('instant')
  const [shippingMethod, setShippingMethod] = useState<'standard' | 'express'>('standard')
  const [buyerNote, setBuyerNote] = useState('')
  const [giftWrap, setGiftWrap] = useState(false)
  const [simulateFailure, setSimulateFailure] = useState(false)
  const [lastCheckout, setLastCheckout] = useState<CheckoutResponse | null>(null)
  const [errorMsg, setErrorMsg] = useState<string | null>(null)

  const subtotalCents = items.reduce(
    (sum, e) => sum + (e.variant?.price_cents ?? e.product.price_cents) * e.quantity,
    0,
  )
  const distinctShops = new Set(items.map((e) => e.product.shop_id)).size

  const checkoutMutation = useMutation({
    mutationFn: () => {
      if (!token) throw new Error('Sign in first to complete checkout.')
      trackFunnelEvent('checkout_started', { valueCents: subtotalCents })
      const idempotencyKey = `web-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`
      return apiRequest<CheckoutResponse>('/api/v1/checkouts', {
        method: 'POST',
        token,
        headers: { 'Idempotency-Key': idempotencyKey },
        body: JSON.stringify({
          items: items.map((e) => ({
            product_id: e.product.id,
            variant_id: e.variant?.id,
            quantity: e.quantity,
          })),
          coupon_code: couponCode.trim() || undefined,
          use_wallet: useWallet,
          payment_mode: paymentMode,
          shipping_method: shippingMethod,
          buyer_note: buyerNote.trim() || undefined,
          gift_wrap: giftWrap,
          simulate_payment_failure: simulateFailure,
        }),
      })
    },
    onSuccess: (res) => {
      setLastCheckout(res)
      setCheckoutStep(3)
      setErrorMsg(null)
      onClear()
      notifyToast({
        title:
          res.payment_status === 'pending'
            ? 'Payment Intent Created'
            : 'Checkout Completed',
        subtitle: `${(res.total_cents / 100).toLocaleString()} ${res.currency} across ${res.orders.length} order(s)`,
      })
      void queryClient.invalidateQueries({ queryKey: ['products'] })
      void queryClient.invalidateQueries({ queryKey: ['my-orders'] })
      void queryClient.invalidateQueries({ queryKey: ['seller-orders'] })
      void queryClient.invalidateQueries({ queryKey: ['notifications'] })
      void queryClient.invalidateQueries({ queryKey: ['outbox'] })
      void queryClient.invalidateQueries({ queryKey: ['wallet'] })
    },
    onError: (err: Error) => {
      setErrorMsg(err.message)
      notifyToast({ title: 'Checkout Failed', subtitle: err.message, tone: 'error' })
    },
  })

  const shareCartMutation = useMutation({
    mutationFn: () => {
      if (!token) throw new Error('Sign in first to share your cart.')
      return apiRequest<{ code: string; expires_at: string }>('/api/v1/cart/share', {
        method: 'POST',
        token,
        body: JSON.stringify({
          items: items.map((e) => ({
            product_id: e.product.id,
            variant_id: e.variant?.id,
            quantity: e.quantity,
          })),
        }),
      })
    },
    onSuccess: (res) => {
      const shareUrl = `${window.location.origin}/?tab=cart&shared_cart=${res.code}`
      void navigator.clipboard?.writeText(shareUrl)
      notifyToast({
        title: `Cart Shared (${res.code})`,
        subtitle: 'Shareable 7-day link copied to clipboard',
      })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Share Failed', subtitle: e.message, tone: 'error' }),
  })

  const simulatePayment = useMutation({
    mutationFn: ({ intentId, outcome }: { intentId: string; outcome: 'succeeded' | 'failed' }) =>
      apiRequest<{ status: string; already_processed: boolean }>(
        `/api/v1/dev/payments/${intentId}/simulate`,
        {
          method: 'POST',
          token,
          body: JSON.stringify({ outcome }),
        },
      ),
    onSuccess: (res) => {
      setLastCheckout((prev) =>
        prev ? { ...prev, payment_status: res.status === 'succeeded' ? 'paid' : 'failed' } : prev,
      )
      notifyToast({
        title: `Payment ${res.status.toUpperCase()}`,
        subtitle:
          res.status === 'succeeded'
            ? 'Signed webhook confirmed order payment'
            : 'Reserved stock restored automatically',
        tone: res.status === 'succeeded' ? 'success' : 'info',
      })
      void queryClient.invalidateQueries({ queryKey: ['my-orders'] })
      void queryClient.invalidateQueries({ queryKey: ['products'] })
    },
    onError: (err: Error) => {
      notifyToast({ title: 'Simulation Failed', subtitle: err.message, tone: 'error' })
    },
  })

  return (
    <div className="space-y-4">
      <ol className="flex flex-wrap items-center gap-2 rounded-xl border border-slate-800 bg-slate-900/60 px-4 py-2.5 text-xs">
        {[
          { step: 1 as const, label: '1. Review Cart & Coupon' },
          { step: 2 as const, label: '2. Shipping & Payment' },
          { step: 3 as const, label: '3. Confirmation & Receipt' },
        ].map((s) => (
          <li key={s.step}>
            <button
              type="button"
              onClick={() => setCheckoutStep(s.step)}
              className={`rounded-full px-3 py-1 font-medium transition ${
                checkoutStep === s.step
                  ? 'bg-emerald-500/20 text-emerald-300 ring-1 ring-emerald-500/40'
                  : checkoutStep > s.step
                    ? 'bg-slate-800 text-emerald-400'
                    : 'bg-slate-950 text-slate-400 hover:text-slate-200'
              }`}
            >
              {s.label}
            </button>
          </li>
        ))}
      </ol>

      <div className="grid gap-6 lg:grid-cols-3">
      <div className="space-y-3 lg:col-span-2">
        {lastCheckout && (
          <div className="rounded-xl border border-emerald-700 bg-emerald-950/50 p-4 text-sm text-emerald-200">
            <div className="mb-1 flex items-center gap-2 font-semibold">
              <CheckCircle2 className="h-4 w-4 text-emerald-400" />
              {lastCheckout.payment_status === 'pending'
                ? `Payment Intent Created (${lastCheckout.payment_intent_id?.slice(0, 8)})`
                : `Checkout Paid & Split Across ${lastCheckout.orders.length} Shop Order(s)`}
            </div>
            <p className="text-xs text-emerald-300/90">
              Total: {formatDisplayPrice(lastCheckout.total_cents, currency, rates)}
              {lastCheckout.discount_cents > 0
                ? ` (Saved ${formatDisplayPrice(lastCheckout.discount_cents, currency, rates)} with ${lastCheckout.coupon_code})`
                : ''}
              {lastCheckout.payment_status === 'pending'
                ? ' · Awaiting signed webhook confirmation (/api/v1/webhooks/payments).'
                : ' · Kafka Outbox event enqueued!'}
            </p>
            {lastCheckout.payment_status === 'pending' && lastCheckout.payment_intent_id && (
              <div className="mt-3 flex flex-wrap gap-2">
                <button
                  type="button"
                  disabled={simulatePayment.isPending}
                  onClick={() =>
                    simulatePayment.mutate({
                      intentId: lastCheckout.payment_intent_id!,
                      outcome: 'succeeded',
                    })
                  }
                  className="rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400"
                >
                  Simulate Payment Succeeded (HMAC)
                </button>
                <button
                  type="button"
                  disabled={simulatePayment.isPending}
                  onClick={() =>
                    simulatePayment.mutate({
                      intentId: lastCheckout.payment_intent_id!,
                      outcome: 'failed',
                    })
                  }
                  className="rounded-lg border border-rose-500/40 bg-rose-500/15 px-3 py-1.5 text-xs font-semibold text-rose-300 hover:bg-rose-500/25"
                >
                  Simulate Payment Failed (Release Stock)
                </button>
              </div>
            )}
          </div>
        )}

        {items.length === 0 ? (
          <div className="rounded-xl border border-slate-800 bg-slate-900/50 p-10 text-center text-sm text-slate-400 space-y-3">
            <ShoppingCart className="mx-auto h-8 w-8 text-slate-600" />
            <p>Your cart is empty. Add products from the Catalog tab.</p>
            {onBrowseCatalog && (
              <button
                type="button"
                onClick={onBrowseCatalog}
                className="rounded-lg bg-emerald-500 px-4 py-2 text-xs font-semibold text-slate-950 hover:bg-emerald-400"
              >
                Explore 2,000+ Products
              </button>
            )}
          </div>
        ) : (
          items.map(({ product, variant, quantity }) => {
            const key = cartLineKey(product.id, variant?.id)
            const unitPrice = variant?.price_cents ?? product.price_cents
            const availStock = variant?.stock ?? product.stock
            return (
              <div
                key={key}
                className="flex items-center justify-between gap-4 rounded-xl border border-slate-800 bg-slate-900/60 p-4"
              >
                <div>
                  <div className="flex flex-wrap items-center gap-2">
                    <p className="font-medium text-slate-100">{product.title}</p>
                    {variant && (
                      <span className="rounded bg-violet-500/20 px-2 py-0.5 text-[11px] font-medium text-violet-300">
                        {variant.label} ({variant.sku})
                      </span>
                    )}
                  </div>
                  <p className="text-xs text-slate-400">
                    {(unitPrice / 100).toLocaleString()} {product.currency} each ·
                    Stock {availStock}
                  </p>
                </div>
                <div className="flex items-center gap-3">
                  <button
                    type="button"
                    onClick={() => onUpdateQty(key, -1)}
                    className="rounded-lg border border-slate-700 p-1.5 hover:bg-slate-800"
                  >
                    <Minus className="h-3.5 w-3.5" />
                  </button>
                  <span className="w-6 text-center text-sm font-semibold">{quantity}</span>
                  <button
                    type="button"
                    onClick={() => onUpdateQty(key, 1)}
                    className="rounded-lg border border-slate-700 p-1.5 hover:bg-slate-800"
                  >
                    <Plus className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            )
          })
        )}
      </div>

      <div className="h-fit space-y-4 rounded-xl border border-slate-800 bg-slate-900/60 p-5 lg:sticky lg:top-6">
        <div className="flex items-center justify-between">
          <h3 className="text-base font-semibold">Order Summary</h3>
          {items.length > 0 && token && (
            <button
              type="button"
              disabled={shareCartMutation.isPending}
              onClick={() => shareCartMutation.mutate()}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-[11px] text-sky-300 hover:border-sky-500"
            >
              <Share2 className="h-3 w-3" />
              Share Cart
            </button>
          )}
        </div>
        <div className="space-y-1.5 text-sm">
          <div className="flex justify-between text-slate-400">
            <span>Shops in checkout</span>
            <span>{distinctShops}</span>
          </div>
          <div className="flex justify-between text-slate-200">
            <span>Subtotal</span>
            <span className="font-mono font-bold text-emerald-400">
              {formatDisplayPrice(subtotalCents, currency, rates)}
            </span>
          </div>
        </div>

        <div className="space-y-1.5">
          <label className="text-xs text-slate-400">Shipping Method</label>
          <Select
            ariaLabel="Shipping Method"
            size="sm"
            className="w-full"
            value={shippingMethod}
            onChange={(v) => setShippingMethod(v as 'standard' | 'express')}
            options={[
              { value: 'standard', label: 'Standard Shipping (Free over 1,000 THB)' },
              { value: 'express', label: 'Express Shipping (+120 THB / shop)' },
            ]}
          />
        </div>

        <div className="space-y-1.5">
          <label className="flex items-center gap-1.5 text-xs text-slate-400">
            <Tag className="h-3.5 w-3.5 text-violet-400" />
            Promo Coupon (WELCOME10 or TECH15)
          </label>
          <input
            value={couponCode}
            onChange={(e) => setCouponCode(e.target.value)}
            placeholder="WELCOME10"
            className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm uppercase"
          />
        </div>

        <div className="space-y-1.5">
          <label className="text-xs text-slate-400">Payment Mode</label>
          <Select
            ariaLabel="Payment Mode"
            size="sm"
            className="w-full"
            value={paymentMode}
            onChange={(v) => setPaymentMode(v as 'instant' | 'intent')}
            options={[
              { value: 'instant', label: 'Instant Capture (Demo)' },
              { value: 'intent', label: 'Async Payment Intent + Signed Webhook' },
            ]}
          />
        </div>

        <div className="space-y-1.5">
          <label className="text-xs text-slate-400">Gift / Delivery Note (Optional)</label>
          <input
            value={buyerNote}
            onChange={(e) => setBuyerNote(e.target.value)}
            placeholder="e.g. Leave at lobby, gift wrap please..."
            className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs"
          />
        </div>

        <label className="flex items-center gap-2 text-xs text-slate-300">
          <input
            type="checkbox"
            checked={giftWrap}
            onChange={(e) => setGiftWrap(e.target.checked)}
          />
          Add Gift Wrapping (+35 THB per shop order)
        </label>

        <label className="flex items-center gap-2 text-xs text-slate-300">
          <input
            type="checkbox"
            checked={useWallet}
            onChange={(e) => setUseWallet(e.target.checked)}
          />
          Apply Wallet Credits (auto-deducts available THB balance)
        </label>

        <label className="flex items-center gap-2 text-xs text-slate-400">
          <input
            type="checkbox"
            checked={simulateFailure}
            onChange={(e) => setSimulateFailure(e.target.checked)}
          />
          Simulate payment failure (verifies atomic DB rollback)
        </label>

        {errorMsg && <p className="text-xs text-rose-400">{errorMsg}</p>}

        <button
          type="button"
          disabled={items.length === 0 || checkoutMutation.isPending}
          onClick={() => checkoutMutation.mutate()}
          className="w-full rounded-lg bg-emerald-500 px-4 py-2.5 text-sm font-semibold text-slate-950 hover:bg-emerald-400 disabled:opacity-50"
        >
          {checkoutMutation.isPending
            ? 'Processing Transaction...'
            : paymentMode === 'intent'
              ? 'Create Payment Intent'
              : 'Pay & Split Per-Shop Orders'}
        </button>
      </div>
      </div>
    </div>
  )
}
