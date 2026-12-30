import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Star } from 'lucide-react'
import { type FormEvent, useState } from 'react'

import { CardListSkeleton } from '../../components/Skeleton'
import { type ProductReviewsResponse, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'

interface Props {
  productId: string
  token: string | null
}

export function ProductReviewsSection({ productId, token }: Props) {
  const queryClient = useQueryClient()
  const [rating, setRating] = useState(5)
  const [hoverRating, setHoverRating] = useState<number | null>(null)
  const [comment, setComment] = useState('')
  const [errMsg, setErrMsg] = useState<string | null>(null)

  const reviews = useQuery({
    queryKey: [...queryKeys.product.reviews(productId), token],
    queryFn: () =>
      apiRequest<ProductReviewsResponse>(`/api/v1/products/${productId}/reviews`, {
        token,
      }),
  })

  const reviewPhotos = useQuery({
    queryKey: queryKeys.product.reviewPhotos(productId),
    queryFn: () =>
      apiRequest<{ id: string; review_id: string; image_url: string; caption: string }[]>(
        `/api/v1/products/${productId}/reviews/photos`,
      ),
  })

  const reviewMutation = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/products/${productId}/reviews`, {
        method: 'POST',
        token,
        body: JSON.stringify({ rating, comment }),
      }),
    onSuccess: () => {
      setComment('')
      setErrMsg(null)
      notifyToast({ title: 'Review Submitted', subtitle: `Rated ${rating}/5 stars` })
      void queryClient.invalidateQueries({ queryKey: queryKeys.product.reviews(productId) })
    },
    onError: (err: Error) => setErrMsg(err.message),
  })

  const voteHelpful = useMutation({
    mutationFn: (reviewId: string) =>
      apiRequest<{ helpful_count: number }>(`/api/v1/reviews/${reviewId}/helpful`, {
        method: 'POST',
        token,
      }),
    onSuccess: () => {
      notifyToast({ title: 'Marked Helpful', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.product.reviews(productId) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Vote Failed', subtitle: e.message, tone: 'error' }),
  })

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault()
    reviewMutation.mutate()
  }

  return (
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
        <form
          onSubmit={handleSubmit}
          className="space-y-3 rounded-xl border border-slate-800 bg-slate-950/60 p-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <span className="text-xs font-medium text-slate-300">Your Rating</span>
              <div className="flex items-center gap-1" onMouseLeave={() => setHoverRating(null)}>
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
            <span className="text-[11px] text-slate-400">Verified purchasers only</span>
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
  )
}
