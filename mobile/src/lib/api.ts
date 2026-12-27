import { Platform } from 'react-native';

const DEFAULT_API_URL =
  Platform.OS === 'android' ? 'http://10.0.2.2:8090' : 'http://localhost:8090';

export const API_BASE_URL =
  process.env.EXPO_PUBLIC_API_URL?.replace(/\/$/, '') || DEFAULT_API_URL;

export interface UserDto {
  id: string;
  email: string;
  display_name: string;
  role: 'buyer' | 'seller' | 'admin';
  created_at: string;
}

export interface AuthResponse {
  access_token: string;
  refresh_token: string;
  token_type: string;
  user: UserDto;
}

export interface ProductSummary {
  id: string;
  shop_id: string;
  category_id: string | null;
  title: string;
  slug: string;
  description: string;
  image_url: string | null;
  price_cents: number;
  currency: string;
  stock: number;
  is_active: boolean;
  created_at: string;
}

export interface ProductListResponse {
  items: ProductSummary[];
  page: number;
  page_size: number;
  total: number;
  cached: boolean;
}

export interface ProductVariantDto {
  id: string;
  product_id: string;
  sku: string;
  label: string;
  price_cents: number;
  stock: number;
}

export interface ReviewDto {
  id: string;
  product_id: string;
  buyer_name: string;
  rating: number;
  comment: string;
  created_at: string;
}

export interface ProductReviewsResponse {
  product_id: string;
  average_rating: number;
  review_count: number;
  items: ReviewDto[];
}

export interface AddressDto {
  id: string;
  label: string;
  recipient_name: string;
  phone: string;
  line1: string;
  city: string;
  postal_code: string;
  is_default: boolean;
}

export interface OrderItemDto {
  id: string;
  order_id: string;
  product_id: string;
  product_title_snapshot: string;
  unit_price_cents: number;
  quantity: number;
}

export interface OrderDto {
  id: string;
  checkout_id: string;
  buyer_id: string;
  shop_id: string;
  shop_name: string;
  subtotal_cents: number;
  currency: string;
  status: string;
  created_at: string;
  items: OrderItemDto[];
}

export interface CheckoutResponse {
  checkout_id: string;
  idempotency_key: string;
  subtotal_cents: number;
  discount_cents: number;
  total_cents: number;
  currency: string;
  coupon_code: string | null;
  payment_status: string;
  orders: OrderDto[];
}

export interface NotificationDto {
  id: string;
  title: string;
  body: string;
  kind: string;
  is_read: boolean;
  created_at: string;
}

export interface OrderMessageDto {
  id: string;
  order_id: string;
  sender_id: string;
  sender_name: string;
  body: string;
  created_at: string;
}

export interface FlashSaleDto {
  id: string;
  product_id: string;
  product_title: string;
  original_price_cents: number;
  sale_price_cents: number;
  max_qty: number;
  sold_qty: number;
  ends_at: string;
}

export interface WalletResponse {
  balance_cents: number;
  points: number;
  ledger: {
    id: string;
    delta_cents: number;
    delta_points: number;
    reason: string;
    created_at: string;
  }[];
}

export interface ShipmentDto {
  id: string;
  order_id: string;
  carrier: string;
  tracking_number: string;
  stage: string;
  updated_at: string;
}

interface ErrorEnvelope {
  error?: { code?: string; message?: string };
}

let mobileRefreshInFlight: Promise<string | null> | null = null;

async function tryMobileRefresh(): Promise<string | null> {
  const { useAuthStore } = await import('../store/auth');
  const { refreshToken, updateTokens, logout } = useAuthStore.getState();
  if (!refreshToken) return null;

  if (!mobileRefreshInFlight) {
    mobileRefreshInFlight = (async () => {
      try {
        const res = await fetch(`${API_BASE_URL}/api/v1/auth/refresh`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ refresh_token: refreshToken }),
        });
        if (!res.ok) {
          logout();
          return null;
        }
        const data = (await res.json()) as AuthResponse;
        updateTokens(data.access_token, data.refresh_token);
        return data.access_token;
      } catch {
        return null;
      } finally {
        mobileRefreshInFlight = null;
      }
    })();
  }
  return mobileRefreshInFlight;
}

