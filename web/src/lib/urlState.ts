export type AppTab =
  | 'catalog'
  | 'wishlist'
  | 'cart'
  | 'orders'
  | 'commerce'
  | 'seller'
  | 'infra'
  | 'render-lab'

const VALID_TABS: ReadonlySet<string> = new Set([
  'catalog',
  'wishlist',
  'cart',
  'orders',
  'commerce',
  'seller',
  'infra',
  'render-lab',
])

export interface UrlAppState {
  tab: AppTab
  productId: string | null
  shopSlug: string | null
  q: string
  page: number
}

export function parseUrlState(search: string): UrlAppState {
  const params = new URLSearchParams(search)
  const rawTab = params.get('tab') ?? 'catalog'
  const tab: AppTab = VALID_TABS.has(rawTab) ? (rawTab as AppTab) : 'catalog'
  const productId = params.get('product')?.trim() || null
  const shopSlug = params.get('shop')?.trim() || null
  const q = params.get('q') ?? ''
  const rawPage = Number(params.get('page') ?? '1')
  const page = Number.isFinite(rawPage) && rawPage >= 1 ? Math.floor(rawPage) : 1
  return { tab, productId, shopSlug, q, page }
}

export function buildUrlSearch(
  currentSearch: string,
  patch: Partial<UrlAppState>,
): string {
  const next = new URLSearchParams(currentSearch)
  if (patch.tab !== undefined) {
    if (patch.tab === 'catalog') next.delete('tab')
    else next.set('tab', patch.tab)
  }
  if (patch.productId !== undefined) {
    if (patch.productId) next.set('product', patch.productId)
    else next.delete('product')
  }
  if (patch.shopSlug !== undefined) {
    if (patch.shopSlug) next.set('shop', patch.shopSlug)
    else next.delete('shop')
  }
  if (patch.q !== undefined) {
    if (patch.q.trim()) next.set('q', patch.q.trim())
    else next.delete('q')
  }
  if (patch.page !== undefined) {
    if (patch.page > 1) next.set('page', String(patch.page))
    else next.delete('page')
  }
  const serialized = next.toString()
  return serialized ? `?${serialized}` : ''
}

export function syncUrlState(patch: Partial<UrlAppState>): void {
  if (typeof window === 'undefined') return
  const nextSearch = buildUrlSearch(window.location.search, patch)
  const nextUrl = `${window.location.pathname}${nextSearch}${window.location.hash}`
  window.history.replaceState(null, '', nextUrl)
}
