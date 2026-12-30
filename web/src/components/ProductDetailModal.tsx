import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Link2, X } from 'lucide-react'
import { useEffect, useState } from 'react'

import { ProductBuyerTools } from '../features/product/ProductBuyerTools'
import { ProductQaAndRelated } from '../features/product/ProductQaAndRelated'
import { ProductReviewsSection } from '../features/product/ProductReviewsSection'
import { ProductTrustAndSpecs } from '../features/product/ProductTrustAndSpecs'
import { type ProductSummary, type ProductVariantDto, apiRequest } from '../lib/api'
import { queryKeys } from '../lib/queryKeys'
import { notifyToast } from '../lib/toast'

interface Props {
  product: ProductSummary
  token: string | null
  onClose: () => void
  onAddToCart: (p: ProductSummary, variant?: ProductVariantDto) => void
}

export function ProductDetailModal({ product, token, onClose, onAddToCart }: Props) {
  const queryClient = useQueryClient()
  const [selectedVariantId, setSelectedVariantId] = useState<string | null>(null)
  const [activeImageUrl, setActiveImageUrl] = useState<string | null>(null)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])

  const variants = useQuery({
    queryKey: queryKeys.product.variants(product.id),
    queryFn: () =>
      apiRequest<ProductVariantDto[]>(`/api/v1/products/${product.id}/variants`),
  })

  const gallery = useQuery({
    queryKey: queryKeys.product.images(product.id),
    queryFn: () =>
      apiRequest<{ id: string; url: string; alt_text: string; is_primary: boolean }[]>(
        `/api/v1/products/${product.id}/images`,
      ),
  })

  const priceTiers = useQuery({
    queryKey: queryKeys.product.priceTiers(product.id),
    queryFn: () =>
      apiRequest<{ id: string; min_qty: number; unit_price_cents: number }[]>(
        `/api/v1/products/${product.id}/price-tiers`,
      ),
  })

  const restockStatus = useQuery({
    queryKey: queryKeys.product.restockStatus(product.id, token),
    queryFn: () =>
      apiRequest<{ product_id: string; subscribed: boolean; subscriber_count: number }>(
        `/api/v1/products/${product.id}/notify-stock`,
        { token },
      ),
    enabled: Boolean(token) && product.stock === 0,
  })

  const notifyStock = useMutation({
    mutationFn: () =>
      apiRequest<void>(`/api/v1/products/${product.id}/notify-stock`, {
        method: restockStatus.data?.subscribed ? 'DELETE' : 'POST',
        token,
      }),
    onSuccess: () => {
      const wasSub = restockStatus.data?.subscribed
      notifyToast({
        title: wasSub ? 'Waitlist Removed' : 'Waitlist Subscribed',
        subtitle: wasSub
          ? 'You will no longer receive restock alerts for this item.'
          : 'We will notify you when back in stock!',
      })
      void queryClient.invalidateQueries({
        queryKey: queryKeys.product.restockStatus(product.id, token),
      })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Waitlist Error', subtitle: e.message, tone: 'error' }),
  })

  const allImages = [
    ...(product.image_url ? [{ id: 'cover', url: product.image_url, alt_text: product.title }] : []),
    ...(gallery.data ?? []).filter((g) => g.url !== product.image_url),
  ]
  const currentHeroImage = activeImageUrl ?? allImages[0]?.url ?? null

  const selectedVariant =
    variants.data?.find((v) => v.id === selectedVariantId) ?? variants.data?.[0] ?? undefined
  const displayPriceCents = selectedVariant?.price_cents ?? product.price_cents
  const displayStock = selectedVariant?.stock ?? product.stock

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
      <div
        role="dialog"
        aria-modal="true"
        aria-label={product.title}
        className="max-h-[90vh] w-full max-w-2xl overflow-y-auto rounded-2xl border border-slate-700 bg-slate-900 p-6 shadow-2xl"
      >
        <div className="mb-4 flex items-start justify-between gap-4">
          <div>
            <h3 className="text-lg font-semibold text-slate-100">{product.title}</h3>
            <p className="text-xs text-slate-400">/{product.slug}</p>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                const url = `${window.location.origin}/?product=${product.id}`
                void navigator.clipboard?.writeText(url)
                notifyToast({ title: 'Product Link Copied', subtitle: url, tone: 'info' })
              }}
              aria-label="Copy product link"
              className="rounded-lg border border-slate-700 p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
            >
              <Link2 className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label="Close product details"
              className="rounded-lg border border-slate-700 p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {currentHeroImage && (
          <div className="mb-4 space-y-2">
            <img
              src={currentHeroImage}
              alt={product.title}
              className="h-56 w-full rounded-xl border border-slate-800 object-cover"
            />
            {allImages.length > 1 && (
              <div className="flex gap-2 overflow-x-auto pb-1">
                {allImages.map((img) => (
                  <button
                    key={img.id}
                    type="button"
                    onClick={() => setActiveImageUrl(img.url)}
                    className={`h-14 w-14 shrink-0 overflow-hidden rounded-lg border ${
                      currentHeroImage === img.url ? 'border-emerald-400' : 'border-slate-700'
                    }`}
                  >
                    <img src={img.url} alt={img.alt_text} className="h-full w-full object-cover" />
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        <p className="mb-4 text-sm text-slate-300">{product.description}</p>

        <ProductTrustAndSpecs
          product={product}
          token={token}
          onAddToCart={(p) => onAddToCart(p)}
        />

        <ProductBuyerTools product={product} displayStock={displayStock} token={token} />

        {priceTiers.data && priceTiers.data.length > 0 && (
          <div className="mb-4 rounded-xl border border-emerald-900/50 bg-emerald-950/20 p-3">
            <p className="mb-1.5 text-xs font-semibold text-emerald-300">
              Wholesale / Bulk Tier Pricing
            </p>
            <div className="flex flex-wrap gap-2">
              {priceTiers.data.map((tier) => (
                <span
                  key={tier.id}
                  className="rounded-lg border border-emerald-700/40 bg-slate-950 px-2.5 py-1 font-mono text-xs text-emerald-200"
                >
                  {tier.min_qty}+ units → {(tier.unit_price_cents / 100).toLocaleString()}{' '}
                  {product.currency}/ea
                </span>
              ))}
            </div>
          </div>
        )}

        {variants.data && variants.data.length > 0 && (
          <div className="mb-4 space-y-2">
            <p className="text-xs font-medium text-slate-400">Select Variant / SKU</p>
            <div className="flex flex-wrap gap-2">
              {variants.data.map((v) => {
                const active = selectedVariant?.id === v.id
                return (
                  <button
                    key={v.id}
                    type="button"
                    onClick={() => setSelectedVariantId(v.id)}
                    className={`rounded-lg border px-3 py-1.5 text-xs transition ${
                      active
                        ? 'border-emerald-500 bg-emerald-500/15 text-emerald-300'
                        : 'border-slate-700 bg-slate-950 text-slate-300 hover:border-slate-500'
                    }`}
                  >
                    <span className="font-semibold">{v.label}</span>
                    <span className="ml-1.5 font-mono text-[11px] text-slate-400">
                      ({(v.price_cents / 100).toLocaleString()} {product.currency} · {v.stock} left)
                    </span>
                  </button>
                )
              })}
            </div>
          </div>
        )}

        <div className="mb-6 flex items-center justify-between rounded-xl border border-slate-800 bg-slate-950/60 p-4">
          <div>
            <p className="font-mono text-xl font-bold text-emerald-400">
              {(displayPriceCents / 100).toLocaleString()} {product.currency}
            </p>
            <p className="text-xs text-slate-400">
              Stock available: {displayStock}
              {selectedVariant ? ` · SKU ${selectedVariant.sku}` : ''}
            </p>
          </div>
          {displayStock === 0 && token ? (
            <button
              type="button"
              onClick={() => notifyStock.mutate()}
              disabled={notifyStock.isPending}
              className="rounded-lg border border-amber-500/40 bg-amber-500/15 px-4 py-2 text-sm font-semibold text-amber-300 hover:bg-amber-500/25"
            >
              {restockStatus.data?.subscribed
                ? `✓ Alert Armed (${restockStatus.data.subscriber_count} waiting)`
                : 'Notify Me When Available'}
            </button>
          ) : (
            <button
              type="button"
              disabled={displayStock === 0}
              onClick={() => {
                onAddToCart(product, selectedVariant)
                onClose()
              }}
              className="rounded-lg bg-emerald-500 px-4 py-2 text-sm font-semibold text-slate-950 hover:bg-emerald-400 disabled:opacity-50"
            >
              {displayStock === 0 ? 'Sold Out' : 'Add to Cart'}
            </button>
          )}
        </div>

        <ProductReviewsSection productId={product.id} token={token} />
        <ProductQaAndRelated
          productId={product.id}
          token={token}
          onAddToCart={(p) => onAddToCart(p)}
        />
      </div>
    </div>
  )
}