export async function apiFetch<T>(
  path: string,
  init: RequestInit & { token?: string | null; _retried?: boolean } = {}
): Promise<T> {
  const { token, headers, _retried, ...rest } = init;
  const response = await fetch(`${API_BASE_URL}${path}`, {
    ...rest,
    headers: {
      'Content-Type': 'application/json',
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
      ...(headers ?? {}),
    },
  });

  if (
    response.status === 401 &&
    token &&
    !_retried &&
    !path.startsWith('/api/v1/auth/refresh') &&
    !path.startsWith('/api/v1/auth/login')
  ) {
    const freshToken = await tryMobileRefresh();
    if (freshToken) {
      return apiFetch<T>(path, { ...init, token: freshToken, _retried: true });
    }
  }

  if (!response.ok) {
    let message = `API error ${response.status}`;
    try {
      const body = (await response.json()) as ErrorEnvelope;
      if (body.error?.message) message = body.error.message;
    } catch {
      // ignore non-JSON body
    }
    throw new Error(message);
  }

  if (response.status === 204) {
    return undefined as T;
  }

  return response.json() as Promise<T>;
}

export function fetchProducts(
  query?: string,
  sort?: string,
  page = 1
): Promise<ProductListResponse> {
  const params = new URLSearchParams();
  params.set('page', String(page));
  if (query?.trim()) params.set('q', query.trim());
  if (sort && sort !== 'newest') params.set('sort', sort);
  const qs = params.toString();
  return apiFetch<ProductListResponse>(`/api/v1/products${qs ? `?${qs}` : ''}`);
}

export function fetchProduct(id: string): Promise<ProductSummary> {
  return apiFetch<ProductSummary>(`/api/v1/products/${id}`);
}

export function fetchVariants(productId: string): Promise<ProductVariantDto[]> {
  return apiFetch<ProductVariantDto[]>(`/api/v1/products/${productId}/variants`);
}

export function fetchReviews(productId: string): Promise<ProductReviewsResponse> {
  return apiFetch<ProductReviewsResponse>(`/api/v1/products/${productId}/reviews`);
}

export function submitReview(
  token: string,
  productId: string,
  rating: number,
  comment: string
): Promise<ReviewDto> {
  return apiFetch<ReviewDto>(`/api/v1/products/${productId}/reviews`, {
    method: 'POST',
    token,
    body: JSON.stringify({ rating, comment }),
  });
}

export function fetchWishlist(token: string): Promise<ProductSummary[]> {
  return apiFetch<ProductSummary[]>('/api/v1/wishlist', { token });
}

export function toggleWishlistItem(
  token: string,
  productId: string,
  currentlySaved: boolean
): Promise<void> {
  return apiFetch<void>(`/api/v1/wishlist/${productId}`, {
    method: currentlySaved ? 'DELETE' : 'POST',
    token,
  });
}

export function fetchAddresses(token: string): Promise<AddressDto[]> {
  return apiFetch<AddressDto[]>('/api/v1/addresses', { token });
}

export function loginRequest(email: string, password: string): Promise<AuthResponse> {
  return apiFetch<AuthResponse>('/api/v1/auth/login', {
    method: 'POST',
    body: JSON.stringify({ email, password }),
  });
}

export function registerRequest(
  email: string,
  password: string,
  displayName: string,
  role: 'buyer' | 'seller' = 'buyer'
): Promise<AuthResponse> {
  return apiFetch<AuthResponse>('/api/v1/auth/register', {
    method: 'POST',
    body: JSON.stringify({ email, password, display_name: displayName, role }),
  });
}

export function logoutRequest(token: string, refreshToken?: string | null): Promise<void> {
  return apiFetch<void>('/api/v1/auth/logout', {
    method: 'POST',
    token,
    body: JSON.stringify({ refresh_token: refreshToken ?? undefined }),
  });
}

