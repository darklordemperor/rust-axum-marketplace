import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { BadgeCheck, Heart, Link2, Package, Star, Store, Truck, Users, X } from 'lucide-react'
import { useState } from 'react'

import { apiRequest } from '../lib/api'
import { type DisplayCurrency, formatDisplayPrice } from '../lib/i18n'
import { notifyToast } from '../lib/toast'
import { CardListSkeleton } from './Skeleton'

interface ShopStorefrontDto {
  shop: {
    id: string
    name: string
    slug: string
    description: string
    status: string
    is_verified?: boolean
  }
  follower_count: number
  product_count: number
  average_rating: number
  shipping_profile: {
    standard_fee_cents: number
    express_fee_cents: number
    free_shipping_threshold_cents: number
  }
}

interface Props {
  slug: string
  token: string | null
  currency: DisplayCurrency
  rates: Record<string, number>
  onClose: () => void
  onFilterShop: (shopId: string) => void
}

export function ShopStorefrontModal({
  slug,
  token,
  currency,
  rates,
  onClose,
  onFilterShop,
}: Props) {
  const queryClient = useQueryClient()
  const [following, setFollowing] = useState(false)

  const storefront = useQuery({
    queryKey: ['shop-storefront', slug],
    queryFn: () => apiRequest<ShopStorefrontDto>(`/api/v1/shops/${slug}`),
  })

  const toggleFollow = useMutation({
    mutationFn: () => {
      if (!token || !storefront.data) throw new Error('Sign in first to follow a shop.')
      return apiRequest<void>(`/api/v1/shops/${storefront.data.shop.id}/follow`, {
        method: following ? 'DELETE' : 'POST',
        token,
      })
    },
    onSuccess: () => {
      const next = !following
      setFollowing(next)
      notifyToast({
        title: next ? 'Shop Followed' : 'Unfollowed Shop',
        subtitle: storefront.data?.shop.name,
        tone: next ? 'success' : 'info',
      })
      void queryClient.invalidateQueries({ queryKey: ['shop-storefront', slug] })
    },
    onError: (err: Error) => {
      notifyToast({ title: 'Follow Failed', subtitle: err.message, tone: 'error' })
    },
  })

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
      <div
        role="dialog"
        aria-modal="true"
        aria-label={storefront.data?.shop.name ?? 'Shop Storefront'}
        className="w-full max-w-lg rounded-2xl border border-slate-700 bg-slate-900 p-6 shadow-2xl"
      >
        <div className="mb-4 flex items-start justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <Store className="h-5 w-5 text-emerald-400" />
            <div>
              <h3 className="flex items-center gap-1.5 text-base font-bold text-slate-100">
                {storefront.data?.shop.name ?? 'Loading Storefront...'}
                {storefront.data?.shop.is_verified && (
                  <span className="inline-flex items-center gap-0.5 rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold text-emerald-300">
                    <BadgeCheck className="h-3 w-3" />
                    Verified
                  </span>
                )}
              </h3>
              <p className="text-xs text-slate-400">/{slug}</p>
            </div>
          </div>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => {
                const url = `${window.location.origin}/?tab=catalog&shop=${encodeURIComponent(slug)}`
                void navigator.clipboard?.writeText(url)
                notifyToast({ title: 'Shop Link Copied', subtitle: url, tone: 'info' })
              }}
              title="Copy shareable shop link"
              className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-emerald-300"
            >
              <Link2 className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {storefront.isLoading ? (
          <CardListSkeleton rows={3} />
        ) : storefront.data ? (
          <div className="space-y-4">
            <p className="text-sm text-slate-300">
              {storefront.data.shop.description || 'Verified marketplace merchant.'}
            </p>

            <div className="grid grid-cols-3 gap-2.5 text-center">
              <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3">
                <Users className="mx-auto mb-1 h-4 w-4 text-sky-400" />
                <p className="font-mono text-base font-bold text-slate-100">
                  {storefront.data.follower_count}
                </p>
                <p className="text-[11px] text-slate-400">Followers</p>
              </div>
              <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3">
                <Package className="mx-auto mb-1 h-4 w-4 text-emerald-400" />
                <p className="font-mono text-base font-bold text-slate-100">
                  {storefront.data.product_count}
                </p>
                <p className="text-[11px] text-slate-400">Products</p>
              </div>
              <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3">
                <Star className="mx-auto mb-1 h-4 w-4 fill-amber-400 text-amber-400" />
                <p className="font-mono text-base font-bold text-slate-100">
                  {storefront.data.average_rating.toFixed(1)}
                </p>
                <p className="text-[11px] text-slate-400">Avg Rating</p>
              </div>
            </div>

            <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3.5 text-xs text-slate-300 space-y-1">
              <p className="flex items-center gap-1.5 font-semibold text-slate-200">
                <Truck className="h-3.5 w-3.5 text-emerald-400" />
                Shipping Rates
              </p>
              <p>
                Standard:{' '}
                <span className="font-mono text-emerald-300">
                  {formatDisplayPrice(
                    storefront.data.shipping_profile.standard_fee_cents,
                    currency,
                    rates,
                  )}
                </span>{' '}
                · Express:{' '}
                <span className="font-mono text-amber-300">
                  {formatDisplayPrice(
                    storefront.data.shipping_profile.express_fee_cents,
                    currency,
                    rates,
                  )}
                </span>
              </p>
              <p className="text-slate-400">
                Free standard shipping on orders over{' '}
                {formatDisplayPrice(
                  storefront.data.shipping_profile.free_shipping_threshold_cents,
                  currency,
                  rates,
                )}
              </p>
            </div>

            <div className="flex gap-2.5">
              <button
                type="button"
                onClick={() => toggleFollow.mutate()}
                disabled={toggleFollow.isPending}
                className={`inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg px-4 py-2 text-xs font-semibold transition ${
                  following
                    ? 'border border-rose-500/40 bg-rose-500/15 text-rose-300'
                    : 'bg-emerald-500 text-slate-950 hover:bg-emerald-400'
                }`}
              >
                <Heart className={`h-3.5 w-3.5 ${following ? 'fill-rose-400' : ''}`} />
                {following ? 'Following' : 'Follow Shop'}
              </button>
              <button
                type="button"
                onClick={() => {
                  onFilterShop(storefront.data.shop.id)
                  onClose()
                }}
                className="flex-1 rounded-lg border border-slate-700 px-4 py-2 text-xs font-semibold text-slate-200 hover:bg-slate-800"
              >
                Browse Shop Products
              </button>
            </div>
          </div>
        ) : (
          <p className="text-xs text-rose-400">Could not load shop storefront.</p>
        )}
      </div>
    </div>
  )
}
