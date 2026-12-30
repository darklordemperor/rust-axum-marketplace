import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { HelpCircle } from 'lucide-react'
import { useState } from 'react'

import { type ShopDto, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { EmptyState, SectionCard } from '../../shared/ui'

interface Props {
  token: string
  shops: ShopDto[]
}

export function SellerDevAndQaPanel({ token, shops }: Props) {
  const queryClient = useQueryClient()
  const activeShopId = shops[0]?.id ?? ''
  const [qaDrafts, setQaDrafts] = useState<Record<string, string>>({})
  const [whUrl, setWhUrl] = useState('')
  const [whSecret, setWhSecret] = useState('shop-webhook-secret-123')
  const [apiKeyName, setApiKeyName] = useState('')
  const [lastRawKey, setLastRawKey] = useState<string | null>(null)

  const sellerQuestions = useQuery({
    queryKey: queryKeys.seller.questions(token),
    queryFn: () =>
      apiRequest<
        { id: string; product_title: string; buyer_name: string; question: string; answer: string | null }[]
      >('/api/v1/seller/questions', { token }),
  })

  const webhooks = useQuery({
    queryKey: queryKeys.seller.webhooks(token),
    queryFn: () =>
      apiRequest<{ id: string; target_url: string }[]>('/api/v1/seller/webhooks', { token }),
  })

  const apiKeys = useQuery({
    queryKey: queryKeys.seller.apiKeys(token),
    queryFn: () =>
      apiRequest<{ id: string; name: string; key_prefix: string }[]>('/api/v1/seller/api-keys', {
        token,
      }),
  })

  const answerQuestion = useMutation({
    mutationFn: ({ id, answer }: { id: string; answer: string }) =>
      apiRequest(`/api/v1/seller/questions/${id}/answer`, {
        method: 'POST',
        token,
        body: JSON.stringify({ answer }),
      }),
    onSuccess: (_d, vars) => {
      setQaDrafts((prev) => ({ ...prev, [vars.id]: '' }))
      notifyToast({ title: 'Answer Posted' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.questions(token) })
    },
  })

  const createWebhook = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/seller/webhooks', {
        method: 'POST',
        token,
        body: JSON.stringify({ shop_id: activeShopId, target_url: whUrl, signing_secret: whSecret }),
      }),
    onSuccess: () => {
      setWhUrl('')
      notifyToast({ title: 'Webhook Registered' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.webhooks(token) })
    },
  })

  const createApiKey = useMutation({
    mutationFn: () =>
      apiRequest<{ raw_key: string; name: string }>('/api/v1/seller/api-keys', {
        method: 'POST',
        token,
        body: JSON.stringify({ name: apiKeyName.trim() }),
      }),
    onSuccess: (res) => {
      setApiKeyName('')
      setLastRawKey(res.raw_key)
      notifyToast({ title: 'B2B API Key Created', subtitle: 'Copy key now — shown once only' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.apiKeys(token) })
    },
  })

  return (
    <div className="space-y-4">
      <SectionCard
        title={
          <>
            <HelpCircle className="h-4 w-4 text-sky-400" />
            Customer Questions ({sellerQuestions.data?.length ?? 0})
          </>
        }
      >
        {!sellerQuestions.data?.length ? (
          <EmptyState message="No customer questions yet." />
        ) : (
          <ul className="space-y-2 text-xs">
            {sellerQuestions.data.slice(0, 8).map((q) => (
              <li
                key={q.id}
                className="space-y-1.5 rounded-lg border border-slate-800 bg-slate-950/60 p-3"
              >
                <p className="font-medium text-slate-200">
                  [{q.product_title}] {q.buyer_name}: {q.question}
                </p>
                {q.answer ? (
                  <p className="text-emerald-300">Answered: {q.answer}</p>
                ) : (
                  <div className="flex gap-2">
                    <input
                      value={qaDrafts[q.id] ?? ''}
                      onChange={(e) => setQaDrafts((p) => ({ ...p, [q.id]: e.target.value }))}
                      placeholder="Write merchant answer..."
                      className="flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-1"
                    />
                    <button
                      type="button"
                      disabled={!(qaDrafts[q.id] ?? '').trim()}
                      onClick={() => answerQuestion.mutate({ id: q.id, answer: qaDrafts[q.id].trim() })}
                      className="rounded bg-emerald-500 px-2.5 py-1 font-semibold text-slate-950 disabled:opacity-40"
                    >
                      Reply
                    </button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        )}
      </SectionCard>

      <SectionCard title="Outbound Webhooks &amp; B2B API Keys">
        <div className="space-y-3 text-xs">
          {activeShopId && (
            <div className="flex flex-wrap gap-2">
              <input
                value={whUrl}
                onChange={(e) => setWhUrl(e.target.value)}
                placeholder="https://merchant.example.com/webhook"
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <input
                value={whSecret}
                onChange={(e) => setWhSecret(e.target.value)}
                placeholder="Signing secret"
                className="w-44 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <button
                type="button"
                disabled={!whUrl.trim() || createWebhook.isPending}
                onClick={() => createWebhook.mutate()}
                className="rounded bg-sky-500 px-2.5 py-1 font-semibold text-slate-950 disabled:opacity-40"
              >
                Register Webhook ({webhooks.data?.length ?? 0})
              </button>
            </div>
          )}

          <div className="flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
            <input
              value={apiKeyName}
              onChange={(e) => setApiKeyName(e.target.value)}
              placeholder="API key label (e.g. ERP Sync)"
              className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1"
            />
            <button
              type="button"
              disabled={!apiKeyName.trim() || createApiKey.isPending}
              onClick={() => createApiKey.mutate()}
              className="rounded bg-violet-500 px-2.5 py-1 font-semibold text-white disabled:opacity-40"
            >
              Generate API Key ({apiKeys.data?.length ?? 0})
            </button>
          </div>
          {lastRawKey && (
            <p className="rounded border border-amber-500/40 bg-amber-950/30 p-2 font-mono text-[11px] text-amber-200">
              New Key (copy now): {lastRawKey}
            </p>
          )}
        </div>
      </SectionCard>
    </div>
  )
}
