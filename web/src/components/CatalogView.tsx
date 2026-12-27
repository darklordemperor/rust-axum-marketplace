import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  ChevronLeft,
  ChevronRight,
  Heart,
  Scale,
  Search,
  ShoppingCart,
  Sparkles,
  Store,
  X,
} from 'lucide-react'
import { useEffect, useState } from 'react'

import {
  type CategoryDto,
  type ProductListResponse,
  type ProductSummary,
  type ProductVariantDto,
  type ShopDto,
  apiRequest,
} from '../lib/api'
import { trackFunnelEvent } from '../lib/analytics'
import { type DisplayCurrency, formatDisplayPrice } from '../lib/i18n'
import { notifyToast } from '../lib/toast'
import { parseUrlState, syncUrlState } from '../lib/urlState'
import { ProductDetailModal } from './ProductDetailModal'
import { Select } from './Select'
import { ShopStorefrontModal } from './ShopStorefrontModal'
import { ProductGridSkeleton } from './Skeleton'

const RECENT_SEARCHES_KEY = 'marketplace_recent_searches_v1'
const RECENTLY_VIEWED_KEY = 'marketplace_recently_viewed_v1'
const PAGE_SIZE = 24

interface Props {
  token: string | null
  wishlistIds: Set<string>
  currency?: DisplayCurrency
  rates?: Record<string, number>
  onAddToCart: (p: ProductSummary, variant?: ProductVariantDto) => void
}

