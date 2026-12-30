import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { type FormEvent, useState } from 'react'

import { type ProductSummary, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'

interface Props {
  productId: string
  token: string | null
  onAddToCart: (p: ProductSummary) => void
}

export function ProductQaAndRelated({ productId, token, onAddToCart }: Props) {
  const queryClient = useQueryClient()
  const [questionDraft, setQuestionDraft] = useState('')

  const questions = useQuery({
    queryKey: queryKeys.product.questions(productId),
    queryFn: () =>
      apiRequest<
        {
          id: string
          buyer_name: string
          question: string
          answer?: string | null
          created_at: string
        }[]
      >(`/api/v1/products/${productId}/questions`),
  })

  const related = useQuery({
    queryKey: queryKeys.product.related(productId),
    queryFn: () =>
      apiRequest<ProductSummary[]>(`/api/v1/products/${productId}/related`),
  })

  const askQuestion = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/products/${productId}/questions`, {
        method: 'POST',
        token,
        body: JSON.stringify({ question: questionDraft }),
      }),
    onSuccess: () => {
      setQuestionDraft('')
      notifyToast({ title: 'Question Posted', subtitle: 'Merchant will answer soon.' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.product.questions(productId) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Question Failed', subtitle: e.message, tone: 'error' }),
  })

  const upvoteQuestion = useMutation({
    mutationFn: (questionId: string) =>
      apiRequest<{ upvotes: number }>(
        `/api/v1/products/${productId}/questions/${questionId}/upvote`,
        { method: 'POST', token },
      ),
    onSuccess: (res) => {
      notifyToast({
        title: 'Question Upvoted',
        subtitle: `${res.upvotes} helpful vote(s)`,
        tone: 'info',
      })
      void queryClient.invalidateQueries({ queryKey: queryKeys.product.questions(productId) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Upvote Failed', subtitle: e.message, tone: 'error' }),
  })

  const deleteQuestion = useMutation({
    mutationFn: (questionId: string) =>
      apiRequest<void>(`/api/v1/products/${productId}/questions/${questionId}`, {
        method: 'DELETE',
        token,
      }),
    onSuccess: () => {
      notifyToast({ title: 'Question Deleted', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.product.questions(productId) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Delete Failed', subtitle: e.message, tone: 'error' }),
  })

  return (
    <>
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
                className="space-y-1 rounded-lg border border-slate-800 bg-slate-950/50 p-2.5"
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
    </>
  )
}
