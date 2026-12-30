import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Download, RotateCcw, Truck } from 'lucide-react'
import { useState } from 'react'

import { CardListSkeleton } from '../../components/Skeleton'
import { type OrderDto, type ReturnRequestDto, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { EmptyState, SectionCard } from '../../shared/ui'

const NEXT_STATUS_ACTIONS: Record<string, { label: string; next: string }[]> = {
  paid: [
    { label: 'Process', next: 'processing' },
    { label: 'Cancel', next: 'cancelled' },
  ],
  processing: [
    { label: 'Ship', next: 'shipped' },
    { label: 'Cancel', next: 'cancelled' },
  ],
  shipped: [{ label: 'Deliver', next: 'delivered' }],
}

interface Props {
  token: string
}

export function SellerOrdersPanel({ token }: Props) {
  const queryClient = useQueryClient()
  const [shipOrderId, setShipOrderId] = useState<string | null>(null)
  const [shipCarrier, setShipCarrier] = useState('Kerry Express')
  const [shipTracking, setShipTracking] = useState('')

  const sellerOrders = useQuery({
    queryKey: queryKeys.seller.orders(token),
    queryFn: () => apiRequest<OrderDto[]>('/api/v1/seller/orders', { token }),
  })

  const sellerReturns = useQuery({
    queryKey: queryKeys.seller.returns(token),
    queryFn: () => apiRequest<ReturnRequestDto[]>('/api/v1/returns', { token }),
  })

  const updateOrderStatus = useMutation({
    mutationFn: ({ id, status }: { id: string; status: string }) =>
      apiRequest<OrderDto>(`/api/v1/seller/orders/${id}/status`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ status }),
      }),
    onSuccess: (ord) => {
      notifyToast({ title: 'Order Updated', subtitle: `Status → ${ord.status}` })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.orders(token) })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.analytics(token) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Update Failed', subtitle: e.message, tone: 'error' }),
  })

  const shipOrder = useMutation({
    mutationFn: ({ id, carrier, tracking_number }: { id: string; carrier: string; tracking_number: string }) =>
      apiRequest<OrderDto>(`/api/v1/seller/orders/${id}/ship`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ carrier, tracking_number }),
      }),
    onSuccess: (ord) => {
      setShipOrderId(null)
      setShipTracking('')
      notifyToast({
        title: 'Order Shipped',
        subtitle: `${ord.carrier ?? 'Carrier'}: ${ord.tracking_number ?? ''}`,
      })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.orders(token) })
    },
    onError: (e: Error) => notifyToast({ title: 'Ship Failed', subtitle: e.message, tone: 'error' }),
  })

  const resolveReturn = useMutation({
    mutationFn: ({ id, status }: { id: string; status: 'approved' | 'rejected' }) =>
      apiRequest(`/api/v1/seller/returns/${id}`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ status }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Return Resolved' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.returns(token) })
    },
  })

  return (
    <div className="space-y-4">
      <SectionCard
        title={
          <>
            <Truck className="h-4 w-4 text-sky-400" />
            Incoming Orders ({sellerOrders.data?.length ?? 0})
          </>
        }
        action={
          <a
            href="/api/v1/seller/orders/export.csv"
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs text-slate-300 hover:border-emerald-500"
          >
            <Download className="h-3.5 w-3.5" />
            Export CSV
          </a>
        }
      >
        {sellerOrders.isLoading ? (
          <CardListSkeleton rows={3} />
        ) : !sellerOrders.data?.length ? (
          <EmptyState message="No orders received yet." />
        ) : (
          <ul className="space-y-2 text-xs">
            {sellerOrders.data.slice(0, 15).map((ord) => (
              <li
                key={ord.id}
                className="space-y-2 rounded-lg border border-slate-800 bg-slate-950/60 p-3"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <p className="font-semibold text-slate-100">
                      Order {ord.id.slice(0, 8)} · {(ord.subtotal_cents / 100).toLocaleString()}{' '}
                      {ord.currency}
                    </p>
                    <p className="text-slate-400">
                      Status: <span className="uppercase text-emerald-300">{ord.status}</span>
                      {ord.tracking_number ? ` · ${ord.carrier ?? ''} ${ord.tracking_number}` : ''}
                    </p>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(NEXT_STATUS_ACTIONS[ord.status] ?? []).map((act) =>
                      act.next === 'shipped' ? (
                        <button
                          key={act.next}
                          type="button"
                          onClick={() => setShipOrderId(ord.id)}
                          className="rounded bg-sky-500 px-2.5 py-1 font-semibold text-slate-950"
                        >
                          Ship with Tracking
                        </button>
                      ) : (
                        <button
                          key={act.next}
                          type="button"
                          onClick={() => updateOrderStatus.mutate({ id: ord.id, status: act.next })}
                          className="rounded border border-slate-700 bg-slate-900 px-2.5 py-1 text-slate-200 hover:border-emerald-500"
                        >
                          {act.label}
                        </button>
                      ),
                    )}
                  </div>
                </div>
                {shipOrderId === ord.id && (
                  <div className="flex flex-wrap gap-2 border-t border-slate-800 pt-2">
                    <input
                      value={shipCarrier}
                      onChange={(e) => setShipCarrier(e.target.value)}
                      placeholder="Carrier"
                      className="w-32 rounded border border-slate-700 bg-slate-900 px-2 py-1"
                    />
                    <input
                      value={shipTracking}
                      onChange={(e) => setShipTracking(e.target.value)}
                      placeholder="Tracking number..."
                      className="flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-1 font-mono"
                    />
                    <button
                      type="button"
                      disabled={!shipTracking.trim() || shipOrder.isPending}
                      onClick={() =>
                        shipOrder.mutate({
                          id: ord.id,
                          carrier: shipCarrier,
                          tracking_number: shipTracking.trim(),
                        })
                      }
                      className="rounded bg-emerald-500 px-3 py-1 font-semibold text-slate-950 disabled:opacity-40"
                    >
                      Confirm Ship
                    </button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        )}
      </SectionCard>

      <SectionCard
        title={
          <>
            <RotateCcw className="h-4 w-4 text-rose-400" />
            Return &amp; Refund Requests ({sellerReturns.data?.length ?? 0})
          </>
        }
      >
        {!sellerReturns.data?.length ? (
          <EmptyState message="No pending return requests." />
        ) : (
          <ul className="space-y-2 text-xs">
            {sellerReturns.data.map((r) => (
              <li
                key={r.id}
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/60 p-3"
              >
                <div>
                  <p className="font-medium text-slate-200">
                    Order {r.order_id.slice(0, 8)} · {r.reason}
                  </p>
                  <p className="uppercase text-amber-300">{r.status}</p>
                </div>
                {r.status === 'requested' && (
                  <div className="flex gap-1.5">
                    <button
                      type="button"
                      onClick={() => resolveReturn.mutate({ id: r.id, status: 'approved' })}
                      className="rounded bg-emerald-500 px-2.5 py-1 font-semibold text-slate-950"
                    >
                      Approve
                    </button>
                    <button
                      type="button"
                      onClick={() => resolveReturn.mutate({ id: r.id, status: 'rejected' })}
                      className="rounded bg-rose-500 px-2.5 py-1 font-semibold text-white"
                    >
                      Reject
                    </button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        )}
      </SectionCard>
    </div>
  )
}
