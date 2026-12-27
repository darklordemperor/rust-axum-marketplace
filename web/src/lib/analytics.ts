const SESSION_KEY = 'marketplace_analytics_session_v1'

function getSessionId(): string {
  if (typeof window === 'undefined') return 'ssr-session'
  let id = sessionStorage.getItem(SESSION_KEY)
  if (!id) {
    id = `sess_${Date.now()}_${Math.random().toString(36).slice(2, 10)}`
    sessionStorage.setItem(SESSION_KEY, id)
  }
  return id
}

export type FunnelEventType =
  | 'view_product'
  | 'add_to_cart'
  | 'checkout_started'
  | 'order_paid'

export function trackFunnelEvent(
  eventType: FunnelEventType,
  opts?: { productId?: string; orderId?: string; valueCents?: number },
): void {
  if (typeof fetch === 'undefined') return
  void fetch('/api/v1/analytics/events', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      session_id: getSessionId(),
      event_type: eventType,
      product_id: opts?.productId,
      order_id: opts?.orderId,
      value_cents: opts?.valueCents ?? 0,
    }),
  }).catch(() => {
    // non-blocking analytics
  })
}
