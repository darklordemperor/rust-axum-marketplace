export interface HealthResponse {
  status: string
  service: string
  architecture: string
  database: string
  redis: string
  kafka: string
  storage: string
}

export interface MetricsResponse {
  service: string
  uptime_seconds: number
  total_requests: number
  outbox_published: number
  outbox_pending: number
  db_connected: boolean
  redis_connected: boolean
  kafka_connected: boolean
}

export interface OutboxEventDto {
  id: string
  aggregate_type: string
  aggregate_id: string
  topic: string
  event_type: string
  status: string
  attempts: number
  created_at: string
  published_at: string | null
}

export interface UserDto {
  id: string
  email: string
  display_name: string
  role: 'buyer' | 'seller' | 'admin'
  created_at: string
}

export interface AuthResponse {
  access_token: string
  token_type: string
  user: UserDto
}

export interface AddressDto {
  id: string
  label: string
  recipient_name: string
  phone: string
  line1: string
  city: string
  postal_code: string
  is_default: boolean
}

export interface CategoryDto {
  id: string
  name: string
  slug: string
}

export interface ShopDto {
  id: string
  owner_id: string
  name: string
  slug: string
  description: string
  status: string
  created_at: string
}

export interface SellerAnalyticsDto {
  total_shops: number
  active_products: number
  total_orders: number
  gross_revenue_cents: number
  pending_fulfillment_orders: number
  open_return_requests: number
}

export interface ProductSummary {
  id: string
  shop_id: string
  category_id: string | null
  title: string
  slug: string
  description: string
  image_url: string | null
  price_cents: number
  currency: string
  stock: number
  is_active: boolean
  created_at: string
}

export interface ProductListResponse {
  items: ProductSummary[]
  page: number
  page_size: number
  total: number
  cached: boolean
}

export interface ReviewDto {
  id: string
  product_id: string
  buyer_id: string
  buyer_name: string
  rating: number
  comment: string
  created_at: string
}

export interface ProductReviewsResponse {
  product_id: string
  average_rating: number
  review_count: number
  items: ReviewDto[]
}

export interface OrderItemDto {
  id: string
  order_id: string
  product_id: string
  product_title_snapshot: string
  unit_price_cents: number
  quantity: number
}

export interface OrderDto {
  id: string
  checkout_id: string
  buyer_id: string
  shop_id: string
  shop_name: string
  subtotal_cents: number
  currency: string
  status: string
  created_at: string
  items: OrderItemDto[]
}

export interface CheckoutResponse {
  checkout_id: string
  idempotency_key: string
  subtotal_cents: number
  discount_cents: number
  total_cents: number
  currency: string
  coupon_code: string | null
  payment_status: string
  orders: OrderDto[]
}

export interface ReturnRequestDto {
  id: string
  order_id: string
  buyer_id: string
  shop_name: string
  reason: string
  status: string
  resolution_note: string
  created_at: string
}

export interface CouponDto {
  id: string
  shop_id: string | null
  code: string
  discount_percent: number
  min_subtotal_cents: number
  max_uses: number
  used_count: number
  is_active: boolean
}

export interface NotificationDto {
  id: string
  title: string
  body: string
  kind: string
  is_read: boolean
  created_at: string
}

export interface UploadResponse {
  object_key: string
  url: string
}

interface ErrorEnvelope {
  error?: { code?: string; message?: string }
}

export async function apiRequest<T>(
  path: string,
  options: RequestInit & { token?: string | null } = {},
): Promise<T> {
  const { token, headers, ...rest } = options
  const res = await fetch(path, {
    ...rest,
    headers: {
      'Content-Type': 'application/json',
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
      ...(headers ?? {}),
    },
  })

  if (!res.ok) {
    let message = `Request failed (${res.status})`
    try {
      const body = (await res.json()) as ErrorEnvelope
      if (body.error?.message) message = body.error.message
    } catch {
      // ignore non-json error body
    }
    throw new Error(message)
  }

  if (res.status === 204) {
    return undefined as T
  }

  return res.json() as Promise<T>
}

export async function uploadProductImage(
  token: string,
  file: File,
): Promise<UploadResponse> {
  const formData = new FormData()
  formData.append('file', file)
  const res = await fetch('/api/v1/uploads/product-image', {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}` },
    body: formData,
  })
  if (!res.ok) {
    throw new Error(`Upload failed (${res.status})`)
  }
  return res.json() as Promise<UploadResponse>
}
