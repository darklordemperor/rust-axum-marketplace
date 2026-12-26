import { useMutation, useQueryClient } from '@tanstack/react-query'
import { CheckCircle2, Minus, Plus, ShoppingCart, Tag } from 'lucide-react'
import { useState } from 'react'

import {
  type CheckoutResponse,
  apiRequest,
} from '../lib/api'
import { type CartItem, cartLineKey } from '../lib/cart'
import { notifyToast } from '../lib/toast'
import { Select } from './Select'

interface Props {
  token: string | null
  items: CartItem[]
  onUpdateQty: (lineKey: string, delta: number) => void
  onClear: () => void
}

export function CartView({ token, items, onUpdateQty, onClear }: Props) {
  const queryClient = useQueryClient()
  const [couponCode, setCouponCode] = useState('WELCOME10')
  const [useWallet, setUseWallet] = useState(false)
  const [paymentMode, setPaymentMode] = useState<'instant' | 'intent'>('instant')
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
          simulate_payment_failure: simulateFailure,
        }),
      })
    },
    onSuccess: (res) => {
      setLastCheckout(res)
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

  return (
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
              Total: {(lastCheckout.total_cents / 100).toLocaleString()}{' '}
              {lastCheckout.currency}
              {lastCheckout.discount_cents > 0
                ? ` (Saved ${(lastCheckout.discount_cents / 100).toLocaleString()} with ${lastCheckout.coupon_code})`
                : ''}
              {lastCheckout.payment_status === 'pending'
                ? ' · Awaiting signed webhook confirmation (/api/v1/webhooks/payments).'
                : ' · Kafka Outbox event enqueued!'}
            </p>
          </div>
        )}

        {items.length === 0 ? (
          <div className="rounded-xl border border-slate-800 bg-slate-900/50 p-10 text-center text-sm text-slate-400">
            <ShoppingCart className="mx-auto mb-2 h-8 w-8 text-slate-600" />
            Your cart is empty. Add products from the Catalog tab.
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

      <div className="h-fit space-y-4 rounded-xl border border-slate-800 bg-slate-900/60 p-5">
        <h3 className="text-base font-semibold">Order Summary</h3>
        <div className="space-y-1.5 text-sm">
          <div className="flex justify-between text-slate-400">
            <span>Shops in checkout</span>
            <span>{distinctShops}</span>
          </div>
          <div className="flex justify-between text-slate-200">
            <span>Subtotal</span>
            <span className="font-mono font-bold text-emerald-400">
              {(subtotalCents / 100).toLocaleString()} THB
            </span>
          </div>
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
  )
}
