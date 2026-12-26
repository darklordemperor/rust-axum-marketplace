import { useQuery } from '@tanstack/react-query'
import {
  Command,
  Globe,
  Package,
  Search,
  ShoppingCart,
  Store,
  X,
} from 'lucide-react'
import { useEffect, useState } from 'react'

import { type ProductListResponse, type ProductSummary, apiRequest } from '../lib/api'
import { type DisplayCurrency, type Locale } from '../lib/i18n'
import { type AppTab } from '../lib/urlState'

interface Props {
  open: boolean
  onClose: () => void
  locale: Locale
  currency: DisplayCurrency
  onToggleLocale: () => void
  onSelectCurrency: (c: DisplayCurrency) => void
  onNavigateTab: (tab: AppTab) => void
  onOpenProduct: (product: ProductSummary) => void
}

const TAB_SHORTCUTS: { tab: AppTab; label: string; hint: string }[] = [
  { tab: 'catalog', label: 'Catalog', hint: 'Browse 2,000+ products' },
  { tab: 'wishlist', label: 'Wishlist', hint: 'Saved favorites' },
  { tab: 'cart', label: 'Cart & Checkout', hint: 'Review cart items' },
  { tab: 'orders', label: 'Orders & Addresses', hint: 'Tracking, invoices & 2FA' },
  { tab: 'commerce', label: 'Flash Sales & Wallet', hint: 'Deals, wallet & admin tools' },
  { tab: 'seller', label: 'Seller Console', hint: 'Fulfillment, Q&A & CSV export' },
  { tab: 'infra', label: 'Inbox & Infra', hint: 'Notifications, Kafka & metrics' },
]

export function CommandPalette({
  open,
  onClose,
  locale,
  currency,
  onToggleLocale,
  onSelectCurrency,
  onNavigateTab,
  onOpenProduct,
}: Props) {
  const [query, setQuery] = useState('')
  const [debounced, setDebounced] = useState('')

  useEffect(() => {
    const t = setTimeout(() => setDebounced(query.trim()), 200)
    return () => clearTimeout(t)
  }, [query])

  useEffect(() => {
    if (!open) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        onClose()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [open, onClose])

  const productMatches = useQuery({
    queryKey: ['cmd-palette-products', debounced],
    queryFn: () =>
      apiRequest<ProductListResponse>(
        `/api/v1/products?q=${encodeURIComponent(debounced)}&page_size=6`,
      ),
    enabled: open && debounced.length >= 2,
  })

  if (!open) return null

  const filteredTabs = TAB_SHORTCUTS.filter(
    (t) =>
      !query.trim() ||
      t.label.toLowerCase().includes(query.toLowerCase()) ||
      t.hint.toLowerCase().includes(query.toLowerCase()),
  )

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/70 p-4 pt-20 backdrop-blur-xs"
      onClick={onClose}
    >
      <div
        role="dialog"
        aria-label="Command Palette"
        className="w-full max-w-xl overflow-hidden rounded-2xl border border-slate-700 bg-slate-900 shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-2 border-b border-slate-800 px-4 py-3">
          <Search className="h-4 w-4 text-emerald-400" />
          <input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search products, jump to tabs, or run quick actions..."
            className="flex-1 bg-transparent text-sm text-slate-100 placeholder:text-slate-500 focus:outline-none"
          />
          <kbd className="rounded border border-slate-700 bg-slate-950 px-1.5 py-0.5 font-mono text-[10px] text-slate-400">
            ESC
          </kbd>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close Command Palette"
            className="rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="max-h-96 overflow-y-auto p-3 space-y-4">
          {debounced.length >= 2 && (
            <div>
              <p className="mb-1.5 px-2 text-[10px] font-semibold uppercase tracking-wider text-slate-500">
                Matching Products
              </p>
              {productMatches.isLoading ? (
                <p className="px-2 py-1 text-xs text-slate-400">Searching...</p>
              ) : productMatches.data?.items.length === 0 ? (
                <p className="px-2 py-1 text-xs text-slate-500">No products found.</p>
              ) : (
                <ul className="space-y-1">
                  {productMatches.data?.items.map((p) => (
                    <li key={p.id}>
                      <button
                        type="button"
                        onClick={() => {
                          onOpenProduct(p)
                          onClose()
                        }}
                        className="flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-left text-xs text-slate-200 hover:bg-slate-800"
                      >
                        <span className="flex items-center gap-2 truncate">
                          <Package className="h-3.5 w-3.5 text-emerald-400" />
                          <span className="truncate">{p.title}</span>
                        </span>
                        <span className="font-mono text-emerald-400">
                          {(p.price_cents / 100).toLocaleString()} {p.currency}
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}

          <div>
            <p className="mb-1.5 px-2 text-[10px] font-semibold uppercase tracking-wider text-slate-500">
              Navigate
            </p>
            <ul className="grid grid-cols-1 gap-1 sm:grid-cols-2">
              {filteredTabs.map((item) => (
                <li key={item.tab}>
                  <button
                    type="button"
                    onClick={() => {
                      onNavigateTab(item.tab)
                      onClose()
                    }}
                    className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs text-slate-200 hover:bg-slate-800"
                  >
                    {item.tab === 'cart' ? (
                      <ShoppingCart className="h-3.5 w-3.5 text-sky-400" />
                    ) : item.tab === 'seller' ? (
                      <Store className="h-3.5 w-3.5 text-amber-400" />
                    ) : (
                      <Command className="h-3.5 w-3.5 text-emerald-400" />
                    )}
                    <div className="min-w-0">
                      <p className="font-medium">{item.label}</p>
                      <p className="truncate text-[10px] text-slate-400">{item.hint}</p>
                    </div>
                  </button>
                </li>
              ))}
            </ul>
          </div>

          <div className="border-t border-slate-800 pt-3">
            <p className="mb-1.5 px-2 text-[10px] font-semibold uppercase tracking-wider text-slate-500">
              Quick Preferences
            </p>
            <div className="flex flex-wrap gap-2 px-1">
              <button
                type="button"
                onClick={() => {
                  onToggleLocale()
                  onClose()
                }}
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs text-slate-200 hover:border-emerald-500"
              >
                <Globe className="h-3.5 w-3.5 text-emerald-400" />
                Switch Language ({locale === 'en' ? 'EN → TH' : 'TH → EN'})
              </button>
              {(['THB', 'USD', 'EUR'] as DisplayCurrency[]).map((cur) => (
                <button
                  key={cur}
                  type="button"
                  onClick={() => {
                    onSelectCurrency(cur)
                    onClose()
                  }}
                  className={`rounded-lg border px-2.5 py-1.5 font-mono text-xs ${
                    currency === cur
                      ? 'border-emerald-500 bg-emerald-500/20 text-emerald-300'
                      : 'border-slate-700 bg-slate-950 text-slate-300 hover:border-slate-500'
                  }`}
                >
                  {cur}
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>
    </div>
  )
}
