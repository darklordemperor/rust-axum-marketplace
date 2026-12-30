import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Package, RotateCcw } from 'lucide-react'
import { useState } from 'react'

import { CardListSkeleton } from '../../components/Skeleton'
import { type OrderDto, type ReturnRequestDto, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { EmptyState, SectionCard } from '../../shared/ui'

interface Props {
  token: string
}

export function OrderHistoryPanel({ token }: Props) {
  const queryClient = useQueryClient()
  const [returnOrderId, setReturnOrderId] = useState<string | null>(null)
  const [returnReason, setReturnReason] = useState('')
  const [giftDrafts, setGiftDrafts] = useState<Record<string, string>>({})

  const orders = useQuery({
    queryKey: queryKeys.orders.mine(token),
    queryFn: () => apiRequest<OrderDto[]>('/api/v1/orders', { token }),
  })

  const returns = useQuery({
    queryKey: queryKeys.orders.returns(token),
    queryFn: () => apiRequest<ReturnRequestDto[]>('/api/v1/returns', { token }),
  })

  const confirmReceipt = useMutation({
    mutationFn: (orderId: string) =>
      apiRequest<{ bonus_points_awarded: number }>(`/api/v1/orders/${orderId}/confirm-receipt`, {
        method: 'POST',
        token,
      }),
    onSuccess: (res) => {
      notifyToast({
        title: 'Receipt Confirmed!',
        subtitle:
          res.bonus_points_awarded > 0
            ? `Earned +${res.bonus_points_awarded} loyalty points`
            : 'Order marked delivered',
      })
      void queryClient.invalidateQueries({ queryKey: queryKeys.orders.mine(token) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Confirm Failed', subtitle: e.message, tone: 'error' }),
  })

  const cancelOrder = useMutation({
    mutationFn: (orderId: string) =>
      apiRequest(`/api/v1/orders/${orderId}/cancel`, {
        method: 'POST',
        token,
        body: JSON.stringify({ reason_code: 'changed_mind' }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Order Cancelled', subtitle: 'Stock restored' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.orders.mine(token) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Cancel Failed', subtitle: e.message, tone: 'error' }),
  })

  const submitReturn = useMutation({
    mutationFn: ({ orderId, reason }: { orderId: string; reason: string }) =>
      apiRequest(`/api/v1/orders/${orderId}/return`, {
        method: 'POST',
        token,
        body: JSON.stringify({ reason }),
      }),
    onSuccess: () => {
      setReturnOrderId(null)
      setReturnReason('')
      notifyToast({ title: 'Return Requested' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.orders.returns(token) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Return Failed', subtitle: e.message, tone: 'error' }),
  })

  const saveGiftMessage = useMutation({
    mutationFn: ({ orderId, message }: { orderId: string; message: string }) =>
      apiRequest(`/api/v1/orders/${orderId}/gift-message`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ gift_message: message }),
      }),
    onSuccess: () => notifyToast({ title: 'Gift Message Saved', tone: 'info' }),
  })

  const checkDeliveryProof = useMutation({
    mutationFn: (orderId: string) =>
      apiRequest<{
        order_id: string
        photo_url: string
        recipient_name: string
        delivered_note: string
      } | null>(`/api/v1/orders/${orderId}/delivery-proof`, { token }),
    onSuccess: (proof) => {
      if (!proof) {
        notifyToast({
          title: 'No Delivery Proof Yet',
          subtitle: 'Courier has not uploaded a photo.',
          tone: 'info',
        })
      } else {
        notifyToast({
          title: `Delivered to ${proof.recipient_name || 'Recipient'}`,
          subtitle: `${proof.delivered_note || 'Parcel verified'} · ${proof.photo_url}`,
        })
      }
    },
  })

  const checkQcMedia = useMutation({
    mutationFn: (orderId: string) =>
      apiRequest<{
        order_id: string
        media_url: string
        media_kind: string
        inspector_note: string
      } | null>(`/api/v1/orders/${orderId}/qc-media`, { token }),
    onSuccess: (qc) => {
      if (!qc) {
        notifyToast({
          title: 'No Pre-Shipment QC Media',
          subtitle: 'Seller has not attached QC proof yet.',
          tone: 'info',
        })
      } else {
        notifyToast({
          title: `Pre-Shipment QC (${qc.media_kind})`,
          subtitle: `${qc.inspector_note || 'Passed inspection'} · ${qc.media_url}`,
        })
      }
    },
  })

  return (
    <div className="space-y-4">
      <SectionCard
        title={
          <>
            <Package className="h-4 w-4 text-emerald-400" />
            My Orders ({orders.data?.length ?? 0})
          </>
        }
      >
        {orders.isLoading ? (
          <CardListSkeleton rows={3} />
        ) : !orders.data?.length ? (
          <EmptyState message="You have not placed any orders yet." />
        ) : (
          <ul className="space-y-3 text-xs">
            {orders.data.map((order) => (
              <li
                key={order.id}
                className="space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3.5"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <p className="font-semibold text-slate-100">
                      Order {order.id.slice(0, 8)} · {(order.subtotal_cents / 100).toLocaleString()}{' '}
                      {order.currency}
                    </p>
                    <p className="text-slate-400">
                      Status: <span className="uppercase text-emerald-300">{order.status}</span>
                      {order.tracking_number
                        ? ` · ${order.carrier ?? ''} ${order.tracking_number}`
                        : ''}
                    </p>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {order.status === 'shipped' && (
                      <button
                        type="button"
                        onClick={() => confirmReceipt.mutate(order.id)}
                        className="rounded-lg bg-emerald-500 px-2.5 py-1 font-semibold text-slate-950"
                      >
                        Confirm Receipt
                      </button>
                    )}
                    {(order.status === 'pending_payment' || order.status === 'paid') && (
                      <button
                        type="button"
                        onClick={() => cancelOrder.mutate(order.id)}
                        className="rounded-lg border border-rose-700/60 px-2.5 py-1 text-rose-300 hover:bg-rose-950/40"
                      >
                        Cancel
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => checkDeliveryProof.mutate(order.id)}
                      className="rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 text-sky-300 hover:border-sky-500"
                    >
                      Delivery Proof
                    </button>
                    <button
                      type="button"
                      onClick={() => checkQcMedia.mutate(order.id)}
                      className="rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 text-emerald-300 hover:border-emerald-500"
                    >
                      QC Media
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        setReturnOrderId(returnOrderId === order.id ? null : order.id)
                      }
                      className="rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 text-slate-300 hover:border-rose-500"
                    >
                      Return
                    </button>
                  </div>
                </div>

                <div className="flex gap-1.5">
                  <input
                    value={giftDrafts[order.id] ?? ''}
                    onChange={(e) =>
                      setGiftDrafts((prev) => ({ ...prev, [order.id]: e.target.value }))
                    }
                    placeholder="Add gift card message..."
                    className="flex-1 rounded-lg border border-slate-800 bg-slate-900 px-2.5 py-1 text-[11px]"
                  />
                  <button
                    type="button"
                    disabled={!(giftDrafts[order.id] ?? '').trim()}
                    onClick={() =>
                      saveGiftMessage.mutate({
                        orderId: order.id,
                        message: giftDrafts[order.id].trim(),
                      })
                    }
                    className="rounded-lg bg-slate-800 px-2.5 py-1 text-[11px] text-slate-200 disabled:opacity-40"
                  >
                    Save Gift Note
                  </button>
                </div>

                {returnOrderId === order.id && (
                  <div className="flex gap-2 border-t border-slate-800 pt-2">
                    <input
                      value={returnReason}
                      onChange={(e) => setReturnReason(e.target.value)}
                      placeholder="Reason for return (e.g. damaged box)..."
                      className="flex-1 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs"
                    />
                    <button
                      type="button"
                      disabled={!returnReason.trim() || submitReturn.isPending}
                      onClick={() =>
                        submitReturn.mutate({ orderId: order.id, reason: returnReason.trim() })
                      }
                      className="rounded-lg bg-rose-500 px-3 py-1.5 text-xs font-semibold text-slate-950 disabled:opacity-40"
                    >
                      Submit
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
            Return &amp; Refund Requests ({returns.data?.length ?? 0})
          </>
        }
      >
        {!returns.data?.length ? (
          <EmptyState message="No return requests submitted." />
        ) : (
          <ul className="space-y-2 text-xs">
            {returns.data.map((r) => (
              <li
                key={r.id}
                className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 p-3"
              >
                <div>
                  <p className="font-medium text-slate-200">
                    {r.shop_name} · Order {r.order_id.slice(0, 8)}
                  </p>
                  <p className="text-slate-400">Reason: {r.reason}</p>
                </div>
                <span className="rounded bg-slate-800 px-2 py-0.5 uppercase text-amber-300">
                  {r.status}
                </span>
              </li>
            ))}
          </ul>
        )}
      </SectionCard>
    </div>
  )
}
