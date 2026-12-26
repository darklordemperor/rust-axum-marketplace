import { useMutation, useQueryClient } from '@tanstack/react-query'
import { CheckCircle2, Minus, Plus, ShoppingCart, Tag } from 'lucide-react'
import { useState } from 'react'

import {
  type CheckoutResponse,
  type ProductSummary,
  apiRequest,
} from '../lib/api'

export interface CartItem {
  product: ProductSummary
  quantity: number
}

interface Props {
  token: string | null
  items: CartItem[]
  onUpdateQty: (productId: string, delta: number) => void
  onClear: () => void
}

export function CartView({ token, items, onUpdateQty, onClear }: Props) {
  const queryClient = useQueryClient()
  const [couponCode, setCouponCode] = useState('WELCOME10')
  const [useWallet, setUseWallet] = useState(false)
  const [simulateFailure, setSimulateFailure] = useState(false)
  const [lastCheckout, setLastCheckout] = useState<CheckoutResponse | null>(null)
  const [errorMsg, setErrorMsg] = useState<string | null>(null)

  const subtotalCents = items.reduce(
    (sum, e) => sum + e.product.price_cents * e.quantity,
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
            quantity: e.quantity,
          })),
          coupon_code: couponCode.trim() || undefined,
          use_wallet: useWallet,
          simulate_payment_failure: simulateFailure,
        }),
      })
    },
    onSuccess: (res) => {
      setLastCheckout(res)
      setErrorMsg(null)
      onClear()
      void queryClient.invalidateQueries({ queryKey: ['products'] })
      void queryClient.invalidateQueries({ queryKey: ['my-orders'] })
      void queryClient.invalidateQueries({ queryKey: ['seller-orders'] })
      void queryClient.invalidateQueries({ queryKey: ['notifications'] })
      void queryClient.invalidateQueries({ queryKey: ['outbox'] })
    },
    onError: (err: Error) => {
      setErrorMsg(err.message)
    },
  })

  return (
    <div className="grid gap-6 lg:grid-cols-3">
      <div className="space-y-3 lg:col-span-2">
        {lastCheckout && (
          <div className="rounded-xl border border-emerald-700 bg-emerald-950/50 p-4 text-sm text-emerald-200">
            <div className="mb-1 flex items-center gap-2 font-semibold">
              <CheckCircle2 className="h-4 w-4 text-emerald-400" />
              Checkout Paid &amp; Split Across {lastCheckout.orders.length} Shop Order(s)
            </div>
            <p className="text-xs text-emerald-300/90">
              Total paid: {(lastCheckout.total_cents / 100).toLocaleString()}{' '}
              {lastCheckout.currency}
              {lastCheckout.discount_cents > 0
                ? ` (Saved ${(lastCheckout.discount_cents / 100).toLocaleString()} with ${lastCheckout.coupon_code})`
                : ''}
              · Kafka Outbox event enqueued!
            </p>
          </div>
        )}

        {items.length === 0 ? (
          <div className="rounded-xl border border-slate-800 bg-slate-900/50 p-10 text-center text-sm text-slate-400">
            <ShoppingCart className="mx-auto mb-2 h-8 w-8 text-slate-600" />
            Your cart is empty. Add products from the Catalog tab.
          </div>
        ) : (
          items.map(({ product, quantity }) => (
            <div
              key={product.id}
              className="flex items-center justify-between gap-4 rounded-xl border border-slate-800 bg-slate-900/60 p-4"
            >
              <div>
                <p className="font-medium text-slate-100">{product.title}</p>
                <p className="text-xs text-slate-400">
                  {(product.price_cents / 100).toLocaleString()} {product.currency} each ·
                  Stock {product.stock}
                </p>
              </div>
              <div className="flex items-center gap-3">
                <button
                  type="button"
                  onClick={() => onUpdateQty(product.id, -1)}
                  className="rounded-lg border border-slate-700 p-1.5 hover:bg-slate-800"
                >
                  <Minus className="h-3.5 w-3.5" />
                </button>
                <span className="w-6 text-center text-sm font-semibold">{quantity}</span>
                <button
                  type="button"
                  onClick={() => onUpdateQty(product.id, 1)}
                  className="rounded-lg border border-slate-700 p-1.5 hover:bg-slate-800"
                >
                  <Plus className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
          ))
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
            : 'Pay & Split Per-Shop Orders'}
        </button>
      </div>
    </div>
  )
}
