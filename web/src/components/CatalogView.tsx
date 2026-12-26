import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Heart, Search, ShoppingCart, Sparkles } from 'lucide-react'
import { useState } from 'react'

import {
  type CategoryDto,
  type ProductListResponse,
  type ProductSummary,
  type ProductVariantDto,
  type ShopDto,
  apiRequest,
} from '../lib/api'
import { ProductDetailModal } from './ProductDetailModal'

interface Props {
  token: string | null
  wishlistIds: Set<string>
  onAddToCart: (p: ProductSummary, variant?: ProductVariantDto) => void
}

export function CatalogView({ token, wishlistIds, onAddToCart }: Props) {
  const queryClient = useQueryClient()
  const [search, setSearch] = useState('')
  const [categoryId, setCategoryId] = useState('')
  const [shopId, setShopId] = useState('')
  const [minPrice, setMinPrice] = useState('')
  const [maxPrice, setMaxPrice] = useState('')
  const [sort, setSort] = useState<'newest' | 'price_asc' | 'price_desc'>('newest')
  const [selectedProduct, setSelectedProduct] = useState<ProductSummary | null>(null)

  const categories = useQuery({
    queryKey: ['categories'],
    queryFn: () => apiRequest<CategoryDto[]>('/api/v1/categories'),
  })

  const shops = useQuery({
    queryKey: ['shops'],
    queryFn: () => apiRequest<ShopDto[]>('/api/v1/shops'),
  })

  const products = useQuery({
    queryKey: ['products', search, categoryId, shopId, minPrice, maxPrice, sort],
    queryFn: () => {
      const params = new URLSearchParams()
      if (search.trim()) params.set('q', search.trim())
      if (categoryId) params.set('category_id', categoryId)
      if (shopId) params.set('shop_id', shopId)
      if (minPrice.trim()) params.set('min_price', String(Math.round(Number(minPrice) * 100)))
      if (maxPrice.trim()) params.set('max_price', String(Math.round(Number(maxPrice) * 100)))
      if (sort !== 'newest') params.set('sort', sort)
      const qs = params.toString()
      return apiRequest<ProductListResponse>(`/api/v1/products${qs ? `?${qs}` : ''}`)
    },
  })

  const toggleWishlist = useMutation({
    mutationFn: ({ id, saved }: { id: string; saved: boolean }) =>
      apiRequest<void>(`/api/v1/wishlist/${id}`, {
        method: saved ? 'DELETE' : 'POST',
        token,
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['wishlist'] })
    },
  })

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center gap-3 rounded-xl border border-slate-800 bg-slate-900/60 p-4">
        <div className="relative min-w-[220px] flex-1">
          <Search className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-slate-400" />
          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search products by title or description..."
            className="w-full rounded-lg border border-slate-700 bg-slate-950 py-2 pl-9 pr-3 text-sm"
          />
        </div>

        <select
          value={categoryId}
          onChange={(e) => setCategoryId(e.target.value)}
          className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm"
        >
          <option value="">All Categories</option>
          {categories.data?.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>

        <select
          value={shopId}
          onChange={(e) => setShopId(e.target.value)}
          className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm"
        >
          <option value="">All Shops</option>
          {shops.data?.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>

        <input
          type="number"
          min="0"
          value={minPrice}
          onChange={(e) => setMinPrice(e.target.value)}
          placeholder="Min THB"
          className="w-24 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-2 text-sm"
        />
        <input
          type="number"
          min="0"
          value={maxPrice}
          onChange={(e) => setMaxPrice(e.target.value)}
          placeholder="Max THB"
          className="w-24 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-2 text-sm"
        />

        <select
          value={sort}
          onChange={(e) =>
            setSort(e.target.value as 'newest' | 'price_asc' | 'price_desc')
          }
          className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm"
        >
          <option value="newest">Sort: Newest</option>
          <option value="price_asc">Price: Low → High</option>
          <option value="price_desc">Price: High → Low</option>
        </select>

        {products.data?.cached && (
          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2.5 py-1 text-xs font-medium text-emerald-300">
            <Sparkles className="h-3 w-3" />
            Redis Cached
          </span>
        )}
      </div>

      {products.isLoading && (
        <p className="text-sm text-slate-400">Loading marketplace catalog...</p>
      )}

      {products.isSuccess && products.data.items.length === 0 && (
        <p className="rounded-xl border border-slate-800 bg-slate-900/40 p-8 text-center text-sm text-slate-400">
          No matching products found.
        </p>
      )}

      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {products.data?.items.map((item) => {
          const isSaved = wishlistIds.has(item.id)
          return (
            <div
              key={item.id}
              className="flex flex-col justify-between rounded-xl border border-slate-800 bg-slate-900/60 p-4 transition hover:border-slate-700"
            >
              <div>
                {item.image_url ? (
                  <img
                    src={item.image_url}
                    alt={item.title}
                    className="mb-3 h-36 w-full cursor-pointer rounded-lg object-cover"
                    onClick={() => setSelectedProduct(item)}
                  />
                ) : (
                  <div
                    onClick={() => setSelectedProduct(item)}
                    className="mb-3 flex h-32 cursor-pointer items-center justify-center rounded-lg bg-gradient-to-br from-slate-800 to-slate-950 text-xs text-slate-500"
                  >
                    Click for details &amp; reviews
                  </div>
                )}

                <div className="flex items-start justify-between gap-2">
                  <button
                    type="button"
                    onClick={() => setSelectedProduct(item)}
                    className="text-left text-sm font-semibold text-slate-100 hover:text-emerald-300"
                  >
                    {item.title}
                  </button>
                  {token && (
                    <button
                      type="button"
                      onClick={() =>
                        toggleWishlist.mutate({ id: item.id, saved: isSaved })
                      }
                      title={isSaved ? 'Remove from wishlist' : 'Save to wishlist'}
                      className="rounded p-1 hover:bg-slate-800"
                    >
                      <Heart
                        className={`h-4 w-4 ${
                          isSaved ? 'fill-rose-500 text-rose-500' : 'text-slate-400'
                        }`}
                      />
                    </button>
                  )}
                </div>
                <p className="mt-1 line-clamp-2 text-xs text-slate-400">
                  {item.description}
                </p>
              </div>

              <div className="mt-4 flex items-center justify-between border-t border-slate-800 pt-3">
                <div>
                  <p className="font-mono text-sm font-bold text-emerald-400">
                    {(item.price_cents / 100).toLocaleString()} {item.currency}
                  </p>
                  <p className="text-[11px] text-slate-400">Stock: {item.stock}</p>
                </div>
                <button
                  type="button"
                  disabled={item.stock === 0}
                  onClick={() => onAddToCart(item)}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400 disabled:opacity-50"
                >
                  <ShoppingCart className="h-3.5 w-3.5" />
                  Add
                </button>
              </div>
            </div>
          )
        })}
      </div>

      {selectedProduct && (
        <ProductDetailModal
          product={selectedProduct}
          token={token}
          onClose={() => setSelectedProduct(null)}
          onAddToCart={onAddToCart}
        />
      )}
    </div>
  )
}