export function CatalogView({
  token,
  wishlistIds,
  currency = 'THB',
  rates = { THB: 1, USD: 0.029, JPY: 4.45, EUR: 0.027 },
  onAddToCart,
}: Props) {
  const queryClient = useQueryClient()
  const initialUrl = parseUrlState(window.location.search)
  const [search, setSearch] = useState(initialUrl.q)
  const [debouncedSearch, setDebouncedSearch] = useState(initialUrl.q)
  const [searchFocused, setSearchFocused] = useState(false)
  const [recentSearches, setRecentSearches] = useState<string[]>(() => {
    try {
      const raw = localStorage.getItem(RECENT_SEARCHES_KEY)
      return raw ? (JSON.parse(raw) as string[]) : []
    } catch {
      return []
    }
  })
  const [page, setPage] = useState(initialUrl.page)
  const [categoryId, setCategoryId] = useState('')
  const [shopId, setShopId] = useState('')
  const [minPrice, setMinPrice] = useState('')
  const [maxPrice, setMaxPrice] = useState('')
  const [inStockOnly, setInStockOnly] = useState(false)
  const [featuredOnly, setFeaturedOnly] = useState(false)
  const [preorderOnly, setPreorderOnly] = useState(false)
  const [selectedTag, setSelectedTag] = useState('')
  const [sort, setSort] = useState<'newest' | 'price_asc' | 'price_desc'>('newest')
  const [selectedProduct, setSelectedProduct] = useState<ProductSummary | null>(null)
  const [storefrontSlug, setStorefrontSlug] = useState<string | null>(initialUrl.shopSlug)

  useEffect(() => {
    syncUrlState({
      q: debouncedSearch,
      page,
      productId: selectedProduct?.id ?? null,
      shopSlug: storefrontSlug,
    })
  }, [debouncedSearch, page, selectedProduct, storefrontSlug])

  useEffect(() => {
    if (!initialUrl.productId) return
    void apiRequest<ProductSummary>(`/api/v1/products/${initialUrl.productId}`)
      .then((p) => setSelectedProduct(p))
      .catch(() => {})
    // Run once on initial deep-link load
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  const [compareItems, setCompareItems] = useState<ProductSummary[]>([])
  const [recentlyViewed, setRecentlyViewed] = useState<ProductSummary[]>(() => {
    try {
      const raw = localStorage.getItem(RECENTLY_VIEWED_KEY)
      return raw ? (JSON.parse(raw) as ProductSummary[]) : []
    } catch {
      return []
    }
  })

  const openProduct = (p: ProductSummary) => {
    trackFunnelEvent('view_product', { productId: p.id, valueCents: p.price_cents })
    if (token) {
      void apiRequest(`/api/v1/products/${p.id}/view`, { method: 'POST', token }).catch(() => {})
    }
    setSelectedProduct(p)
    setRecentlyViewed((prev) => {
      const next = [p, ...prev.filter((x) => x.id !== p.id)].slice(0, 6)
      localStorage.setItem(RECENTLY_VIEWED_KEY, JSON.stringify(next))
      return next
    })
  }

  const banners = useQuery({
    queryKey: ['storefront-banners'],
    queryFn: () =>
      apiRequest<
        { id: string; title: string; subtitle: string; cta_label: string; cta_url: string }[]
      >('/api/v1/banners'),
  })

  const toggleCompare = (p: ProductSummary) => {
    setCompareItems((prev) => {
      if (prev.some((x) => x.id === p.id)) {
        return prev.filter((x) => x.id !== p.id)
      }
      if (prev.length >= 3) {
        notifyToast({
          title: 'Compare Limit Reached',
          subtitle: 'You can compare up to 3 products at once.',
          tone: 'info',
        })
        return prev
      }
      return [...prev, p]
    })
  }

  const activeFilterCount =
    (debouncedSearch ? 1 : 0) +
    (categoryId ? 1 : 0) +
    (shopId ? 1 : 0) +
    (minPrice.trim() ? 1 : 0) +
    (maxPrice.trim() ? 1 : 0) +
    (inStockOnly ? 1 : 0) +
    (sort !== 'newest' ? 1 : 0)

  const clearAllFilters = () => {
    setSearch('')
    setDebouncedSearch('')
    setCategoryId('')
    setShopId('')
    setMinPrice('')
    setMaxPrice('')
    setInStockOnly(false)
    setSort('newest')
    setPage(1)
  }

  useEffect(() => {
    const id = window.setTimeout(() => {
      const trimmed = search.trim()
      setDebouncedSearch(trimmed)
      setPage(1)
      if (trimmed.length >= 2) {
        setRecentSearches((prev) => {
          const next = [trimmed, ...prev.filter((s) => s !== trimmed)].slice(0, 5)
          localStorage.setItem(RECENT_SEARCHES_KEY, JSON.stringify(next))
          return next
        })
      }
    }, 250)
    return () => window.clearTimeout(id)
  }, [search])

  const categories = useQuery({
    queryKey: ['categories'],
    queryFn: () => apiRequest<CategoryDto[]>('/api/v1/categories'),
  })

  const shops = useQuery({
    queryKey: ['shops'],
    queryFn: () => apiRequest<ShopDto[]>('/api/v1/shops'),
  })

  const facets = useQuery({
    queryKey: ['product-facets'],
    queryFn: () =>
      apiRequest<{
        total_active: number
        in_stock_count: number
        verified_shop_count: number
        under_500_count: number
        mid_500_2000_count: number
        over_2000_count: number
        categories: { id: string; name: string; count: number }[]
      }>('/api/v1/products/facets'),
    staleTime: 60_000,
  })

  const trending = useQuery({
    queryKey: ['products-trending'],
    queryFn: () => apiRequest<ProductSummary[]>('/api/v1/products/trending'),
    staleTime: 60_000,
  })

  const popularTags = useQuery({
    queryKey: ['popular-tags'],
    queryFn: () => apiRequest<{ tag: string; product_count: number }[]>('/api/v1/tags/popular'),
    staleTime: 60_000,
  })

  const [activeSuggestIdx, setActiveSuggestIdx] = useState(-1)

  const suggestions = useQuery({
    queryKey: ['search-suggestions-trgm', debouncedSearch],
    queryFn: () =>
      apiRequest<
        { id: string; title: string; slug: string; price_cents: number; currency: string; stock: number }[]
      >(`/api/v1/products/suggest?q=${encodeURIComponent(debouncedSearch)}&limit=6`),
    enabled: debouncedSearch.length >= 2 && searchFocused,
  })

  const fetchProductsPage = (targetPage: number) => {
    const params = new URLSearchParams()
    params.set('page', String(targetPage))
    params.set('page_size', String(PAGE_SIZE))
    if (debouncedSearch) params.set('q', debouncedSearch)
    if (categoryId) params.set('category_id', categoryId)
    if (shopId) params.set('shop_id', shopId)
    if (minPrice.trim()) params.set('min_price', String(Math.round(Number(minPrice) * 100)))
    if (maxPrice.trim()) params.set('max_price', String(Math.round(Number(maxPrice) * 100)))
    if (inStockOnly) params.set('in_stock', 'true')
    if (featuredOnly) params.set('featured', 'true')
    if (preorderOnly) params.set('preorder', 'true')
    if (selectedTag) params.set('tag', selectedTag)
    if (sort !== 'newest') params.set('sort', sort)
    return apiRequest<ProductListResponse>(`/api/v1/products?${params.toString()}`)
  }

  const products = useQuery({
    queryKey: [
      'products',
      debouncedSearch,
      categoryId,
      shopId,
      minPrice,
      maxPrice,
      inStockOnly,
      featuredOnly,
      preorderOnly,
      selectedTag,
      sort,
      page,
    ],
    queryFn: () => fetchProductsPage(page),
  })

  const toggleWishlist = useMutation({
    mutationFn: ({ id, saved }: { id: string; saved: boolean }) =>
      apiRequest<void>(`/api/v1/wishlist/${id}`, {
        method: saved ? 'DELETE' : 'POST',
        token,
      }),
    onMutate: async (vars) => {
      await queryClient.cancelQueries({ queryKey: ['wishlist', token] })
      const previous = queryClient.getQueryData<ProductSummary[]>(['wishlist', token])
      const targetProd = products.data?.items.find((p) => p.id === vars.id)
      queryClient.setQueryData<ProductSummary[]>(['wishlist', token], (old = []) => {
        if (vars.saved) return old.filter((p) => p.id !== vars.id)
        if (targetProd && !old.some((p) => p.id === vars.id)) return [targetProd, ...old]
        return old
      })
      return { previous }
    },
    onError: (err: Error, _vars, ctx) => {
      if (ctx?.previous) {
        queryClient.setQueryData(['wishlist', token], ctx.previous)
      }
      notifyToast({ title: 'Wishlist Update Failed', subtitle: err.message, tone: 'error' })
    },
    onSuccess: (_data, vars) => {
      notifyToast({
        title: vars.saved ? 'Removed from Wishlist' : 'Saved to Wishlist',
        tone: vars.saved ? 'info' : 'success',
      })
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: ['wishlist'] })
    },
  })

  const selectedShop = shops.data?.find((s) => s.id === shopId)
  const total = products.data?.total ?? 0
  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE))
  const startIdx = total === 0 ? 0 : (page - 1) * PAGE_SIZE + 1
  const endIdx = Math.min(page * PAGE_SIZE, total)

  return (
    <div className="space-y-5">
      {banners.data && banners.data[0] && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-emerald-500/30 bg-gradient-to-r from-emerald-950/60 via-slate-900 to-sky-950/50 px-5 py-3.5">
          <div>
            <p className="text-sm font-bold text-emerald-300">{banners.data[0].title}</p>
            {banners.data[0].subtitle && (
              <p className="text-xs text-slate-300">{banners.data[0].subtitle}</p>
            )}
          </div>
          <span className="rounded-lg bg-emerald-500/20 px-3 py-1 text-xs font-semibold text-emerald-200">
            {banners.data[0].cta_label}
          </span>
        </div>
      )}
      <div className="flex flex-wrap items-center gap-2 text-xs">
        <button
          type="button"
          onClick={() => {
            setFeaturedOnly((v) => !v)
            setPage(1)
          }}
          className={`rounded-full border px-3 py-1 font-medium transition ${
            featuredOnly
              ? 'border-amber-500 bg-amber-500/20 text-amber-200'
              : 'border-slate-800 bg-slate-900/60 text-slate-300 hover:border-slate-700'
          }`}
        >
          ★ Featured
        </button>
        <button
          type="button"
          onClick={() => {
            setPreorderOnly((v) => !v)
            setPage(1)
          }}
          className={`rounded-full border px-3 py-1 font-medium transition ${
            preorderOnly
              ? 'border-violet-500 bg-violet-500/20 text-violet-200'
              : 'border-slate-800 bg-slate-900/60 text-slate-300 hover:border-slate-700'
          }`}
        >
          Pre-Order
        </button>
        {popularTags.data?.slice(0, 6).map((t) => (
          <button
            key={t.tag}
            type="button"
            onClick={() => {
              setSelectedTag((prev) => (prev === t.tag ? '' : t.tag))
              setPage(1)
            }}
            className={`rounded-full border px-2.5 py-1 font-mono text-[11px] transition ${
              selectedTag === t.tag
                ? 'border-emerald-500 bg-emerald-500/20 text-emerald-200'
                : 'border-slate-800 bg-slate-950/60 text-slate-400 hover:text-slate-200'
            }`}
          >
            #{t.tag} ({t.product_count})
          </button>
        ))}
      </div>
      <div className="flex flex-wrap items-center gap-3 rounded-xl border border-slate-800 bg-slate-900/60 p-4">
        <div className="relative min-w-56 flex-1">
          <Search className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-slate-400" />
          <input
            value={search}
            onFocus={() => setSearchFocused(true)}
            onBlur={() => window.setTimeout(() => setSearchFocused(false), 180)}
            onChange={(e) => {
              setSearch(e.target.value)
              setActiveSuggestIdx(-1)
            }}
            onKeyDown={(e) => {
              const list = suggestions.data ?? []
              if (e.key === 'ArrowDown' && list.length > 0) {
                e.preventDefault()
                setActiveSuggestIdx((i) => (i + 1) % list.length)
              } else if (e.key === 'ArrowUp' && list.length > 0) {
                e.preventDefault()
                setActiveSuggestIdx((i) => (i <= 0 ? list.length - 1 : i - 1))
              } else if (e.key === 'Enter' && activeSuggestIdx >= 0 && list[activeSuggestIdx]) {
                e.preventDefault()
                setSearch(list[activeSuggestIdx].title)
                setSearchFocused(false)
              }
            }}
            placeholder="Search 2,000+ products (typo-tolerant fuzzy search)..."
            className="w-full rounded-lg border border-slate-700 bg-slate-950 py-2 pl-9 pr-3 text-sm focus:border-emerald-500 focus:outline-none"
          />

          {searchFocused &&
            ((suggestions.data && suggestions.data.length > 0) ||
              (search.trim().length === 0 && recentSearches.length > 0)) && (
              <div className="absolute left-0 right-0 z-40 mt-1.5 rounded-xl border border-slate-700 bg-slate-900/95 p-2 shadow-2xl backdrop-blur">
                {search.trim().length === 0 && recentSearches.length > 0 ? (
                  <div className="space-y-1.5">
                    <p className="px-2 text-[11px] font-semibold uppercase text-slate-400">
                      Recent Searches
                    </p>
                    <div className="flex flex-wrap gap-1.5 px-1">
                      {recentSearches.map((term) => (
                        <button
                          key={term}
                          type="button"
                          onMouseDown={() => setSearch(term)}
                          className="rounded-full border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs text-slate-200 hover:border-emerald-500"
                        >
                          {term}
                        </button>
                      ))}
                    </div>
                  </div>
                ) : (
                  <ul className="space-y-1">
                    {suggestions.data?.map((item, idx) => (
                      <li key={item.id}>
                        <button
                          type="button"
                          onMouseDown={() => {
                            setSearch(item.title)
                            setSearchFocused(false)
                          }}
                          className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs ${
                            idx === activeSuggestIdx
                              ? 'bg-emerald-500/20 text-emerald-200'
                              : 'hover:bg-slate-800'
                          }`}
                        >
                          <span className="truncate font-medium text-slate-100">
                            {item.title}
                          </span>
                          <span className="shrink-0 font-mono text-emerald-400">
                            {formatDisplayPrice(item.price_cents, currency, rates)}
                          </span>
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}
        </div>

        <Select
          ariaLabel="Category filter"
          value={categoryId}
          onChange={(v) => {
            setCategoryId(v)
            setPage(1)
          }}
          options={[
            { value: '', label: 'All Categories' },
            ...(categories.data ?? []).map((c) => ({ value: c.id, label: c.name })),
          ]}
        />

        <Select
          ariaLabel="Shop filter"
          value={shopId}
          onChange={(v) => {
            setShopId(v)
            setPage(1)
          }}
          options={[
            { value: '', label: 'All Shops' },
            ...(shops.data ?? []).map((s) => ({ value: s.id, label: s.name })),
          ]}
        />

        {selectedShop && (
          <button
            type="button"
            onClick={() => setStorefrontSlug(selectedShop.slug)}
            className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/20"
          >
            <Store className="h-3.5 w-3.5" />
            Visit Storefront
          </button>
        )}

        <input
          type="number"
          min="0"
          value={minPrice}
          onChange={(e) => {
            setMinPrice(e.target.value)
            setPage(1)
          }}
          placeholder="Min THB"
          className="w-24 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-2 text-sm"
        />
        <input
          type="number"
          min="0"
          value={maxPrice}
          onChange={(e) => {
            setMaxPrice(e.target.value)
            setPage(1)
          }}
          placeholder="Max THB"
          className="w-24 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-2 text-sm"
        />

        <Select
          ariaLabel="Sort products"
          value={sort}
          onChange={(v) => {
            setSort(v as 'newest' | 'price_asc' | 'price_desc')
            setPage(1)
          }}
          options={[
            { value: 'newest', label: 'Sort: Newest' },
            { value: 'price_asc', label: 'Price: Low → High' },
            { value: 'price_desc', label: 'Price: High → Low' },
          ]}
        />

        <label className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-200">
          <input
            type="checkbox"
            checked={inStockOnly}
            onChange={(e) => {
              setInStockOnly(e.target.checked)
              setPage(1)
            }}
          />
          In Stock Only
        </label>

        {activeFilterCount > 0 && (
          <button
            type="button"
            onClick={clearAllFilters}
            className="inline-flex items-center gap-1 rounded-lg border border-rose-500/40 bg-rose-500/10 px-2.5 py-2 text-xs font-medium text-rose-300 hover:bg-rose-500/20"
          >
            <X className="h-3.5 w-3.5" />
            Clear ({activeFilterCount})
          </button>
        )}

        {products.data?.cached && (
          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2.5 py-1 text-xs font-medium text-emerald-300">
            <Sparkles className="h-3 w-3" />
            Redis Cached
          </span>
        )}
      </div>

      {recentlyViewed.length > 0 && (
        <section className="rounded-xl border border-slate-800 bg-slate-900/40 p-3.5">
          <div className="mb-2 flex items-center justify-between">
            <p className="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
              Recently Viewed
            </p>
            <button
              type="button"
              onClick={() => {
                setRecentlyViewed([])
                localStorage.removeItem(RECENTLY_VIEWED_KEY)
              }}
              className="text-[11px] text-slate-500 hover:text-slate-300"
            >
              Clear
            </button>
          </div>
          <div className="flex gap-2.5 overflow-x-auto pb-1">
            {recentlyViewed.map((rv) => (
              <button
                key={rv.id}
                type="button"
                onClick={() => openProduct(rv)}
                className="flex w-48 shrink-0 items-center gap-2.5 rounded-lg border border-slate-800 bg-slate-950/70 p-2 text-left hover:border-emerald-500/50"
              >
                {rv.image_url && (
                  <img
                    src={rv.image_url}
                    alt={rv.title}
                    loading="lazy"
                    decoding="async"
                    className="h-10 w-10 shrink-0 rounded object-cover"
                  />
                )}
                <div className="min-w-0">
                  <p className="truncate text-xs font-medium text-slate-100">{rv.title}</p>
                  <p className="font-mono text-[11px] text-emerald-400">
                    {formatDisplayPrice(rv.price_cents, currency, rates)}
                  </p>
                </div>
              </button>
            ))}
          </div>
        </section>
      )}

      {facets.data && (
        <div className="flex flex-wrap items-center gap-2 text-[11px]">
          <button
            type="button"
            onClick={() => {
              setInStockOnly((v) => !v)
              setPage(1)
            }}
            className={`rounded-full border px-2.5 py-1 ${
              inStockOnly
                ? 'border-emerald-500 bg-emerald-500/15 text-emerald-300'
                : 'border-slate-800 bg-slate-900/70 text-slate-300 hover:border-slate-600'
            }`}
          >
            In Stock ({facets.data.in_stock_count.toLocaleString()})
          </button>
          <button
            type="button"
            onClick={() => {
              setMinPrice('')
              setMaxPrice('500')
              setPage(1)
            }}
            className="rounded-full border border-slate-800 bg-slate-900/70 px-2.5 py-1 text-slate-300 hover:border-slate-600"
          >
            Under 500 THB ({facets.data.under_500_count.toLocaleString()})
          </button>
          <button
            type="button"
            onClick={() => {
              setMinPrice('500')
              setMaxPrice('2000')
              setPage(1)
            }}
            className="rounded-full border border-slate-800 bg-slate-900/70 px-2.5 py-1 text-slate-300 hover:border-slate-600"
          >
            500–2,000 THB ({facets.data.mid_500_2000_count.toLocaleString()})
          </button>
          <button
            type="button"
            onClick={() => {
              setMinPrice('2000')
              setMaxPrice('')
              setPage(1)
            }}
            className="rounded-full border border-slate-800 bg-slate-900/70 px-2.5 py-1 text-slate-300 hover:border-slate-600"
          >
            2,000+ THB ({facets.data.over_2000_count.toLocaleString()})
          </button>
          <span className="ml-auto font-mono text-slate-500">
            Verified Shop Items: {facets.data.verified_shop_count.toLocaleString()}
          </span>
        </div>
      )}

      {trending.data && trending.data.length > 0 && !debouncedSearch && page === 1 && (
        <section className="rounded-xl border border-amber-800/40 bg-slate-900/50 p-3.5">
          <p className="mb-2 text-xs font-semibold uppercase tracking-wider text-amber-300">
            Trending Now (7-Day Top Picks)
          </p>
          <div className="flex gap-2.5 overflow-x-auto pb-1">
            {trending.data.slice(0, 6).map((tp) => (
              <button
                key={tp.id}
                type="button"
                onClick={() => openProduct(tp)}
                className="flex w-52 shrink-0 items-center gap-2.5 rounded-lg border border-slate-800 bg-slate-950/70 p-2 text-left hover:border-amber-500/50"
              >
                {tp.image_url && (
                  <img
                    src={tp.image_url}
                    alt={tp.title}
                    loading="lazy"
                    decoding="async"
                    className="h-10 w-10 shrink-0 rounded object-cover"
                  />
                )}
                <div className="min-w-0">
                  <p className="truncate text-xs font-medium text-slate-100">{tp.title}</p>
                  <p className="font-mono text-[11px] text-emerald-400">
                    {formatDisplayPrice(tp.price_cents, currency, rates)}
                  </p>
                </div>
              </button>
            ))}
          </div>
        </section>
      )}

      {products.isLoading && <ProductGridSkeleton count={6} />}

      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {products.data?.items.map((product) => {
          const isSaved = wishlistIds.has(product.id)
          const shopForProduct = shops.data?.find((s) => s.id === product.shop_id)
          return (
            <div
              key={product.id}
              className="flex flex-col justify-between rounded-xl border border-slate-800 bg-slate-900/60 p-4 transition hover:border-slate-700"
            >
              <div>
                <button
                  type="button"
                  onClick={() => openProduct(product)}
                  className="mb-3 block w-full overflow-hidden rounded-lg bg-slate-950 text-left"
                >
                  {product.image_url ? (
                    <img
                      src={product.image_url}
                      alt={product.title}
                      className="h-36 w-full object-cover transition hover:scale-105"
                    />
                  ) : (
                    <div className="flex h-36 items-center justify-center bg-gradient-to-br from-slate-800 to-slate-950 text-xs text-slate-400">
                      Click for details &amp; reviews
                    </div>
                  )}
                </button>

                <div className="flex items-start justify-between gap-2">
                  <button
                    type="button"
                    onClick={() => openProduct(product)}
                    className="text-left text-sm font-semibold text-slate-100 hover:text-emerald-400"
                  >
                    {product.title}
                  </button>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      aria-label="Compare product"
                      onClick={() => toggleCompare(product)}
                      className={`rounded-lg p-1 hover:bg-slate-800 ${
                        compareItems.some((c) => c.id === product.id)
                          ? 'text-emerald-400'
                          : 'text-slate-400'
                      }`}
                    >
                      <Scale className="h-4 w-4" />
                    </button>
                    {token && (
                      <button
                        type="button"
                        aria-label="Toggle wishlist"
                        onClick={() =>
                          toggleWishlist.mutate({ id: product.id, saved: isSaved })
                        }
                        className="rounded-lg p-1 text-slate-400 hover:bg-slate-800"
                      >
                        <Heart
                          className={`h-4 w-4 ${
                            isSaved ? 'fill-rose-500 text-rose-500' : ''
                          }`}
                        />
                      </button>
                    )}
                  </div>
                </div>

                {shopForProduct && (
                  <button
                    type="button"
                    onClick={() => setStorefrontSlug(shopForProduct.slug)}
                    className="mt-1 inline-flex items-center gap-1 text-[11px] text-sky-400 hover:underline"
                  >
                    <Store className="h-3 w-3" />
                    {shopForProduct.name}
                  </button>
                )}

                <p className="mt-1 line-clamp-2 text-xs text-slate-400">
                  {product.description}
                </p>
              </div>

              <div className="mt-4 flex items-center justify-between pt-2">
                <div>
                  <p className="font-mono text-sm font-bold text-emerald-400">
                    {formatDisplayPrice(product.price_cents, currency, rates)}
                  </p>
                  <p className="text-[11px] text-slate-400">Stock: {product.stock}</p>
                </div>

                <button
                  type="button"
                  disabled={product.stock === 0}
                  onClick={() => onAddToCart(product)}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400 disabled:opacity-40"
                >
                  <ShoppingCart className="h-3.5 w-3.5" />
                  {product.stock === 0 ? 'Sold Out' : 'Add'}
                </button>
              </div>
            </div>
          )
        })}
      </div>

      {total > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-800 bg-slate-900/60 px-4 py-3 text-xs text-slate-300">
          <span>
            Showing <strong className="text-slate-100">{startIdx.toLocaleString()}</strong>–
            <strong className="text-slate-100">{endIdx.toLocaleString()}</strong> of{' '}
            <strong className="text-emerald-400">{total.toLocaleString()}</strong> products
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={page <= 1}
              onClick={() => setPage((p) => Math.max(1, p - 1))}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-700 px-3 py-1.5 hover:bg-slate-800 disabled:opacity-40"
            >
              <ChevronLeft className="h-3.5 w-3.5" />
              Prev
            </button>
            <span className="font-mono text-slate-200">
              Page {page} / {totalPages}
            </span>
            <button
              type="button"
              disabled={page >= totalPages}
              onMouseEnter={() => {
                if (page < totalPages) {
                  void queryClient.prefetchQuery({
                    queryKey: [
                      'products',
                      debouncedSearch,
                      categoryId,
                      shopId,
                      minPrice,
                      maxPrice,
                      inStockOnly,
                      sort,
                      page + 1,
                    ],
                    queryFn: () => fetchProductsPage(page + 1),
                  })
                }
              }}
              onClick={() => {
                setPage((p) => Math.min(totalPages, p + 1))
                window.scrollTo({ top: 0, behavior: 'smooth' })
              }}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-700 px-3 py-1.5 hover:bg-slate-800 disabled:opacity-40"
            >
              Next
              <ChevronRight className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      )}

      {compareItems.length > 0 && (
        <section className="sticky bottom-4 z-30 rounded-2xl border border-emerald-500/40 bg-slate-900/95 p-4 shadow-2xl shadow-black/70 backdrop-blur">
          <div className="mb-3 flex items-center justify-between">
            <h4 className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-emerald-300">
              <Scale className="h-4 w-4" />
              Compare Products ({compareItems.length}/3)
            </h4>
            <button
              type="button"
              onClick={() => setCompareItems([])}
              className="text-xs text-slate-400 hover:text-slate-100"
            >
              Clear Compare
            </button>
          </div>
          <div className="grid gap-3 sm:grid-cols-3">
            {compareItems.map((item) => (
              <div
                key={item.id}
                className="flex flex-col justify-between rounded-xl border border-slate-800 bg-slate-950/70 p-3 text-xs"
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <p className="font-semibold text-slate-100">{item.title}</p>
                    <button
                      type="button"
                      onClick={() => toggleCompare(item)}
                      className="text-slate-500 hover:text-slate-200"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </div>
                  <p className="mt-1 font-mono font-bold text-emerald-400">
                    {formatDisplayPrice(item.price_cents, currency, rates)}
                  </p>
                  <p className="text-[11px] text-slate-400">Stock: {item.stock}</p>
                  <p className="mt-1 line-clamp-2 text-[11px] text-slate-400">
                    {item.description}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={item.stock === 0}
                  onClick={() => onAddToCart(item)}
                  className="mt-2 w-full rounded-lg bg-emerald-500 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
                >
                  + Add to Cart
                </button>
              </div>
            ))}
          </div>
        </section>
      )}

      {selectedProduct && (
        <ProductDetailModal
          product={selectedProduct}
          token={token}
          onClose={() => setSelectedProduct(null)}
          onAddToCart={onAddToCart}
        />
      )}

      {storefrontSlug && (
        <ShopStorefrontModal
          slug={storefrontSlug}
          token={token}
          currency={currency}
          rates={rates}
          onClose={() => setStorefrontSlug(null)}
          onFilterShop={(sid) => {
            setShopId(sid)
            setPage(1)
          }}
        />
      )}
    </div>
  )
}
