import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Copy, MapPin, MessageSquare, PackageCheck, RotateCcw, Send, Trash2, Truck } from 'lucide-react'
import { type FormEvent, useEffect, useState } from 'react'

import {
  type AddressDto,
  type OrderDto,
  type ReturnRequestDto,
  apiRequest,
} from '../lib/api'
import { notifyToast } from '../lib/toast'
import { CardListSkeleton } from './Skeleton'

interface OrderMessageDto {
  id: string
  order_id: string
  sender_id: string
  sender_name: string
  body: string
  created_at: string
}

interface Props {
  token: string | null
}

export function OrdersAddressesView({ token }: Props) {
  const queryClient = useQueryClient()
  const [returnOrderId, setReturnOrderId] = useState<string | null>(null)
  const [returnReason, setReturnReason] = useState('')
  const [chatOrderId, setChatOrderId] = useState<string | null>(null)
  const [chatDraft, setChatDraft] = useState('')
  const [liveMessages, setLiveMessages] = useState<OrderMessageDto[]>([])
  const [label, setLabel] = useState('Home')
  const [recipientName, setRecipientName] = useState('')
  const [phone, setPhone] = useState('')
  const [line1, setLine1] = useState('')
  const [city, setCity] = useState('Bangkok')
  const [postalCode, setPostalCode] = useState('10110')
  const [totpCode, setTotpCode] = useState('')
  const [totpSetup, setTotpSetup] = useState<{ secret: string; current_dev_code: string } | null>(
    null,
  )
  const [errMsg, setErrMsg] = useState<string | null>(null)

  const sessions = useQuery({
    queryKey: ['auth-sessions', token],
    queryFn: () =>
      apiRequest<{ id: string; created_at: string; expires_at: string }[]>(
        '/api/v1/auth/sessions',
        { token },
      ),
    enabled: Boolean(token),
  })

  const referrals = useQuery({
    queryKey: ['my-referrals', token],
    queryFn: () =>
      apiRequest<{
        referral_code: string
        total_referrals: number
        total_earned_cents: number
      }>('/api/v1/referrals/me', { token }),
    enabled: Boolean(token),
  })

  const setup2fa = useMutation({
    mutationFn: () =>
      apiRequest<{ secret: string; otpauth_uri: string; current_dev_code: string }>(
        '/api/v1/auth/2fa/setup',
        { method: 'POST', token },
      ),
    onSuccess: (data) => {
      setTotpSetup({ secret: data.secret, current_dev_code: data.current_dev_code })
      setTotpCode(data.current_dev_code)
      notifyToast({
        title: '2FA Secret Generated',
        subtitle: `Dev code: ${data.current_dev_code}`,
        tone: 'info',
      })
    },
  })

  const verify2fa = useMutation({
    mutationFn: () =>
      apiRequest<{ totp_enabled: boolean }>('/api/v1/auth/2fa/verify', {
        method: 'POST',
        token,
        body: JSON.stringify({ code: totpCode }),
      }),
    onSuccess: () => {
      setTotpSetup(null)
      setTotpCode('')
      notifyToast({ title: '2FA Enabled', subtitle: 'TOTP authenticator verified' })
    },
    onError: (e: Error) => notifyToast({ title: '2FA Verify Failed', subtitle: e.message, tone: 'error' }),
  })

  const disable2fa = useMutation({
    mutationFn: () =>
      apiRequest<{ totp_enabled: boolean }>('/api/v1/auth/2fa/disable', {
        method: 'POST',
        token,
      }),
    onSuccess: () => {
      setTotpSetup(null)
      notifyToast({ title: '2FA Disabled', tone: 'info' })
    },
  })

  const revokeSession = useMutation({
    mutationFn: (id: string) =>
      apiRequest<void>(`/api/v1/auth/sessions/${id}`, { method: 'DELETE', token }),
    onSuccess: () => {
      notifyToast({ title: 'Session Revoked', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: ['auth-sessions'] })
    },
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
      void queryClient.invalidateQueries({ queryKey: ['my-orders'] })
      void queryClient.invalidateQueries({ queryKey: ['wallet'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Confirm Failed', subtitle: e.message, tone: 'error' }),
  })

  const [giftDrafts, setGiftDrafts] = useState<Record<string, string>>({})
  const [giftRecName, setGiftRecName] = useState('')
  const [giftRecRel, setGiftRecRel] = useState('')
  const [giftRecOccasion, setGiftRecOccasion] = useState('')

  const giftRecipients = useQuery({
    queryKey: ['buyer-gift-recipients', token],
    queryFn: () =>
      apiRequest<
        {
          id: string
          recipient_name: string
          relationship: string
          occasion_label: string
          default_note: string
        }[]
      >('/api/v1/account/gift-recipients', { token }),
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
      void queryClient.invalidateQueries({ queryKey: ['buyer-gift-recipients'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Save Failed', subtitle: e.message, tone: 'error' }),
  })

  const deleteGiftRecipient = useMutation({
    mutationFn: (id: string) =>
      apiRequest<void>(`/api/v1/account/gift-recipients/${id}`, { method: 'DELETE', token }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['buyer-gift-recipients'] })
    },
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
        notifyToast({ title: 'No Delivery Proof Yet', subtitle: 'Courier has not uploaded a photo.', tone: 'info' })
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
        notifyToast({ title: 'No Pre-Shipment QC Media', subtitle: 'Seller has not attached QC proof yet.', tone: 'info' })
      } else {
        notifyToast({
          title: `Pre-Shipment QC (${qc.media_kind})`,
          subtitle: `${qc.inspector_note || 'Passed inspection'} · ${qc.media_url}`,
        })
      }
    },
  })

  const [spaceLabel, setSpaceLabel] = useState('')
  const [spaceW, setSpaceW] = useState('120')
  const [spaceD, setSpaceD] = useState('60')
  const spacePresets = useQuery({
    queryKey: ['buyer-space-presets', token],
    queryFn: () =>
      apiRequest<
        { id: string; label: string; width_cm: number; depth_cm: number; height_cm: number }[]
      >('/api/v1/account/space-presets', { token }),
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
      void queryClient.invalidateQueries({ queryKey: ['buyer-space-presets'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Save Failed', subtitle: e.message, tone: 'error' }),
  })

  const deleteSpacePreset = useMutation({
    mutationFn: (id: string) =>
      apiRequest<void>(`/api/v1/account/space-presets/${id}`, { method: 'DELETE', token }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['buyer-space-presets'] })
    },
  })

  const saveGiftMessage = useMutation({
    mutationFn: ({ orderId, message }: { orderId: string; message: string }) =>
      apiRequest(`/api/v1/orders/${orderId}/gift-message`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ gift_message: message }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Gift Message Saved', tone: 'info' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Gift Message Failed', subtitle: e.message, tone: 'error' }),
  })

  const rateDelivery = useMutation({
    mutationFn: ({ orderId, rating }: { orderId: string; rating: number }) =>
      apiRequest(`/api/v1/orders/${orderId}/delivery-feedback`, {
        method: 'POST',
        token,
        body: JSON.stringify({ rating, comment: '' }),
      }),
    onSuccess: (_d, vars) => {
      notifyToast({ title: 'Delivery Rated', subtitle: `Rated courier ${vars.rating}/5★` })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Rating Failed', subtitle: e.message, tone: 'error' }),
  })

  const [poDrafts, setPoDrafts] = useState<Record<string, string>>({})

  const savePoNumber = useMutation({
    mutationFn: ({ orderId, poNumber }: { orderId: string; poNumber: string }) =>
      apiRequest(`/api/v1/orders/${orderId}/po-number`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ po_number: poNumber }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'PO Reference Saved', tone: 'info' })
    },
    onError: (e: Error) => notifyToast({ title: 'PO Save Failed', subtitle: e.message, tone: 'error' }),
  })

  const updateCourierPref = useMutation({
    mutationFn: ({ orderId, courier }: { orderId: string; courier: string }) =>
      apiRequest<{ preferred_courier: string }>(`/api/v1/orders/${orderId}/courier-pref`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ preferred_courier: courier }),
      }),
    onSuccess: (res) => {
      notifyToast({
        title: 'Courier Preference Saved',
        subtitle: `Preferred courier: ${res.preferred_courier}`,
        tone: 'info',
      })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Courier Pref Failed', subtitle: e.message, tone: 'error' }),
  })

  const updateHandlingFlags = useMutation({
    mutationFn: ({
      orderId,
      leaveAtDoor,
      callBefore,
    }: {
      orderId: string
      leaveAtDoor: boolean
      callBefore: boolean
    }) =>
      apiRequest(`/api/v1/orders/${orderId}/handling-flags`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ leave_at_door: leaveAtDoor, call_before_delivery: callBefore }),
      }),
    onSuccess: () => notifyToast({ title: 'Delivery Handling Updated', tone: 'info' }),
    onError: (e: Error) => notifyToast({ title: 'Handling Failed', subtitle: e.message, tone: 'error' }),
  })

  const [invTaxDrafts, setInvTaxDrafts] = useState<Record<string, string>>({})
  const updateInvoiceRecipient = useMutation({
    mutationFn: ({ orderId, taxId }: { orderId: string; taxId: string }) =>
      apiRequest(`/api/v1/orders/${orderId}/invoice-recipient`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ invoice_recipient_name: 'Tax Invoice Recipient', invoice_tax_id: taxId }),
      }),
    onSuccess: () => notifyToast({ title: 'Order Tax ID Saved', tone: 'info' }),
    onError: (e: Error) => notifyToast({ title: 'Tax ID Failed', subtitle: e.message, tone: 'error' }),
  })

  const reorderToCart = useMutation({
    mutationFn: (orderId: string) =>
      apiRequest<{ added_count: number; skipped_count: number }>(
        `/api/v1/orders/${orderId}/reorder`,
        { method: 'POST', token },
      ),
    onSuccess: (res) => {
      notifyToast({
        title: 'Reordered to Cart!',
        subtitle: `Added ${res.added_count} item(s)${res.skipped_count > 0 ? ` (${res.skipped_count} unavailable)` : ''}`,
      })
      void queryClient.invalidateQueries({ queryKey: ['cart'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Reorder Failed', subtitle: e.message, tone: 'error' }),
  })

  const billingMethods = useQuery({
    queryKey: ['billing-methods', token],
    queryFn: () =>
      apiRequest<{ id: string; kind: string; label: string; masked_last4: string }[]>(
        '/api/v1/billing/methods',
        { token },
      ),
    enabled: Boolean(token),
  })

  const [billLabel, setBillLabel] = useState('')
  const addBillingMethod = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/billing/methods', {
        method: 'POST',
        token,
        body: JSON.stringify({ kind: 'promptpay', label: billLabel.trim(), is_default: true }),
      }),
    onSuccess: () => {
      setBillLabel('')
      notifyToast({ title: 'Billing Method Saved' })
      void queryClient.invalidateQueries({ queryKey: ['billing-methods'] })
    },
  })

  const updateDeliverySlot = useMutation({
    mutationFn: ({ orderId, slot }: { orderId: string; slot: string }) =>
      apiRequest<{ delivery_slot: string }>(`/api/v1/orders/${orderId}/delivery-slot`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ delivery_slot: slot }),
      }),
    onSuccess: (res) => {
      notifyToast({
        title: 'Delivery Slot Updated',
        subtitle: `Preferred slot: ${res.delivery_slot}`,
        tone: 'info',
      })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Slot Update Failed', subtitle: e.message, tone: 'error' }),
  })

  const orders = useQuery({
    queryKey: ['my-orders', token],
    queryFn: () => apiRequest<OrderDto[]>('/api/v1/orders', { token }),
    enabled: Boolean(token),
  })

  const buyerStats = useQuery({
    queryKey: ['buyer-summary-stats', token],
    queryFn: () =>
      apiRequest<{
        total_orders: number
        delivered_orders: number
        total_spent_cents: number
        total_reviews: number
        wishlist_count: number
      }>('/api/v1/orders/summary-stats', { token }),
    enabled: Boolean(token),
  })

  const [shirtSize, setShirtSize] = useState('')
  const [shoeSize, setShoeSize] = useState('')
  const saveSizeProfile = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/auth/me/size-profile', {
        method: 'PUT',
        token,
        body: JSON.stringify({ shirt_size: shirtSize.trim(), shoe_size_eu: shoeSize.trim() }),
      }),
    onSuccess: () => {
      setShirtSize('')
      setShoeSize('')
      notifyToast({ title: 'Size Profile Saved', tone: 'info' })
    },
  })

  const buyAgain = useQuery({
    queryKey: ['buy-again', token],
    queryFn: () =>
      apiRequest<{ id: string; title: string; price_cents: number; currency: string; stock: number }[]>(
        '/api/v1/orders/buy-again',
        { token },
      ),
    enabled: Boolean(token),
  })

  const returns = useQuery({
    queryKey: ['returns', token],
    queryFn: () => apiRequest<ReturnRequestDto[]>('/api/v1/returns', { token }),
    enabled: Boolean(token),
  })

  const addresses = useQuery({
    queryKey: ['addresses', token],
    queryFn: () => apiRequest<AddressDto[]>('/api/v1/addresses', { token }),
    enabled: Boolean(token),
  })

  const orderMessages = useQuery({
    queryKey: ['order-messages', chatOrderId, token],
    queryFn: () =>
      apiRequest<OrderMessageDto[]>(`/api/v1/orders/${chatOrderId}/messages`, { token }),
    enabled: Boolean(token && chatOrderId),
  })

  useEffect(() => {
    if (!chatOrderId || !token) return
    const proto = window.location.protocol === 'https:' ? 'wss' : 'ws'
    const ws = new WebSocket(
      `${proto}://${window.location.host}/ws/orders/${chatOrderId}/chat?token=${encodeURIComponent(token)}`,
    )
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data as string) as OrderMessageDto
        setLiveMessages((prev) =>
          prev.some((m) => m.id === msg.id) ? prev : [...prev, msg],
        )
      } catch {
        // ignore non-json ws frames
      }
    }
    return () => ws.close()
  }, [chatOrderId, token])

  const handleDownloadInvoice = async (orderId: string) => {
    if (!token) return
    const res = await fetch(`/api/v1/orders/${orderId}/invoice?format=html`, {
      headers: { Authorization: `Bearer ${token}` },
    })
    if (!res.ok) return
    const html = await res.text()
    const blob = new Blob([html], { type: 'text/html;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    window.open(url, '_blank', 'noopener,noreferrer')
  }

  const cancelOrder = useMutation({
    mutationFn: (orderId: string) =>
      apiRequest<OrderDto>(`/api/v1/orders/${orderId}/cancel`, {
        method: 'POST',
        token,
      }),
    onSuccess: () => {
      notifyToast({
        title: 'Order Cancelled',
        subtitle: 'Stock has been restored automatically',
        tone: 'info',
      })
      void queryClient.invalidateQueries({ queryKey: ['my-orders'] })
      void queryClient.invalidateQueries({ queryKey: ['products'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Cancel Failed', subtitle: e.message, tone: 'error' }),
  })

  const sendMessage = useMutation({
    mutationFn: ({ orderId, body }: { orderId: string; body: string }) =>
      apiRequest<OrderMessageDto>(`/api/v1/orders/${orderId}/messages`, {
        method: 'POST',
        token,
        body: JSON.stringify({ body }),
      }),
    onSuccess: () => {
      setChatDraft('')
      notifyToast({ title: 'Message Sent', subtitle: 'Delivered to order chat', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: ['order-messages', chatOrderId] })
    },
    onError: (err: Error) => setErrMsg(err.message),
  })

  const submitReturn = useMutation({
    mutationFn: ({ orderId, reason }: { orderId: string; reason: string }) =>
      apiRequest<ReturnRequestDto>(`/api/v1/orders/${orderId}/return`, {
        method: 'POST',
        token,
        body: JSON.stringify({ reason }),
      }),
    onSuccess: () => {
      setReturnOrderId(null)
      setReturnReason('')
      setErrMsg(null)
      notifyToast({
        title: 'Return Requested',
        subtitle: 'Merchant will review and refund to your wallet upon approval',
      })
      void queryClient.invalidateQueries({ queryKey: ['returns'] })
    },
    onError: (err: Error) => setErrMsg(err.message),
  })

  const addAddress = useMutation({
    mutationFn: () =>
      apiRequest<AddressDto>('/api/v1/addresses', {
        method: 'POST',
        token,
        body: JSON.stringify({
          label,
          recipient_name: recipientName,
          phone,
          line1,
          city,
          postal_code: postalCode,
          is_default: true,
        }),
      }),
    onSuccess: () => {
      setRecipientName('')
      setPhone('')
      setLine1('')
      setErrMsg(null)
      void queryClient.invalidateQueries({ queryKey: ['addresses'] })
    },
    onError: (err: Error) => setErrMsg(err.message),
  })

  const deleteAddress = useMutation({
    mutationFn: (id: string) =>
      apiRequest<void>(`/api/v1/addresses/${id}`, { method: 'DELETE', token }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['addresses'] })
    },
  })

  if (!token) {
    return (
      <p className="rounded-xl border border-slate-800 bg-slate-900/50 p-8 text-center text-sm text-slate-400">
        Sign in to view your orders, return requests, and shipping addresses.
      </p>
    )
  }

  const handleAddAddr = (e: FormEvent) => {
    e.preventDefault()
    addAddress.mutate()
  }

  return (
    <div className="grid gap-6 lg:grid-cols-3">
      <div className="space-y-4 lg:col-span-2">
        {errMsg && (
          <p className="rounded-lg border border-rose-800 bg-rose-950/60 px-3 py-2 text-xs text-rose-300">
            {errMsg}
          </p>
        )}

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <h3 className="mb-3 flex items-center gap-2 text-base font-semibold">
            <PackageCheck className="h-4 w-4 text-emerald-400" />
            My Split Orders ({orders.data?.length ?? 0})
          </h3>
          {buyerStats.data && (
            <div className="mb-3 flex flex-wrap gap-3 rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2 font-mono text-[11px] text-slate-300">
              <span>Orders: {buyerStats.data.total_orders}</span>
              <span>Delivered: {buyerStats.data.delivered_orders}</span>
              <span className="text-emerald-300">
                Lifetime Spend: {(buyerStats.data.total_spent_cents / 100).toLocaleString()} THB
              </span>
              <span>Reviews: {buyerStats.data.total_reviews}</span>
              <span>Wishlist: {buyerStats.data.wishlist_count}</span>
            </div>
          )}
          {orders.isLoading ? (
            <CardListSkeleton rows={3} />
          ) : orders.data?.length === 0 && (
            <p className="text-sm text-slate-400">No orders placed yet.</p>
          )}
          <ul className="space-y-3">
            {orders.data?.map((order) => (
              <li
                key={order.id}
                className="rounded-lg border border-slate-800 bg-slate-950/60 p-4 text-sm"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <p className="font-semibold text-slate-100">{order.shop_name}</p>
                    <p className="text-xs text-slate-400">
                      {order.items
                        .map((i) => `${i.product_title_snapshot} ×${i.quantity}`)
                        .join(', ')}
                    </p>
                  </div>
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-emerald-400">
                      {(order.subtotal_cents / 100).toLocaleString()} {order.currency}
                    </span>
                    <span className="rounded bg-slate-800 px-2 py-0.5 text-xs uppercase text-amber-300">
                      {order.status}
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        setLiveMessages([])
                        setChatOrderId(chatOrderId === order.id ? null : order.id)
                      }}
                      className="inline-flex items-center gap-1 rounded bg-sky-500/15 px-2 py-1 text-xs text-sky-300 hover:bg-sky-500/25"
                    >
                      <MessageSquare className="h-3 w-3" />
                      Chat
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleDownloadInvoice(order.id)}
                      className="inline-flex items-center gap-1 rounded bg-emerald-500/15 px-2 py-1 text-xs text-emerald-300 hover:bg-emerald-500/25"
                    >
                      Invoice
                    </button>
                    {(order.status === 'pending_payment' ||
                      order.status === 'paid' ||
                      order.status === 'processing') && (
                      <>
                        <select
                          aria-label="Preferred delivery slot"
                          defaultValue="anytime"
                          onChange={(e) =>
                            updateDeliverySlot.mutate({ orderId: order.id, slot: e.target.value })
                          }
                          className="rounded border border-slate-700 bg-slate-900 px-1.5 py-1 text-[11px] text-slate-200"
                        >
                          <option value="anytime">Slot: Anytime</option>
                          <option value="morning">Morning (09-12)</option>
                          <option value="afternoon">Afternoon (13-17)</option>
                          <option value="evening">Evening (17-20)</option>
                        </select>
                        <select
                          aria-label="Preferred courier"
                          defaultValue="standard"
                          onChange={(e) =>
                            updateCourierPref.mutate({ orderId: order.id, courier: e.target.value })
                          }
                          className="rounded border border-slate-700 bg-slate-900 px-1.5 py-1 text-[11px] text-slate-200"
                        >
                          <option value="standard">Courier: Standard</option>
                          <option value="kerry">Kerry Express</option>
                          <option value="flash">Flash Express</option>
                          <option value="thaipost">Thailand Post</option>
                          <option value="jt">J&amp;T Express</option>
                        </select>
                        <input
                          value={giftDrafts[order.id] ?? ''}
                          onChange={(e) =>
                            setGiftDrafts((prev) => ({ ...prev, [order.id]: e.target.value }))
                          }
                          placeholder="Gift card note..."
                          className="w-28 rounded border border-slate-700 bg-slate-900 px-1.5 py-1 text-[11px] text-slate-200"
                        />
                        <button
                          type="button"
                          disabled={saveGiftMessage.isPending}
                          onClick={() =>
                            saveGiftMessage.mutate({
                              orderId: order.id,
                              message: giftDrafts[order.id] ?? '',
                            })
                          }
                          className="rounded bg-violet-500/20 px-2 py-1 text-[11px] text-violet-300 hover:bg-violet-500/30"
                        >
                          Save Note
                        </button>
                        <button
                          type="button"
                          disabled={updateHandlingFlags.isPending}
                          onClick={() =>
                            updateHandlingFlags.mutate({
                              orderId: order.id,
                              leaveAtDoor: true,
                              callBefore: true,
                            })
                          }
                          className="rounded bg-slate-800 px-2 py-1 text-[11px] text-slate-200 hover:bg-slate-700"
                        >
                          Leave+Call
                        </button>
                        <input
                          value={invTaxDrafts[order.id] ?? ''}
                          onChange={(e) =>
                            setInvTaxDrafts((prev) => ({ ...prev, [order.id]: e.target.value }))
                          }
                          placeholder="Tax ID..."
                          className="w-24 rounded border border-slate-700 bg-slate-900 px-1.5 py-1 font-mono text-[11px] text-slate-200"
                        />
                        <button
                          type="button"
                          disabled={!(invTaxDrafts[order.id] ?? '').trim() || updateInvoiceRecipient.isPending}
                          onClick={() =>
                            updateInvoiceRecipient.mutate({
                              orderId: order.id,
                              taxId: invTaxDrafts[order.id] ?? '',
                            })
                          }
                          className="rounded bg-amber-500/20 px-2 py-1 text-[11px] text-amber-300 hover:bg-amber-500/30 disabled:opacity-40"
                        >
                          Set TaxID
                        </button>
                      </>
                    )}
                    {(order.status === 'pending_payment' || order.status === 'paid') && (
                      <button
                        type="button"
                        disabled={cancelOrder.isPending}
                        onClick={() => cancelOrder.mutate(order.id)}
                        className="inline-flex items-center gap-1 rounded bg-amber-500/15 px-2 py-1 text-xs text-amber-300 hover:bg-amber-500/25"
                      >
                        Cancel
                      </button>
                    )}
                    {order.status === 'shipped' && (
                      <button
                        type="button"
                        disabled={confirmReceipt.isPending}
                        onClick={() => confirmReceipt.mutate(order.id)}
                        className="inline-flex items-center gap-1 rounded bg-emerald-500 px-2 py-1 text-xs font-semibold text-slate-950"
                      >
                        Confirm Receipt (+20 pts)
                      </button>
                    )}
                    <button
                      type="button"
                      disabled={reorderToCart.isPending}
                      onClick={() => reorderToCart.mutate(order.id)}
                      className="inline-flex items-center gap-1 rounded bg-indigo-500/20 px-2 py-1 text-xs text-indigo-300 hover:bg-indigo-500/30"
                    >
                      Reorder
                    </button>
                    <input
                      value={poDrafts[order.id] ?? ''}
                      onChange={(e) =>
                        setPoDrafts((prev) => ({ ...prev, [order.id]: e.target.value }))
                      }
                      placeholder="PO#..."
                      className="w-20 rounded border border-slate-700 bg-slate-900 px-1.5 py-1 font-mono text-[11px] text-slate-200"
                    />
                    <button
                      type="button"
                      disabled={!(poDrafts[order.id] ?? '').trim() || savePoNumber.isPending}
                      onClick={() =>
                        savePoNumber.mutate({
                          orderId: order.id,
                          poNumber: poDrafts[order.id] ?? '',
                        })
                      }
                      className="rounded bg-slate-800 px-2 py-1 text-[11px] text-slate-200 hover:bg-slate-700 disabled:opacity-40"
                    >
                      Set PO
                    </button>
                    {order.status === 'delivered' && (
                      <button
                        type="button"
                        disabled={rateDelivery.isPending}
                        onClick={() => rateDelivery.mutate({ orderId: order.id, rating: 5 })}
                        className="inline-flex items-center gap-1 rounded bg-amber-500/20 px-2 py-1 text-xs text-amber-300 hover:bg-amber-500/30"
                      >
                        Rate Delivery 5★
                      </button>
                    )}
                    {(order.status === 'paid' ||
                      order.status === 'shipped' ||
                      order.status === 'delivered') && (
                      <button
                        type="button"
                        onClick={() => setReturnOrderId(order.id)}
                        className="inline-flex items-center gap-1 rounded bg-rose-500/15 px-2 py-1 text-xs text-rose-300 hover:bg-rose-500/25"
                      >
                        <RotateCcw className="h-3 w-3" />
                        Return
                      </button>
                    )}
                  </div>
                </div>

                {!['cancelled', 'refunded'].includes(order.status) && (
                  <div className="mt-2.5 flex flex-wrap items-center gap-1.5 text-[10px]">
                    {['paid', 'processing', 'shipped', 'delivered'].map((step, idx) => {
                      const stages = ['paid', 'processing', 'shipped', 'delivered']
                      const curIdx = stages.indexOf(order.status)
                      const reached = curIdx >= idx
                      return (
                        <span
                          key={step}
                          className={`rounded-full px-2 py-0.5 uppercase ${
                            reached
                              ? 'bg-emerald-500/20 font-semibold text-emerald-300'
                              : 'bg-slate-800/70 text-slate-500'
                          }`}
                        >
                          {step}
                        </span>
                      )
                    })}
                    {order.tracking_number && (
                      <button
                        type="button"
                        onClick={() => {
                          void navigator.clipboard?.writeText(order.tracking_number ?? '')
                          notifyToast({
                            title: 'Tracking Copied',
                            subtitle: `${order.carrier ?? 'Carrier'}: ${order.tracking_number}`,
                            tone: 'info',
                          })
                        }}
                        className="ml-auto inline-flex items-center gap-1 rounded-full border border-sky-500/40 bg-sky-500/10 px-2.5 py-0.5 font-mono text-[10px] text-sky-300 hover:bg-sky-500/20"
                      >
                        <Truck className="h-3 w-3" />
                        {order.carrier ?? 'Carrier'}: {order.tracking_number}
                        <Copy className="h-2.5 w-2.5" />
                      </button>
                    )}
                  </div>
                )}

                {chatOrderId === order.id && (
                  <div className="mt-3 space-y-2 border-t border-slate-800 pt-3">
                    <div className="max-h-36 space-y-1 overflow-y-auto rounded-lg bg-slate-900/80 p-2 text-xs">
                      {[...(orderMessages.data ?? []), ...liveMessages]
                        .filter((m, idx, arr) => arr.findIndex((x) => x.id === m.id) === idx)
                        .map((m) => (
                          <p key={m.id} className="text-slate-300">
                            <span className="font-semibold text-sky-300">
                              {m.sender_name}:
                            </span>{' '}
                            {m.body}
                          </p>
                        ))}
                    </div>
                    <div className="flex gap-2">
                      <input
                        value={chatDraft}
                        onChange={(e) => setChatDraft(e.target.value)}
                        placeholder="Message seller live (WebSocket)..."
                        className="flex-1 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs"
                      />
                      <button
                        type="button"
                        onClick={() =>
                          sendMessage.mutate({ orderId: order.id, body: chatDraft })
                        }
                        className="inline-flex items-center gap-1 rounded-lg bg-sky-500 px-3 py-1.5 text-xs font-semibold text-slate-950"
                      >
                        <Send className="h-3 w-3" />
                        Send
                      </button>
                    </div>
                  </div>
                )}

                {returnOrderId === order.id && (
                  <div className="mt-3 flex gap-2 border-t border-slate-800 pt-3">
                    <input
                      value={returnReason}
                      onChange={(e) => setReturnReason(e.target.value)}
                      placeholder="Reason for return (e.g. damaged box)..."
                      className="flex-1 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs"
                    />
                    <button
                      type="button"
                      onClick={() => checkDeliveryProof.mutate(order.id)}
                      className="rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1.5 text-xs text-sky-300 hover:border-sky-500"
                    >
                      Delivery Proof
                    </button>
                    <button
                      type="button"
                      onClick={() => checkQcMedia.mutate(order.id)}
                      className="rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1.5 text-xs text-emerald-300 hover:border-emerald-500"
                    >
                      QC Media
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        submitReturn.mutate({
                          orderId: order.id,
                          reason: returnReason,
                        })
                      }
                      className="rounded-lg bg-rose-500 px-3 py-1.5 text-xs font-semibold text-slate-950"
                    >
                      Submit
                    </button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <h3 className="mb-3 flex items-center gap-2 text-base font-semibold">
            <RotateCcw className="h-4 w-4 text-rose-400" />
            Return &amp; Refund Requests ({returns.data?.length ?? 0})
          </h3>
          {returns.data?.length === 0 ? (
            <p className="text-xs text-slate-400">No return requests submitted.</p>
          ) : (
            <ul className="space-y-2 text-xs">
              {returns.data?.map((r) => (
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
        </section>
      </div>

      <section className="h-fit space-y-4 rounded-xl border border-slate-800 bg-slate-900/60 p-5">
        <h3 className="flex items-center gap-2 text-base font-semibold">
          <MapPin className="h-4 w-4 text-sky-400" />
          Shipping Addresses ({addresses.data?.length ?? 0})
        </h3>
        <ul className="space-y-2 text-xs">
          {addresses.data?.map((addr) => (
            <li
              key={addr.id}
              className="flex items-start justify-between rounded-lg border border-slate-800 bg-slate-950/60 p-3"
            >
              <div>
                <p className="font-semibold text-slate-100">
                  {addr.label} {addr.is_default ? '· Default' : ''}
                </p>
                <p className="text-slate-300">
                  {addr.recipient_name} ({addr.phone})
                </p>
                <p className="text-slate-400">
                  {addr.line1}, {addr.city} {addr.postal_code}
                </p>
              </div>
              <button
                type="button"
                onClick={() => deleteAddress.mutate(addr.id)}
                className="text-slate-500 hover:text-rose-400"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            </li>
          ))}
        </ul>

        <form onSubmit={handleAddAddr} className="space-y-2 border-t border-slate-800 pt-3">
          <p className="text-xs font-medium text-slate-400">Add Shipping Address</p>
          <div className="grid grid-cols-2 gap-2">
            <input
              value={label}
              onChange={(e) => setLabel(e.target.value)}
              placeholder="Label"
              className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
            />
            <input
              value={phone}
              onChange={(e) => setPhone(e.target.value)}
              placeholder="Phone"
              required
              className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
            />
          </div>
          <input
            value={recipientName}
            onChange={(e) => setRecipientName(e.target.value)}
            placeholder="Recipient full name"
            required
            className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
          />
          <input
            value={line1}
            onChange={(e) => setLine1(e.target.value)}
            placeholder="Street address"
            required
            className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
          />
          <div className="grid grid-cols-2 gap-2">
            <input
              value={city}
              onChange={(e) => setCity(e.target.value)}
              placeholder="City"
              required
              className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
            />
            <input
              value={postalCode}
              onChange={(e) => setPostalCode(e.target.value)}
              placeholder="Postal code"
              required
              className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
            />
          </div>
          <button
            type="submit"
            disabled={addAddress.isPending}
            className="w-full rounded-lg bg-sky-500 py-1.5 text-xs font-semibold text-slate-950 hover:bg-sky-400"
          >
            Save Address
          </button>
        </form>

        <div className="mt-6 space-y-3 border-t border-slate-800 pt-5">
          <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3.5 text-xs space-y-2">
            <p className="font-semibold text-pink-300">
              Saved Gift Recipients ({giftRecipients.data?.length ?? 0})
            </p>
            {giftRecipients.data && giftRecipients.data.length > 0 && (
              <ul className="space-y-1">
                {giftRecipients.data.map((g) => (
                  <li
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
                  </li>
                ))}
              </ul>
            )}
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
          <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3.5 text-xs space-y-2">
            <p className="font-semibold text-indigo-300">
              Saved Space / Room Fit Presets ({spacePresets.data?.length ?? 0})
            </p>
            {spacePresets.data && spacePresets.data.length > 0 && (
              <ul className="space-y-1">
                {spacePresets.data.map((sp) => (
                  <li
                    key={sp.id}
                    className="flex items-center justify-between rounded bg-slate-900 px-2.5 py-1 font-mono text-[11px]"
                  >
                    <span>
                      <strong className="font-sans text-slate-200">{sp.label}</strong> —{' '}
                      {sp.width_cm} × {sp.depth_cm} cm
                    </span>
                    <button
                      type="button"
                      onClick={() => deleteSpacePreset.mutate(sp.id)}
                      className="font-sans text-slate-500 hover:text-rose-400"
                    >
                      Remove
                    </button>
                  </li>
                ))}
              </ul>
            )}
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
            <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3.5 text-xs space-y-2">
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
          {referrals.data && (
            <div className="rounded-xl border border-emerald-800/50 bg-emerald-950/20 p-3.5 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <p className="font-semibold text-emerald-300">
                    Invite Friends &amp; Earn +100 THB Wallet Credit
                  </p>
                  <p className="text-slate-400">
                    Code:{' '}
                    <strong className="font-mono text-slate-100">
                      {referrals.data.referral_code}
                    </strong>{' '}
                    · {referrals.data.total_referrals} referral(s) · Earned{' '}
                    {(referrals.data.total_earned_cents / 100).toLocaleString()} THB
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard?.writeText(referrals.data.referral_code)
                    notifyToast({
                      title: 'Referral Code Copied',
                      subtitle: referrals.data.referral_code,
                      tone: 'info',
                    })
                  }}
                  className="rounded-lg bg-emerald-500/20 px-2.5 py-1 font-semibold text-emerald-300 hover:bg-emerald-500/30"
                >
                  Copy Code
                </button>
              </div>
            </div>
          )}
          <h4 className="text-sm font-semibold text-slate-100">
            Account Security (2FA TOTP &amp; Active Sessions)
          </h4>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => setup2fa.mutate()}
              className="rounded-lg bg-emerald-500/20 px-3 py-1.5 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/30"
            >
              Setup 2FA TOTP
            </button>
            <button
              type="button"
              onClick={() => disable2fa.mutate()}
              className="rounded-lg border border-slate-700 px-3 py-1.5 text-xs text-slate-300 hover:bg-slate-800"
            >
              Disable 2FA
            </button>
            <button
              type="button"
              onClick={async () => {
                if (!token) return
                const res = await fetch('/api/v1/auth/me/export', {
                  headers: { Authorization: `Bearer ${token}` },
                })
                if (!res.ok) return
                const text = await res.text()
                const blob = new Blob([text], { type: 'application/json;charset=utf-8' })
                const url = URL.createObjectURL(blob)
                const a = document.createElement('a')
                a.href = url
                a.download = 'my-marketplace-data.json'
                a.click()
                URL.revokeObjectURL(url)
                notifyToast({
                  title: 'Personal Data Exported',
                  subtitle: 'PDPA / GDPR JSON archive downloaded',
                })
              }}
              className="rounded-lg border border-sky-700/60 bg-sky-500/10 px-3 py-1.5 text-xs font-medium text-sky-300 hover:bg-sky-500/20"
            >
              Export My Data (PDPA)
            </button>
          </div>
          {totpSetup && (
            <div className="space-y-2 rounded-lg border border-emerald-500/30 bg-slate-950/70 p-3 text-xs">
              <p className="font-mono text-[11px] text-slate-300">
                Secret: {totpSetup.secret}
              </p>
              <div className="flex gap-2">
                <input
                  value={totpCode}
                  onChange={(e) => setTotpCode(e.target.value)}
                  placeholder="6-digit TOTP code"
                  className="flex-1 rounded border border-slate-700 bg-slate-900 px-2.5 py-1 text-xs"
                />
                <button
                  type="button"
                  onClick={() => verify2fa.mutate()}
                  className="rounded bg-emerald-500 px-3 py-1 font-semibold text-slate-950"
                >
                  Verify
                </button>
              </div>
            </div>
          )}
          <div className="space-y-1.5 text-xs">
            <p className="font-medium text-slate-400">
              Active Sessions ({sessions.data?.length ?? 0})
            </p>
            {sessions.data?.slice(0, 5).map((s) => (
              <div
                key={s.id}
                className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-2.5 py-1.5"
              >
                <span className="font-mono text-[11px] text-slate-300">
                  {s.id.slice(0, 8)} · exp {new Date(s.expires_at).toLocaleDateString()}
                </span>
                <button
                  type="button"
                  onClick={() => revokeSession.mutate(s.id)}
                  className="rounded bg-rose-500/15 px-2 py-0.5 text-[11px] text-rose-300 hover:bg-rose-500/25"
                >
                  Revoke
                </button>
              </div>
            ))}
          </div>
          <div className="space-y-1.5 border-t border-slate-800 pt-3 text-xs">
            <p className="font-medium text-slate-400">
              Saved Billing Methods ({billingMethods.data?.length ?? 0})
            </p>
            <div className="flex gap-2">
              <input
                value={billLabel}
                onChange={(e) => setBillLabel(e.target.value)}
                placeholder="e.g. Personal PromptPay..."
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-xs"
              />
              <button
                type="button"
                disabled={billLabel.trim().length < 2 || addBillingMethod.isPending}
                onClick={() => addBillingMethod.mutate()}
                className="rounded bg-emerald-500 px-2.5 py-1 text-xs font-semibold text-slate-950 disabled:opacity-40"
              >
                Save
              </button>
            </div>
            {billingMethods.data?.slice(0, 4).map((m) => (
              <div
                key={m.id}
                className="flex items-center justify-between rounded border border-slate-800 bg-slate-950/60 px-2.5 py-1 font-mono text-[11px] text-slate-300"
              >
                <span>
                  {m.kind}: {m.label} {m.masked_last4 ? `••••${m.masked_last4}` : ''}
                </span>
              </div>
            ))}
          </div>
          <div className="space-y-1.5 border-t border-slate-800 pt-3 text-xs">
            <p className="font-medium text-slate-400">Saved Size Profile</p>
            <div className="flex gap-2">
              <input
                value={shirtSize}
                onChange={(e) => setShirtSize(e.target.value)}
                placeholder="Shirt (S/M/L)"
                className="w-24 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-xs"
              />
              <input
                value={shoeSize}
                onChange={(e) => setShoeSize(e.target.value)}
                placeholder="Shoe EU (42)"
                className="w-24 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-xs"
              />
              <button
                type="button"
                disabled={(!shirtSize.trim() && !shoeSize.trim()) || saveSizeProfile.isPending}
                onClick={() => saveSizeProfile.mutate()}
                className="rounded bg-sky-500 px-2.5 py-1 text-xs font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Size
              </button>
            </div>
          </div>
        </div>
      </section>
    </div>
  )
}