export function createCheckoutRequest(
  token: string,
  items: { product_id: string; variant_id?: string; quantity: number }[],
  couponCode?: string,
  useWallet = false
): Promise<CheckoutResponse> {
  const idempotencyKey = `rn-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
  return apiFetch<CheckoutResponse>('/api/v1/checkouts', {
    method: 'POST',
    token,
    headers: { 'Idempotency-Key': idempotencyKey },
    body: JSON.stringify({
      items,
      coupon_code: couponCode?.trim() || undefined,
      use_wallet: useWallet,
    }),
  });
}

export function fetchFlashSales(): Promise<FlashSaleDto[]> {
  return apiFetch<FlashSaleDto[]>('/api/v1/flash-sales');
}

export function fetchWallet(token: string): Promise<WalletResponse> {
  return apiFetch<WalletResponse>('/api/v1/wallet', { token });
}

export function topupWallet(token: string, amountCents = 50000): Promise<WalletResponse> {
  return apiFetch<WalletResponse>('/api/v1/wallet/topup', {
    method: 'POST',
    token,
    body: JSON.stringify({ amount_cents: amountCents }),
  });
}

export function fetchOrderShipment(token: string, orderId: string): Promise<ShipmentDto> {
  return apiFetch<ShipmentDto>(`/api/v1/orders/${orderId}/shipment`, { token });
}

export function forgotPasswordRequest(email: string): Promise<{ message: string; dev_token?: string }> {
  return apiFetch('/api/v1/auth/forgot-password', {
    method: 'POST',
    body: JSON.stringify({ email }),
  });
}

export function resetPasswordRequest(token: string, newPassword: string): Promise<{ message: string }> {
  return apiFetch('/api/v1/auth/reset-password', {
    method: 'POST',
    body: JSON.stringify({ token, new_password: newPassword }),
  });
}

export function fetchProductImages(
  productId: string
): Promise<{ id: string; url: string; alt_text: string; is_primary: boolean }[]> {
  return apiFetch(`/api/v1/products/${productId}/images`);
}

export function fetchRelatedProducts(productId: string): Promise<ProductSummary[]> {
  return apiFetch<ProductSummary[]>(`/api/v1/products/${productId}/related`);
}

export function syncServerCart(
  token: string,
  items: { product_id: string; variant_id?: string; quantity: number }[],
  merge = false
): Promise<unknown> {
  return apiFetch('/api/v1/cart/items', {
    method: 'PUT',
    token,
    body: JSON.stringify({ items, merge }),
  });
}

export function fetchMyOrders(token: string): Promise<OrderDto[]> {
  return apiFetch<OrderDto[]>('/api/v1/orders', { token });
}

export function requestOrderReturn(
  token: string,
  orderId: string,
  reason: string
): Promise<unknown> {
  return apiFetch(`/api/v1/orders/${orderId}/return`, {
    method: 'POST',
    token,
    body: JSON.stringify({ reason }),
  });
}

export function fetchNotifications(token: string): Promise<NotificationDto[]> {
  return apiFetch<NotificationDto[]>('/api/v1/notifications', { token });
}

export function fetchOrderMessages(
  token: string,
  orderId: string
): Promise<OrderMessageDto[]> {
  return apiFetch<OrderMessageDto[]>(`/api/v1/orders/${orderId}/messages`, { token });
}

export function postOrderMessage(
  token: string,
  orderId: string,
  body: string
): Promise<OrderMessageDto> {
  return apiFetch<OrderMessageDto>(`/api/v1/orders/${orderId}/messages`, {
    method: 'POST',
    token,
    body: JSON.stringify({ body }),
  });
}

export interface ProductQuestionDto {
  id: string;
  product_id: string;
  buyer_id: string;
  buyer_name: string;
  question: string;
  answer: string | null;
  created_at: string;
}

export function fetchProductQuestions(productId: string): Promise<ProductQuestionDto[]> {
  return apiFetch<ProductQuestionDto[]>(`/api/v1/products/${productId}/questions`);
}

export function askProductQuestion(
  token: string,
  productId: string,
  question: string
): Promise<ProductQuestionDto> {
  return apiFetch<ProductQuestionDto>(`/api/v1/products/${productId}/questions`, {
    method: 'POST',
    token,
    body: JSON.stringify({ question }),
  });
}

export function subscribeBackInStock(token: string, productId: string): Promise<void> {
  return apiFetch<void>(`/api/v1/products/${productId}/notify-stock`, {
    method: 'POST',
    token,
  });
}

export function cancelMyOrder(token: string, orderId: string): Promise<OrderDto> {
  return apiFetch<OrderDto>(`/api/v1/orders/${orderId}/cancel`, {
    method: 'POST',
    token,
  });
}

export interface ProductPriceTierDto {
  id: string;
  product_id: string;
  min_qty: number;
  unit_price_cents: number;
}

export function fetchProductPriceTiers(productId: string): Promise<ProductPriceTierDto[]> {
  return apiFetch<ProductPriceTierDto[]>(`/api/v1/products/${productId}/price-tiers`);
}

export function suggestProducts(q: string): Promise<
  { id: string; title: string; slug: string; price_cents: number; currency: string; stock: number }[]
> {
  return apiFetch(`/api/v1/products/suggest?q=${encodeURIComponent(q)}&limit=6`);
}

export function fetchMyReferrals(token: string): Promise<{
  referral_code: string;
  total_referrals: number;
  total_earned_cents: number;
}> {
  return apiFetch('/api/v1/referrals/me', { token });
}

export function subscribePriceAlert(
  token: string,
  productId: string,
  targetPriceCents: number
): Promise<void> {
  return apiFetch<void>(`/api/v1/products/${productId}/price-alert`, {
    method: 'POST',
    token,
    body: JSON.stringify({ target_price_cents: targetPriceCents }),
  });
}

export function fetchTrendingProducts(): Promise<ProductSummary[]> {
  return apiFetch<ProductSummary[]>('/api/v1/products/trending');
}

export function redeemGiftCard(token: string, code: string): Promise<WalletResponse> {
  return apiFetch<WalletResponse>('/api/v1/gift-cards/redeem', {
    method: 'POST',
    token,
    body: JSON.stringify({ code }),
  });
}
