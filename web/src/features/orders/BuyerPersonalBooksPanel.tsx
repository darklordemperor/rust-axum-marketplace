import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'

import { apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { SectionCard } from '../../shared/ui'

interface Props {
  token: string
}

export function BuyerPersonalBooksPanel({ token }: Props) {
  const queryClient = useQueryClient()
  const [giftRecName, setGiftRecName] = useState('')
  const [giftRecRel, setGiftRecRel] = useState('')
  const [giftRecOccasion, setGiftRecOccasion] = useState('')
  const [spaceLabel, setSpaceLabel] = useState('')
  const [spaceW, setSpaceW] = useState('120')
  const [spaceD, setSpaceD] = useState('60')

  const giftRecipients = useQuery({
    queryKey: queryKeys.account.giftRecipients(token),
    queryFn: () =>
      apiRequest<
        { id: string; recipient_name: string; relationship: string; occasion_label: string }[]
      >('/api/v1/account/gift-recipients', { token }),
  })

  const spacePresets = useQuery({
    queryKey: queryKeys.account.spacePresets(token),
    queryFn: () =>
      apiRequest<{ id: string; label: string; width_cm: number; depth_cm: number }[]>(
        '/api/v1/account/space-presets',
        { token },
      ),
  })

  const buyAgain = useQuery({
    queryKey: queryKeys.orders.buyAgain(token),
    queryFn: () =>
      apiRequest<{ id: string; title: string; price_cents: number; currency: string }[]>(
        '/api/v1/orders/buy-again',
        { token },
      ),
  })

  const addGiftRecipient = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/account/gift-recipients', {
        method: 'POST',
        token,
        body: JSON.stringify({
          recipient_name: giftRecName.trim(),
          relationship: giftRecRel.trim(),
          occasion_label: giftRecOccasion.trim(),
        }),
      }),
    onSuccess: () => {
      setGiftRecName('')
      setGiftRecRel('')
      setGiftRecOccasion('')
      notifyToast({ title: 'Gift Recipient Saved' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.account.giftRecipients(token) })
    },
  })

  const deleteGiftRecipient = useMutation({
    mutationFn: (id: string) =>
      apiRequest<void>(`/api/v1/account/gift-recipients/${id}`, { method: 'DELETE', token }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.account.giftRecipients(token) })
    },
  })

  const addSpacePreset = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/account/space-presets', {
        method: 'POST',
        token,
        body: JSON.stringify({
          label: spaceLabel.trim(),
          width_cm: Number(spaceW) || 0,
          depth_cm: Number(spaceD) || 0,
          height_cm: 0,
        }),
      }),
    onSuccess: () => {
      setSpaceLabel('')
      notifyToast({ title: 'Space / Room Preset Saved' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.account.spacePresets(token) })
    },
  })

  const deleteSpacePreset = useMutation({
    mutationFn: (id: string) =>
      apiRequest<void>(`/api/v1/account/space-presets/${id}`, { method: 'DELETE', token }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.account.spacePresets(token) })
    },
  })

  return (
    <SectionCard title="Personal Shopping Books" className="space-y-4 text-xs">
      <div className="space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3">
        <p className="font-semibold text-pink-300">
          Saved Gift Recipients ({giftRecipients.data?.length ?? 0})
        </p>
        {giftRecipients.data?.map((g) => (
          <div
            key={g.id}
            className="flex items-center justify-between rounded bg-slate-900 px-2.5 py-1"
          >
            <span>
              <strong className="text-slate-200">{g.recipient_name}</strong>
              {g.relationship ? ` (${g.relationship})` : ''}
              {g.occasion_label ? ` · ${g.occasion_label}` : ''}
            </span>
            <button
              type="button"
              onClick={() => deleteGiftRecipient.mutate(g.id)}
              className="text-[11px] text-slate-500 hover:text-rose-400"
            >
              Remove
            </button>
          </div>
        ))}
        <div className="flex flex-wrap gap-1.5">
          <input
            value={giftRecName}
            onChange={(e) => setGiftRecName(e.target.value)}
            placeholder="Recipient name"
            className="flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]"
          />
          <input
            value={giftRecRel}
            onChange={(e) => setGiftRecRel(e.target.value)}
            placeholder="Relationship"
            className="w-24 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]"
          />
          <input
            value={giftRecOccasion}
            onChange={(e) => setGiftRecOccasion(e.target.value)}
            placeholder="Occasion"
            className="w-24 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]"
          />
          <button
            type="button"
            disabled={giftRecName.trim().length < 2 || addGiftRecipient.isPending}
            onClick={() => addGiftRecipient.mutate()}
            className="rounded bg-pink-500 px-2.5 py-1 text-[11px] font-semibold text-white disabled:opacity-40"
          >
            Save
          </button>
        </div>
      </div>

      <div className="space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3">
        <p className="font-semibold text-indigo-300">
          Saved Space / Room Fit Presets ({spacePresets.data?.length ?? 0})
        </p>
        {spacePresets.data?.map((sp) => (
          <div
            key={sp.id}
            className="flex items-center justify-between rounded bg-slate-900 px-2.5 py-1 font-mono text-[11px]"
          >
            <span>
              <strong className="font-sans text-slate-200">{sp.label}</strong> — {sp.width_cm} ×{' '}
              {sp.depth_cm} cm
            </span>
            <button
              type="button"
              onClick={() => deleteSpacePreset.mutate(sp.id)}
              className="font-sans text-slate-500 hover:text-rose-400"
            >
              Remove
            </button>
          </div>
        ))}
        <div className="flex flex-wrap gap-1.5">
          <input
            value={spaceLabel}
            onChange={(e) => setSpaceLabel(e.target.value)}
            placeholder="e.g. Home Desk"
            className="flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]"
          />
          <input
            type="number"
            value={spaceW}
            onChange={(e) => setSpaceW(e.target.value)}
            placeholder="W cm"
            className="w-16 rounded border border-slate-700 bg-slate-900 px-2 py-1 font-mono text-[11px]"
          />
          <input
            type="number"
            value={spaceD}
            onChange={(e) => setSpaceD(e.target.value)}
            placeholder="D cm"
            className="w-16 rounded border border-slate-700 bg-slate-900 px-2 py-1 font-mono text-[11px]"
          />
          <button
            type="button"
            disabled={spaceLabel.trim().length < 2 || addSpacePreset.isPending}
            onClick={() => addSpacePreset.mutate()}
            className="rounded bg-indigo-500 px-2.5 py-1 text-[11px] font-semibold text-white disabled:opacity-40"
          >
            Save Space
          </button>
        </div>
      </div>

      {buyAgain.data && buyAgain.data.length > 0 && (
        <div className="space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3">
          <p className="font-semibold text-sky-300">
            Buy Again ({buyAgain.data.length} previously purchased)
          </p>
          <div className="flex flex-wrap gap-1.5">
            {buyAgain.data.slice(0, 6).map((item) => (
              <a
                key={item.id}
                href={`/?product=${item.id}`}
                className="rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 text-[11px] text-slate-200 hover:border-emerald-500"
              >
                {item.title} · {(item.price_cents / 100).toLocaleString()} {item.currency}
              </a>
            ))}
          </div>
        </div>
      )}
    </SectionCard>
  )
}
