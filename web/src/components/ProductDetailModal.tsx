import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Link2, Star, X } from 'lucide-react'
import { type FormEvent, useEffect, useState } from 'react'

import {
  type ProductReviewsResponse,
  type ProductSummary,
  type ProductVariantDto,
  apiRequest,
} from '../lib/api'
import { notifyToast } from '../lib/toast'
import { CardListSkeleton } from './Skeleton'

interface Props {
  product: ProductSummary
  token: string | null
  onClose: () => void
  onAddToCart: (p: ProductSummary, variant?: ProductVariantDto) => void
}

export function ProductDetailModal({
  product,
  token,
  onClose,
  onAddToCart,
}: Props) {
  const queryClient = useQueryClient()
  const [rating, setRating] = useState(5)
  const [hoverRating, setHoverRating] = useState<number | null>(null)
  const [comment, setComment] = useState('')
  const [questionDraft, setQuestionDraft] = useState('')
  const [targetPriceThb, setTargetPriceThb] = useState(
    String(Math.max(1, Math.floor((product.price_cents * 0.9) / 100))),
  )
  const [errMsg, setErrMsg] = useState<string | null>(null)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])

  const questions = useQuery({
    queryKey: ['product-questions', product.id],
    queryFn: () =>
      apiRequest<
        {
          id: string
          buyer_name: string
          question: string
          answer?: string | null
          created_at: string
        }[]
      >(`/api/v1/products/${product.id}/questions`),
  })

  const priceTiers = useQuery({
    queryKey: ['product-price-tiers', product.id],
    queryFn: () =>
      apiRequest<{ id: string; min_qty: number; unit_price_cents: number }[]>(
        `/api/v1/products/${product.id}/price-tiers`,
      ),
  })

  const setPriceAlert = useMutation({
    mutationFn: () =>
      apiRequest<void>(`/api/v1/products/${product.id}/price-alert`, {
        method: 'POST',
        token,
        body: JSON.stringify({
          target_price_cents: Math.max(100, Math.round(Number(targetPriceThb) * 100)),
        }),
      }),
    onSuccess: () =>
      notifyToast({
        title: 'Price-Drop Alert Armed',
        subtitle: `We will notify you if price drops to ≤ ${targetPriceThb} THB`,
      }),
    onError: (e: Error) =>
      notifyToast({ title: 'Alert Failed', subtitle: e.message, tone: 'error' }),
  })

  const askQuestion = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/products/${product.id}/questions`, {
        method: 'POST',
        token,
        body: JSON.stringify({ question: questionDraft }),
      }),
    onSuccess: () => {
      setQuestionDraft('')
      notifyToast({ title: 'Question Posted', subtitle: 'Merchant will answer soon.' })
      void queryClient.invalidateQueries({ queryKey: ['product-questions', product.id] })
    },
    onError: (e: Error) => notifyToast({ title: 'Question Failed', subtitle: e.message, tone: 'error' }),
  })

  const restockStatus = useQuery({
    queryKey: ['restock-status', product.id, token],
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
      void queryClient.invalidateQueries({ queryKey: ['restock-status', product.id] })
    },
    onError: (e: Error) => notifyToast({ title: 'Waitlist Error', subtitle: e.message, tone: 'error' }),
  })

  const deleteQuestion = useMutation({
    mutationFn: (questionId: string) =>
      apiRequest<void>(`/api/v1/products/${product.id}/questions/${questionId}`, {
        method: 'DELETE',
        token,
      }),
    onSuccess: () => {
      notifyToast({ title: 'Question Deleted', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: ['product-questions', product.id] })
    },
    onError: (e: Error) => notifyToast({ title: 'Delete Failed', subtitle: e.message, tone: 'error' }),
  })
  const [selectedVariantId, setSelectedVariantId] = useState<string | null>(null)
  const [activeImageUrl, setActiveImageUrl] = useState<string | null>(null)
  const [newCollectionName, setNewCollectionName] = useState('')

  const myCollections = useQuery({
    queryKey: ['buyer-collections', token],
    queryFn: () =>
      apiRequest<{ id: string; name: string; item_count: number }[]>('/api/v1/collections', {
        token,
      }),
    enabled: Boolean(token),
  })

  const createCollection = useMutation({
    mutationFn: () =>
      apiRequest<{ id: string; name: string }>('/api/v1/collections', {
        method: 'POST',
        token,
        body: JSON.stringify({ name: newCollectionName.trim() }),
      }),
    onSuccess: (col) => {
      setNewCollectionName('')
      notifyToast({ title: 'Collection Created', subtitle: col.name })
      void queryClient.invalidateQueries({ queryKey: ['buyer-collections'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Collection Error', subtitle: e.message, tone: 'error' }),
  })

  const saveToCollection = useMutation({
    mutationFn: (collectionId: string) =>
      apiRequest<void>(`/api/v1/collections/${collectionId}/items`, {
        method: 'POST',
        token,
        body: JSON.stringify({ product_id: product.id }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Saved to Collection', subtitle: product.title })
      void queryClient.invalidateQueries({ queryKey: ['buyer-collections'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Save Failed', subtitle: e.message, tone: 'error' }),
  })

  const voteHelpful = useMutation({
    mutationFn: (reviewId: string) =>
      apiRequest<{ helpful_count: number }>(`/api/v1/reviews/${reviewId}/helpful`, {
        method: 'POST',
        token,
      }),
    onSuccess: () => {
      notifyToast({ title: 'Marked Helpful', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: ['reviews', product.id] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Vote Failed', subtitle: e.message, tone: 'error' }),
  })

  const priceHistory = useQuery({
    queryKey: ['product-price-history', product.id],
    queryFn: () =>
      apiRequest<
        { id: string; old_price_cents: number; new_price_cents: number; changed_at: string }[]
      >(`/api/v1/products/${product.id}/price-history`),
  })

  const productSpecs = useQuery({
    queryKey: ['product-specs', product.id],
    queryFn: () =>
      apiRequest<{ spec_key: string; spec_value: string }[]>(
        `/api/v1/products/${product.id}/specs`,
      ),
  })

  const sizeGuide = useQuery({
    queryKey: ['product-size-guide', product.id],
    queryFn: () =>
      apiRequest<{ unit: string; rows_json: Record<string, string>[]; notes: string } | null>(
        `/api/v1/products/${product.id}/size-guide`,
      ),
  })

  const careGuide = useQuery({
    queryKey: ['product-care-guide', product.id],
    queryFn: () =>
      apiRequest<{ product_id: string; care_instructions: string }>(
        `/api/v1/products/${product.id}/care-guide`,
      ),
  })

  const restockEta = useQuery({
    queryKey: ['product-restock-eta', product.id],
    queryFn: () =>
      apiRequest<{ product_id: string; restock_eta_date: string | null }>(
        `/api/v1/products/${product.id}/restock-eta`,
      ),
  })

  const buyerNote = useQuery({
    queryKey: ['product-buyer-note', product.id, token],
    queryFn: () =>
      apiRequest<{ note: string } | null>(`/api/v1/products/${product.id}/notes`, { token }),
    enabled: Boolean(token),
  })

  const highlights = useQuery({
    queryKey: ['product-highlights', product.id],
    queryFn: () =>
      apiRequest<{ id: string; bullet_text: string }[]>(
        `/api/v1/products/${product.id}/highlights`,
      ),
  })

  const boxContents = useQuery({
    queryKey: ['product-box-contents', product.id],
    queryFn: () =>
      apiRequest<{ item_name: string; quantity: number }[]>(
        `/api/v1/products/${product.id}/box-contents`,
      ),
  })

  const compliance = useQuery({
    queryKey: ['product-compliance', product.id],
    queryFn: () =>
      apiRequest<{
        brand_name: string
        country_of_origin: string
        warranty_months: number
        max_qty_per_order: number | null
      }>(`/api/v1/products/${product.id}/compliance`),
  })

  const dimensions = useQuery({
    queryKey: ['product-dimensions', product.id],
    queryFn: () =>
      apiRequest<{
        product_id: string
        weight_grams: number
        length_cm: number
        width_cm: number
        height_cm: number
      }>(`/api/v1/products/${product.id}/dimensions`),
  })

  const accessories = useQuery({
    queryKey: ['product-accessories', product.id],
    queryFn: () =>
      apiRequest<
        {
          accessory_product_id: string
          title: string
          slug: string
          price_cents: number
          currency: string
          stock: number
          note: string
        }[]
      >(`/api/v1/products/${product.id}/accessories`),
  })

  const reviewPhotos = useQuery({
    queryKey: ['product-review-photos', product.id],
    queryFn: () =>
      apiRequest<{ id: string; review_id: string; image_url: string; caption: string }[]>(
        `/api/v1/products/${product.id}/reviews/photos`,
      ),
  })

  const shippingAttrs = useQuery({
    queryKey: ['product-shipping-attrs', product.id],
    queryFn: () =>
      apiRequest<{
        product_id: string
        is_fragile: boolean
        requires_cold_chain: boolean
        max_stack_units: number
        handling_notes: string
      }>(`/api/v1/products/${product.id}/shipping-attributes`),
  })

  const safetyNotice = useQuery({
    queryKey: ['product-safety-notice', product.id],
    queryFn: () =>
      apiRequest<{
        product_id: string
        severity: 'info' | 'warning' | 'recall'
        headline: string
        details: string
      } | null>(`/api/v1/products/${product.id}/safety-notice`),
  })

  const certifications = useQuery({
    queryKey: ['product-certifications', product.id],
    queryFn: () =>
      apiRequest<
        {
          id: string
          cert_code: string
          issuer: string
          certificate_number: string
          verified_until: string | null
        }[]
      >(`/api/v1/products/${product.id}/certifications`),
  })

  const documents = useQuery({
    queryKey: ['product-documents', product.id],
    queryFn: () =>
      apiRequest<
        { id: string; doc_type: string; title: string; file_url: string }[]
      >(`/api/v1/products/${product.id}/documents`),
  })

  const reportListingIssue = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/products/${product.id}/report-listing`, {
        method: 'POST',
        token,
        body: JSON.stringify({
          issue_kind: 'inaccurate_description',
          details: 'Flagged from product detail modal for merchant review',
        }),
      }),
    onSuccess: () =>
      notifyToast({
        title: 'Listing Issue Reported',
        subtitle: 'Merchant has been notified to review this product.',
        tone: 'info',
      }),
    onError: (e: Error) =>
      notifyToast({ title: 'Report Failed', subtitle: e.message, tone: 'error' }),
  })

  const [noteDraft, setNoteDraft] = useState('')
  const saveBuyerNote = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/products/${product.id}/notes`, {
        method: 'POST',
        token,
        body: JSON.stringify({ note: noteDraft.trim() }),
      }),
    onSuccess: () => {
      setNoteDraft('')
      notifyToast({ title: 'Private Note Saved', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: ['product-buyer-note', product.id] })
    },
  })

  const upvoteQuestion = useMutation({
    mutationFn: (questionId: string) =>
      apiRequest<{ upvotes: number }>(
        `/api/v1/products/${product.id}/questions/${questionId}/upvote`,
        { method: 'POST', token },
      ),
    onSuccess: (res) => {
      notifyToast({ title: 'Question Upvoted', subtitle: `${res.upvotes} helpful vote(s)`, tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: ['product-questions', product.id] })
    },
    onError: (e: Error) => notifyToast({ title: 'Upvote Failed', subtitle: e.message, tone: 'error' }),
  })

  const variants = useQuery({
    queryKey: ['variants', product.id],
    queryFn: () =>
      apiRequest<ProductVariantDto[]>(`/api/v1/products/${product.id}/variants`),
  })

  const gallery = useQuery({
    queryKey: ['product-images', product.id],
    queryFn: () =>
      apiRequest<{ id: string; url: string; alt_text: string; is_primary: boolean }[]>(
        `/api/v1/products/${product.id}/images`,
      ),
  })

  const related = useQuery({
    queryKey: ['related-products', product.id],
    queryFn: () =>
      apiRequest<ProductSummary[]>(`/api/v1/products/${product.id}/related`),
  })

  const allImages = [
    ...(product.image_url ? [{ id: 'cover', url: product.image_url, alt_text: product.title }] : []),
    ...(gallery.data ?? []).filter((g) => g.url !== product.image_url),
  ]
  const currentHeroImage = activeImageUrl ?? allImages[0]?.url ?? null

  const selectedVariant =
    variants.data?.find((v) => v.id === selectedVariantId) ??
    variants.data?.[0] ??
    undefined
  const displayPriceCents = selectedVariant?.price_cents ?? product.price_cents
  const displayStock = selectedVariant?.stock ?? product.stock

  const reviews = useQuery({
    queryKey: ['reviews', product.id, token],
    queryFn: () =>
      apiRequest<ProductReviewsResponse>(`/api/v1/products/${product.id}/reviews`, {
        token,
      }),
  })

  const reviewMutation = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/products/${product.id}/reviews`, {
        method: 'POST',
        token,
        body: JSON.stringify({ rating, comment }),
      }),
    onSuccess: () => {
      setComment('')
      setErrMsg(null)
      notifyToast({ title: 'Review Submitted', subtitle: `Rated ${rating}/5 stars` })
      void queryClient.invalidateQueries({ queryKey: ['reviews', product.id] })
    },
    onError: (err: Error) => setErrMsg(err.message),
  })

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault()
    reviewMutation.mutate()
  }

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
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => {
                const url = `${window.location.origin}/?product=${encodeURIComponent(product.id)}`
                void navigator.clipboard?.writeText(url)
                notifyToast({ title: 'Product Link Copied', subtitle: product.title, tone: 'info' })
              }}
              title="Copy shareable product link"
              className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-emerald-300"
            >
              <Link2 className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
            >
              <X className="h-5 w-5" />
            </button>
          </div>
        </div>

        {currentHeroImage && (
          <div className="mb-4 space-y-2">
            <img
              src={currentHeroImage}
              alt={product.title}
              className="h-52 w-full rounded-xl object-cover"
            />
            {allImages.length > 1 && (
              <div className="flex gap-2 overflow-x-auto pb-1">
                {allImages.map((img) => (
                  <button
                    key={img.id}
                    type="button"
                    onClick={() => setActiveImageUrl(img.url)}
                    className={`h-12 w-16 shrink-0 overflow-hidden rounded-lg border ${
                      currentHeroImage === img.url
                        ? 'border-emerald-400'
                        : 'border-slate-700 opacity-75 hover:opacity-100'
                    }`}
                  >
                    <img src={img.url} alt={img.alt_text} className="h-full w-full object-cover" />
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        <p className="mb-4 text-sm text-slate-300">
          {product.description || 'No description provided.'}
        </p>

        {productSpecs.data && productSpecs.data.length > 0 && (
          <div className="mb-4 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <p className="mb-2 font-semibold text-slate-200">Technical Specifications</p>
            <dl className="grid grid-cols-2 gap-x-4 gap-y-1.5">
              {productSpecs.data.map((sp) => (
                <div key={sp.spec_key} className="flex justify-between gap-2 border-b border-slate-800/60 pb-1">
                  <dt className="text-slate-400">{sp.spec_key}</dt>
                  <dd className="font-mono text-slate-200">{sp.spec_value}</dd>
                </div>
              ))}
            </dl>
          </div>
        )}

        {sizeGuide.data && (
          <div className="mb-4 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <p className="mb-1 font-semibold text-sky-300">
              Size &amp; Dimension Guide ({sizeGuide.data.unit})
            </p>
            {sizeGuide.data.notes && (
              <p className="text-[11px] text-slate-400">{sizeGuide.data.notes}</p>
            )}
          </div>
        )}

        {careGuide.data?.care_instructions && (
          <div className="mb-4 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <p className="mb-1 font-semibold text-emerald-300">Care &amp; Usage Guide</p>
            <p className="text-[11px] text-slate-300">{careGuide.data.care_instructions}</p>
          </div>
        )}

        {compliance.data &&
          (compliance.data.brand_name ||
            compliance.data.country_of_origin ||
            compliance.data.warranty_months > 0 ||
            compliance.data.max_qty_per_order) && (
            <div className="mb-4 flex flex-wrap gap-2 text-[11px] font-mono">
              {compliance.data.brand_name && (
                <span className="rounded bg-slate-800 px-2 py-0.5 text-slate-200">
                  Brand: {compliance.data.brand_name}
                </span>
              )}
              {compliance.data.country_of_origin && (
                <span className="rounded bg-slate-800 px-2 py-0.5 text-slate-300">
                  Origin: {compliance.data.country_of_origin}
                </span>
              )}
              {compliance.data.warranty_months > 0 && (
                <span className="rounded bg-emerald-500/15 px-2 py-0.5 text-emerald-300">
                  Warranty: {compliance.data.warranty_months} mo
                </span>
              )}
              {compliance.data.max_qty_per_order && (
                <span className="rounded bg-amber-500/15 px-2 py-0.5 text-amber-300">
                  Limit: {compliance.data.max_qty_per_order}/order
                </span>
              )}
            </div>
          )}

        {highlights.data && highlights.data.length > 0 && (
          <div className="mb-4 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <p className="mb-1.5 font-semibold text-slate-200">Key Highlights</p>
            <ul className="list-disc space-y-1 pl-4 text-slate-300">
              {highlights.data.map((h) => (
                <li key={h.id}>{h.bullet_text}</li>
              ))}
            </ul>
          </div>
        )}

        {safetyNotice.data && (
          <div
            className={`mb-4 rounded-xl border p-3 text-xs ${
              safetyNotice.data.severity === 'recall'
                ? 'border-rose-500/60 bg-rose-950/50 text-rose-200'
                : safetyNotice.data.severity === 'warning'
                  ? 'border-amber-500/60 bg-amber-950/40 text-amber-200'
                  : 'border-sky-500/50 bg-sky-950/40 text-sky-200'
            }`}
          >
            <p className="font-semibold uppercase tracking-wide">
              Safety Notice ({safetyNotice.data.severity}): {safetyNotice.data.headline}
            </p>
            {safetyNotice.data.details && (
              <p className="mt-1 opacity-90">{safetyNotice.data.details}</p>
            )}
          </div>
        )}

        {shippingAttrs.data &&
          (shippingAttrs.data.is_fragile ||
            shippingAttrs.data.requires_cold_chain ||
            shippingAttrs.data.handling_notes) && (
            <div className="mb-4 flex flex-wrap items-center gap-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3 font-mono text-[11px]">
              <span className="font-sans font-semibold text-slate-300">Fulfillment Care:</span>
              {shippingAttrs.data.is_fragile && (
                <span className="rounded bg-amber-500/20 px-2 py-0.5 text-amber-300">
                  ⚠ Fragile
                </span>
              )}
              {shippingAttrs.data.requires_cold_chain && (
                <span className="rounded bg-sky-500/20 px-2 py-0.5 text-sky-300">
                  ❄ Cold-Chain Required
                </span>
              )}
              <span className="rounded bg-slate-800 px-2 py-0.5 text-slate-300">
                Max Stack: {shippingAttrs.data.max_stack_units}
              </span>
              {shippingAttrs.data.handling_notes && (
                <span className="font-sans text-slate-400">
                  {shippingAttrs.data.handling_notes}
                </span>
              )}
            </div>
          )}

        {boxContents.data && boxContents.data.length > 0 && (
          <div className="mb-4 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <p className="mb-1.5 font-semibold text-sky-300">What&apos;s in the Box</p>
            <ul className="flex flex-wrap gap-1.5 font-mono text-[11px] text-slate-300">
              {boxContents.data.map((b) => (
                <li key={b.item_name} className="rounded bg-slate-900 px-2 py-0.5">
                  {b.quantity}× {b.item_name}
                </li>
              ))}
            </ul>
          </div>
        )}

        {certifications.data && certifications.data.length > 0 && (
          <div className="mb-4 flex flex-wrap items-center gap-2 rounded-xl border border-emerald-900/50 bg-emerald-950/20 p-3 text-[11px]">
            <span className="font-semibold text-emerald-300">Certifications:</span>
            {certifications.data.map((c) => (
              <span
                key={c.id}
                className="rounded border border-emerald-700/40 bg-slate-950 px-2 py-0.5 font-mono text-emerald-200"
              >
                ✓ {c.cert_code}
                {c.issuer ? ` (${c.issuer})` : ''}
              </span>
            ))}
          </div>
        )}

        {documents.data && documents.data.length > 0 && (
          <div className="mb-4 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <p className="mb-1.5 font-semibold text-slate-200">Manuals &amp; Spec Sheets</p>
            <div className="flex flex-wrap gap-2">
              {documents.data.map((doc) => (
                <a
                  key={doc.id}
                  href={doc.file_url}
                  target="_blank"
                  rel="noreferrer"
                  className="rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 text-[11px] text-sky-300 hover:border-sky-500"
                >
                  [{doc.doc_type}] {doc.title} ↗
                </a>
              ))}
            </div>
          </div>
        )}

        {dimensions.data &&
          (dimensions.data.weight_grams > 0 ||
            dimensions.data.length_cm > 0 ||
            dimensions.data.width_cm > 0 ||
            dimensions.data.height_cm > 0) && (
            <div className="mb-4 flex flex-wrap gap-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3 font-mono text-[11px] text-slate-300">
              <span className="font-sans font-semibold text-slate-200">Dimensions &amp; Weight:</span>
              {dimensions.data.weight_grams > 0 && (
                <span className="rounded bg-slate-900 px-2 py-0.5">
                  {dimensions.data.weight_grams} g
                </span>
              )}
              {(dimensions.data.length_cm > 0 ||
                dimensions.data.width_cm > 0 ||
                dimensions.data.height_cm > 0) && (
                <span className="rounded bg-slate-900 px-2 py-0.5">
                  {dimensions.data.length_cm} × {dimensions.data.width_cm} ×{' '}
                  {dimensions.data.height_cm} cm
                </span>
              )}
            </div>
          )}

        {accessories.data && accessories.data.length > 0 && (
          <div className="mb-4 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <p className="mb-2 font-semibold text-emerald-300">Compatible Accessories</p>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              {accessories.data.map((acc) => (
                <div
                  key={acc.accessory_product_id}
                  className="flex items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-900/70 p-2"
                >
                  <div className="min-w-0">
                    <p className="truncate font-medium text-slate-200">{acc.title}</p>
                    <p className="font-mono text-[11px] text-emerald-400">
                      {(acc.price_cents / 100).toLocaleString()} {acc.currency}
                      {acc.note ? ` · ${acc.note}` : ''}
                    </p>
                  </div>
                  <button
                    type="button"
                    disabled={acc.stock === 0}
                    onClick={() =>
                      onAddToCart({
                        id: acc.accessory_product_id,
                        shop_id: product.shop_id,
                        category_id: product.category_id,
                        title: acc.title,
                        slug: acc.slug,
                        description: acc.note,
                        image_url: null,
                        price_cents: acc.price_cents,
                        currency: acc.currency,
                        stock: acc.stock,
                        is_active: true,
                        created_at: product.created_at,
                      })
                    }
                    className="shrink-0 rounded bg-emerald-500/20 px-2 py-1 text-[11px] font-semibold text-emerald-300 hover:bg-emerald-500/30 disabled:opacity-50"
                  >
                    + Cart
                  </button>
                </div>
              ))}
            </div>
          </div>
        )}

        {token && (
          <div className="mb-3 flex justify-end">
            <button
              type="button"
              disabled={reportListingIssue.isPending}
              onClick={() => reportListingIssue.mutate()}
              className="text-[11px] text-slate-500 underline hover:text-rose-400"
            >
              Report inaccurate product info
            </button>
          </div>
        )}

        {displayStock === 0 && restockEta.data?.restock_eta_date && (
          <p className="mb-3 rounded-lg border border-amber-800/50 bg-amber-950/20 px-3 py-1.5 font-mono text-xs text-amber-300">
            Estimated Restock Date: {restockEta.data.restock_eta_date}
          </p>
        )}

        {token && (
          <div className="mb-4 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs space-y-1.5">
            <p className="font-semibold text-slate-300">
              My Private Note {buyerNote.data?.note ? `— ${buyerNote.data.note}` : ''}
            </p>
            <div className="flex gap-2">
              <input
                value={noteDraft}
                onChange={(e) => setNoteDraft(e.target.value)}
                placeholder="Personal measurement / room fit note..."
                className="flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-xs"
              />
              <button
                type="button"
                disabled={!noteDraft.trim() || saveBuyerNote.isPending}
                onClick={() => saveBuyerNote.mutate()}
                className="rounded bg-slate-700 px-2.5 py-1 text-xs font-semibold text-slate-100 disabled:opacity-40"
              >
                Save
              </button>
            </div>
          </div>
        )}

        {token && (
          <div className="mb-4 flex flex-wrap items-center gap-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <span className="text-slate-300">Alert me if price drops to ≤</span>
            <input
              type="number"
              min="1"
              value={targetPriceThb}
              onChange={(e) => setTargetPriceThb(e.target.value)}
              className="w-24 rounded border border-slate-700 bg-slate-900 px-2 py-1 font-mono text-xs"
            />
            <span className="text-slate-400">THB</span>
            <button
              type="button"
              disabled={setPriceAlert.isPending}
              onClick={() => setPriceAlert.mutate()}
              className="ml-auto rounded-lg bg-sky-500/20 px-3 py-1 font-semibold text-sky-300 hover:bg-sky-500/30"
            >
              Set Price Alert
            </button>
          </div>
        )}

        {priceHistory.data && priceHistory.data.length > 0 && (
          <div className="mb-4 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <p className="mb-1 font-semibold text-slate-200">Recent Price Changes</p>
            <div className="flex flex-wrap gap-2 font-mono text-[11px] text-slate-400">
              {priceHistory.data.slice(0, 4).map((h) => (
                <span key={h.id} className="rounded bg-slate-900 px-2 py-0.5">
                  {(h.old_price_cents / 100).toLocaleString()} →{' '}
                  <strong className="text-emerald-300">
                    {(h.new_price_cents / 100).toLocaleString()}
                  </strong>{' '}
                  {product.currency}
                </span>
              ))}
            </div>
          </div>
        )}

        {token && (
          <div className="mb-4 space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-semibold text-slate-200">Save to Collection</span>
              <div className="flex gap-1.5">
                <input
                  value={newCollectionName}
                  onChange={(e) => setNewCollectionName(e.target.value)}
                  placeholder="New collection (e.g. Desk Setup)"
                  className="rounded border border-slate-700 bg-slate-900 px-2 py-1 text-xs"
                />
                <button
                  type="button"
                  disabled={newCollectionName.trim().length < 2 || createCollection.isPending}
                  onClick={() => createCollection.mutate()}
                  className="rounded bg-emerald-500/20 px-2.5 py-1 font-semibold text-emerald-300 hover:bg-emerald-500/30 disabled:opacity-40"
                >
                  + Create
                </button>
              </div>
            </div>
            {myCollections.data && myCollections.data.length > 0 && (
              <div className="flex flex-wrap gap-1.5">
                {myCollections.data.map((col) => (
                  <button
                    key={col.id}
                    type="button"
                    disabled={saveToCollection.isPending}
                    onClick={() => saveToCollection.mutate(col.id)}
                    className="rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 text-[11px] text-slate-200 hover:border-emerald-500 hover:text-emerald-300"
                  >
                    + {col.name} ({col.item_count})
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        {priceTiers.data && priceTiers.data.length > 0 && (
          <div className="mb-4 rounded-xl border border-emerald-800/50 bg-emerald-950/20 p-3">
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

        <div className="space-y-4 border-t border-slate-800 pt-4">
          <div className="flex items-center justify-between">
            <h4 className="flex items-center gap-2 text-sm font-semibold text-slate-100">
              <Star className="h-4 w-4 fill-amber-400 text-amber-400" />
              Customer Reviews ({reviews.data?.review_count ?? 0})
            </h4>
            {reviews.data && reviews.data.review_count > 0 && (
              <span className="text-xs font-medium text-amber-300">
                Average: {reviews.data.average_rating.toFixed(1)} / 5.0
              </span>
            )}
          </div>

          {!token ? (
            <p className="rounded-lg border border-slate-800 bg-slate-950/40 px-3 py-2 text-xs text-slate-400">
              Sign in after purchasing this product to write a verified review.
            </p>
          ) : reviews.data?.can_review ? (
            <form onSubmit={handleSubmit} className="space-y-3 rounded-xl border border-slate-800 bg-slate-950/60 p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <span className="text-xs font-medium text-slate-300">Your Rating</span>
                  <div
                    className="flex items-center gap-1"
                    onMouseLeave={() => setHoverRating(null)}
                  >
                    {[1, 2, 3, 4, 5].map((star) => {
                      const active = (hoverRating ?? rating) >= star
                      return (
                        <button
                          key={star}
                          type="button"
                          aria-label={`Rate ${star} out of 5`}
                          onMouseEnter={() => setHoverRating(star)}
                          onClick={() => setRating(star)}
                          className="rounded-md p-1 transition hover:scale-110 focus:outline-none focus:ring-2 focus:ring-amber-400/40"
                        >
                          <Star
                            className={`h-5 w-5 transition ${
                              active
                                ? 'fill-amber-400 text-amber-400'
                                : 'text-slate-600 hover:text-amber-300'
                            }`}
                          />
                        </button>
                      )
                    })}
                  </div>
                  <span className="rounded-full bg-amber-400/10 px-2 py-0.5 text-[11px] font-semibold text-amber-300">
                    {hoverRating ?? rating} / 5
                  </span>
                </div>
                <span className="text-[11px] text-slate-400">
                  Verified purchasers only
                </span>
              </div>
              <textarea
                value={comment}
                onChange={(e) => setComment(e.target.value)}
                rows={2}
                placeholder="Share your experience with this product..."
                className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 placeholder:text-slate-500 focus:border-emerald-500 focus:outline-none"
              />
              {errMsg && (
                <p className="rounded-lg border border-rose-500/30 bg-rose-950/40 px-3 py-1.5 text-xs text-rose-300">
                  {errMsg}
                </p>
              )}
              <button
                type="submit"
                disabled={reviewMutation.isPending}
                className="rounded-lg bg-emerald-500 px-4 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400 disabled:opacity-50"
              >
                {reviewMutation.isPending ? 'Saving...' : 'Submit Verified Review'}
              </button>
            </form>
          ) : (
            <p className="rounded-lg border border-slate-800 bg-slate-950/40 px-3 py-2 text-xs text-slate-400">
              Only verified buyers who have purchased this product can submit a review.
            </p>
          )}

          {reviewPhotos.data && reviewPhotos.data.length > 0 && (
            <div className="rounded-xl border border-slate-800 bg-slate-950/50 p-3">
              <p className="mb-2 text-xs font-semibold text-slate-300">
                Customer Review Photos ({reviewPhotos.data.length})
              </p>
              <div className="flex flex-wrap gap-2">
                {reviewPhotos.data.slice(0, 8).map((ph) => (
                  <a
                    key={ph.id}
                    href={ph.image_url}
                    target="_blank"
                    rel="noreferrer"
                    className="group relative h-14 w-14 overflow-hidden rounded-lg border border-slate-700 bg-slate-900"
                    title={ph.caption || 'Review photo'}
                  >
                    <img
                      src={ph.image_url}
                      alt={ph.caption || 'Customer review'}
                      className="h-full w-full object-cover transition group-hover:scale-105"
                    />
                  </a>
                ))}
              </div>
            </div>
          )}

          {reviews.isLoading ? (
            <CardListSkeleton rows={2} />
          ) : (
            <ul className="space-y-2">
              {reviews.data?.items.map((rev) => (
                <li
                  key={rev.id}
                  className="rounded-lg border border-slate-800 bg-slate-950/40 p-3 text-sm"
                >
                  <div className="mb-1 flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <span className="font-medium text-slate-200">{rev.buyer_name}</span>
                      {rev.is_pinned && (
                        <span className="rounded-full bg-amber-500/20 px-2 py-0.5 text-[10px] font-semibold text-amber-300">
                          Pinned
                        </span>
                      )}
                      {rev.verified_purchase && (
                        <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold text-emerald-300">
                          Verified Purchase
                        </span>
                      )}
                    </div>
                    <span className="text-xs font-semibold text-amber-300">
                      {'★'.repeat(rev.rating)}
                      {'☆'.repeat(5 - rev.rating)}
                    </span>
                  </div>
                  <p className="text-xs text-slate-300">{rev.comment}</p>
                  <div className="mt-2 flex items-center justify-between">
                    <button
                      type="button"
                      disabled={!token || voteHelpful.isPending}
                      onClick={() => voteHelpful.mutate(rev.id)}
                      className="rounded border border-slate-700 bg-slate-900 px-2 py-0.5 text-[11px] text-slate-300 hover:border-emerald-500 hover:text-emerald-300 disabled:opacity-50"
                    >
                      👍 Helpful ({rev.helpful_count ?? 0})
                    </button>
                  </div>
                  {rev.seller_reply && (
                    <p className="mt-2 rounded-md border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 text-xs text-slate-300">
                      <span className="font-semibold text-emerald-300">Seller reply:</span>{' '}
                      {rev.seller_reply}
                    </p>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>
        <div className="mt-6 space-y-3 border-t border-slate-800 pt-4">
          <h4 className="text-xs font-semibold uppercase tracking-wide text-slate-400">
            Product Q&amp;A ({questions.data?.length ?? 0})
          </h4>
          {token && (
            <form
              onSubmit={(e: FormEvent) => {
                e.preventDefault()
                askQuestion.mutate()
              }}
              className="flex gap-2"
            >
              <input
                value={questionDraft}
                onChange={(e) => setQuestionDraft(e.target.value)}
                placeholder="Ask a question about this product..."
                className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs text-slate-100"
              />
              <button
                type="submit"
                disabled={questionDraft.trim().length < 4 || askQuestion.isPending}
                className="rounded-lg bg-sky-500 px-3 py-1.5 text-xs font-semibold text-slate-950 disabled:opacity-40"
              >
                Ask
              </button>
            </form>
          )}
          {questions.data && questions.data.length > 0 && (
            <ul className="space-y-2 text-xs">
              {questions.data.slice(0, 5).map((q) => (
                <li
                  key={q.id}
                  className="rounded-lg border border-slate-800 bg-slate-950/50 p-2.5 space-y-1"
                >
                  <div className="flex items-start justify-between gap-2">
                    <p className="font-medium text-slate-200">
                      Q ({q.buyer_name}): {q.question}
                    </p>
                    {token && (
                      <div className="flex shrink-0 items-center gap-2">
                        <button
                          type="button"
                          onClick={() => upvoteQuestion.mutate(q.id)}
                          className="text-[10px] text-sky-400 hover:text-sky-300"
                        >
                          ▲ Helpful
                        </button>
                        <button
                          type="button"
                          onClick={() => deleteQuestion.mutate(q.id)}
                          className="text-[10px] text-slate-500 hover:text-rose-400"
                        >
                          Delete
                        </button>
                      </div>
                    )}
                  </div>
                  {q.answer ? (
                    <p className="text-emerald-300">A (Merchant): {q.answer}</p>
                  ) : (
                    <p className="text-slate-500">Awaiting merchant reply...</p>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>

        {related.data && related.data.length > 0 && (
          <div className="mt-6 border-t border-slate-800 pt-4">
            <h4 className="mb-2.5 text-xs font-semibold uppercase tracking-wide text-slate-400">
              Frequently Bought Together / Related
            </h4>
            <div className="grid grid-cols-2 gap-2.5">
              {related.data.slice(0, 4).map((rel) => (
                <div
                  key={rel.id}
                  className="flex items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/60 p-2.5 text-xs"
                >
                  <div className="min-w-0">
                    <p className="truncate font-medium text-slate-200">{rel.title}</p>
                    <p className="font-mono text-[11px] text-emerald-400">
                      {(rel.price_cents / 100).toLocaleString()} {rel.currency}
                    </p>
                  </div>
                  <button
                    type="button"
                    disabled={rel.stock === 0}
                    onClick={() => onAddToCart(rel)}
                    className="shrink-0 rounded bg-emerald-500/20 px-2 py-1 text-[11px] font-semibold text-emerald-300 hover:bg-emerald-500/30 disabled:opacity-50"
                  >
                    + Cart
                  </button>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  )
}
