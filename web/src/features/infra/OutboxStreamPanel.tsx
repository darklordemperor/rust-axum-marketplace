import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Radio } from 'lucide-react'

import { CardListSkeleton } from '../../components/Skeleton'
import { type OutboxEventDto, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { EmptyState, SectionCard } from '../../shared/ui'

interface Props {
  token: string | null
  isSellerOrAdmin: boolean
}

export function OutboxStreamPanel({ token, isSellerOrAdmin }: Props) {
  const queryClient = useQueryClient()

  const outbox = useQuery({
    queryKey: queryKeys.infra.outbox(token),
    queryFn: () => apiRequest<OutboxEventDto[]>('/api/v1/system/outbox', { token }),
    enabled: Boolean(token) && isSellerOrAdmin,
    refetchInterval: 5000,
  })

  const replayOutbox = useMutation({
    mutationFn: (id: string) =>
      apiRequest(`/api/v1/admin/outbox/${id}/retry`, { method: 'POST', token }),
    onSuccess: () => {
      notifyToast({ title: 'Outbox Event Queued for Retry', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.infra.outbox(token) })
    },
  })

  return (
    <SectionCard
      title={
        <>
          <Radio className="h-4 w-4 text-violet-400" />
          Transactional Outbox → Kafka Stream
        </>
      }
    >
      {!isSellerOrAdmin ? (
        <EmptyState message="Sign in as Seller or Admin to inspect live Outbox → Kafka events." />
      ) : outbox.isLoading ? (
        <CardListSkeleton rows={3} />
      ) : !outbox.data?.length ? (
        <EmptyState message="No outbox events recorded yet." />
      ) : (
        <ul className="space-y-2 text-xs">
          {outbox.data.map((ev) => (
            <li
              key={ev.id}
              className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
            >
              <div>
                <p className="font-medium text-slate-200">{ev.event_type}</p>
                <p className="font-mono text-[11px] text-slate-400">
                  topic: {ev.topic} · {ev.aggregate_type}:{ev.aggregate_id.slice(0, 8)}
                </p>
              </div>
              <div className="flex items-center gap-2">
                <span
                  className={`rounded px-2 py-0.5 uppercase ${
                    ev.status === 'published'
                      ? 'bg-emerald-500/15 text-emerald-300'
                      : 'bg-amber-500/15 text-amber-300'
                  }`}
                >
                  {ev.status}
                </span>
                <button
                  type="button"
                  onClick={() => replayOutbox.mutate(ev.id)}
                  className="rounded border border-slate-700 px-2 py-0.5 text-[11px] text-sky-300 hover:bg-slate-800"
                >
                  Replay
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
    </SectionCard>
  )
}
