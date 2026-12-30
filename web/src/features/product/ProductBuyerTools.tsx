import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'

import { type ProductSummary, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'

interface Props {
  product: ProductSummary
  displayStock: number
  token: string | null
}

export function ProductBuyerTools({ product, displayStock, token }: Props) {
  const queryClient = useQueryClient()
  const [noteDraft, setNoteDraft] = useState('')
  const [newCollectionName, setNewCollectionName] = useState('')
  const [targetPriceThb, setTargetPriceThb] = useState(
    String(Math.max(1, Math.floor((product.price_cents * 0.9) / 100))),
  )

  const restockEta = useQuery({
    queryKey: queryKeys.product.restockEta(product.id),
    queryFn: () =>
      apiRequest<{ product_id: string; restock_eta_date: string | null }>(
        `/api/v1/products/${product.id}/restock-eta`,
      ),
  })

  const buyerNote = useQuery({
    queryKey: queryKeys.product.buyerNote(product.id, token),
    queryFn: () =>
      apiRequest<{ note: string } | null>(`/api/v1/products/${product.id}/notes`, { token }),
    enabled: Boolean(token),
  })

  const myCollections = useQuery({
    queryKey: queryKeys.account.collections(token),
    queryFn: () =>
      apiRequest<{ id: string; name: string; item_count: number }[]>('/api/v1/collections', {
        token,
      }),
    enabled: Boolean(token),
  })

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
      void queryClient.invalidateQueries({
        queryKey: queryKeys.product.buyerNote(product.id, token),
      })
    },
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
      void queryClient.invalidateQueries({ queryKey: queryKeys.account.collections(token) })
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
      void queryClient.invalidateQueries({ queryKey: queryKeys.account.collections(token) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Save Failed', subtitle: e.message, tone: 'error' }),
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

  return (
    <div className="my-4 space-y-3">
      {displayStock === 0 && restockEta.data?.restock_eta_date && (
        <p className="rounded-lg border border-amber-800/50 bg-amber-950/20 px-3 py-1.5 font-mono text-xs text-amber-300">
          Estimated Restock Date: {restockEta.data.restock_eta_date}
        </p>
      )}

      {token && (
        <>
          <div className="space-y-1.5 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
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

          <div className="flex flex-wrap items-center gap-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
            <span className="font-semibold text-slate-300">Price Alert (THB):</span>
            <input
              type="number"
              min={1}
              value={targetPriceThb}
              onChange={(e) => setTargetPriceThb(e.target.value)}
              className="w-24 rounded border border-slate-700 bg-slate-900 px-2 py-1 font-mono text-xs"
            />
            <button
              type="button"
              disabled={setPriceAlert.isPending}
              onClick={() => setPriceAlert.mutate()}
              className="rounded bg-amber-500/20 px-2.5 py-1 text-xs font-semibold text-amber-300 hover:bg-amber-500/30"
            >
              Arm Alert
            </button>
            <div className="flex flex-1 flex-wrap items-center justify-end gap-1.5">
              {myCollections.data?.slice(0, 3).map((col) => (
                <button
                  key={col.id}
                  type="button"
                  onClick={() => saveToCollection.mutate(col.id)}
                  className="rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px] text-sky-300 hover:border-sky-500"
                >
                  + {col.name}
                </button>
              ))}
              <input
                value={newCollectionName}
                onChange={(e) => setNewCollectionName(e.target.value)}
                placeholder="New collection..."
                className="w-28 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={newCollectionName.trim().length < 2 || createCollection.isPending}
                onClick={() => createCollection.mutate()}
                className="rounded bg-sky-500 px-2 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Create
              </button>
            </div>
          </div>
        </>
      )}
    </div>
  )
}
