import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Activity,
  Bell,
  CheckCircle2,
  Heart,
  Layers,
  LogOut,
  Moon,
  Package,
  Search,
  ShoppingCart,
  Store,
  Sun,
  UserCheck,
  X,
} from 'lucide-react'
import { type FormEvent, Suspense, lazy, useEffect, useRef, useState } from 'react'

import { CartView } from './components/CartView'
import { CatalogView } from './components/CatalogView'
import { CommandPalette } from './components/CommandPalette'
import { ProductDetailModal } from './components/ProductDetailModal'
import { Select } from './components/Select'
import { CardListSkeleton } from './components/Skeleton'
import { trackFunnelEvent } from './lib/analytics'
import { type CartItem, cartLineKey } from './lib/cart'

const CommerceHubView = lazy(() =>
  import('./components/CommerceHubView').then((m) => ({ default: m.CommerceHubView })),
)
const InfraNotificationsView = lazy(() =>
  import('./components/InfraNotificationsView').then((m) => ({
    default: m.InfraNotificationsView,
  })),
)
const OrdersAddressesView = lazy(() =>
  import('./components/OrdersAddressesView').then((m) => ({
    default: m.OrdersAddressesView,
  })),
)
const SellerConsoleView = lazy(() =>
  import('./components/SellerConsoleView').then((m) => ({
    default: m.SellerConsoleView,
  })),
)
const RenderLabView = lazy(() =>
  import('./components/RenderLabView').then((m) => ({
    default: m.RenderLabView,
  })),
)

const LOCAL_CART_KEY = 'marketplace_cart_v1'
import { type DisplayCurrency, LABELS, type Locale, formatDisplayPrice } from './lib/i18n'
import { type ToastPayload, notifyToast, subscribeToast } from './lib/toast'
import { type AppTab, parseUrlState, syncUrlState } from './lib/urlState'
import {
  ACCESS_TOKEN_KEY,
  REFRESH_TOKEN_KEY,
  type AuthResponse,
  type HealthResponse,
  type NotificationDto,
  type ProductSummary,
  type ProductVariantDto,
  type UserDto,
  apiRequest,
  clearSessionTokens,
  registerTokenListener,
  saveSessionTokens,
} from './lib/api'

type TabKey = AppTab
type AuthMode = 'login' | 'register' | 'forgot' | 'reset'

export default function App() {
  const queryClient = useQueryClient()
  const [token, setToken] = useState<string | null>(() =>
    localStorage.getItem(ACCESS_TOKEN_KEY),
  )
  const [activeTab, setActiveTab] = useState<TabKey>(
    () => parseUrlState(window.location.search).tab,
  )
  const [paletteOpen, setPaletteOpen] = useState(false)
  const [paletteProduct, setPaletteProduct] = useState<ProductSummary | null>(null)
  const [theme, setTheme] = useState<'dark' | 'light'>(() =>
    localStorage.getItem('marketplace_theme_v1') === 'light' ? 'light' : 'dark',
  )
  const [locale, setLocale] = useState<Locale>('en')
  const [currency, setCurrency] = useState<DisplayCurrency>('THB')
  const [cart, setCart] = useState<CartItem[]>(() => {
    try {
      const raw = localStorage.getItem(LOCAL_CART_KEY)
      return raw ? (JSON.parse(raw) as CartItem[]) : []
    } catch {
      return []
    }
  })

  useEffect(() => {
    try {
      localStorage.setItem(LOCAL_CART_KEY, JSON.stringify(cart))
    } catch {
      // ignore storage quota errors
    }
  }, [cart])
  const t = LABELS[locale]
  const [showAuth, setShowAuth] = useState(false)
  const [authMode, setAuthMode] = useState<AuthMode>('login')
  const [email, setEmail] = useState('seller@demo.local')
  const [password, setPassword] = useState('Password123!')
  const [displayName, setDisplayName] = useState('')
  const [role, setRole] = useState<'buyer' | 'seller'>('buyer')
  const [resetToken, setResetToken] = useState('')
  const [verifyToken, setVerifyToken] = useState('')
  const [authMessage, setAuthMessage] = useState<string | null>(null)
  const [authError, setAuthError] = useState<string | null>(null)
  const [toast, setToast] = useState<ToastPayload | null>(null)
  const toastTimerRef = useRef<number | null>(null)

  useEffect(() => {
    const unsub = subscribeToast((payload) => {
      setToast(payload)
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current)
      }
      toastTimerRef.current = window.setTimeout(() => {
        setToast(null)
        toastTimerRef.current = null
      }, 3200)
    })
    return () => {
      unsub()
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current)
      }
    }
  }, [])

  useEffect(() => {
    registerTokenListener((next) => setToken(next))
  }, [])

  // Sync active tab to URL query string (?tab=...)
  useEffect(() => {
    syncUrlState({ tab: activeTab })
  }, [activeTab])

  useEffect(() => {
    document.documentElement.dataset.theme = theme
    localStorage.setItem('marketplace_theme_v1', theme)
  }, [theme])

  // Batch 13: Auto-import ?shared_cart=<CODE> snapshot into local cart
  useEffect(() => {
    const code = new URLSearchParams(window.location.search).get('shared_cart')?.trim()
    if (!code) return
    void apiRequest<{ code: string; items: { product_id: string; quantity: number }[] }>(
      `/api/v1/cart/shared/${encodeURIComponent(code)}`,
    )
      .then(async (shared) => {
        const fetched = await Promise.all(
          shared.items.map(async (it) => {
            try {
              const prod = await apiRequest<ProductSummary>(`/api/v1/products/${it.product_id}`)
              return { product: prod, quantity: Math.max(1, it.quantity) } as CartItem
            } catch {
              return null
            }
          }),
        )
        const valid = fetched.filter((x): x is CartItem => x !== null)
        if (valid.length > 0) {
          setCart(valid)
          setActiveTab('cart')
          notifyToast({
            title: `Shared Cart Imported (${shared.code})`,
            subtitle: `${valid.length} item(s) added to your cart`,
          })
        }
      })
      .catch(() => {})
  }, [])

  // Global Ctrl+K / Cmd+K Command Palette shortcut
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setPaletteOpen((prev) => !prev)
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [])

  // Live SSE notification stream (replaces polling)
  useEffect(() => {
    if (!token || typeof EventSource === 'undefined') return
    const es = new EventSource(
      `/api/v1/notifications/stream?token=${encodeURIComponent(token)}`,
    )
    es.addEventListener('notification', () => {
      void queryClient.invalidateQueries({ queryKey: ['notifications'] })
      void queryClient.invalidateQueries({ queryKey: ['my-orders'] })
    })
    return () => es.close()
  }, [token, queryClient])

  const health = useQuery({
    queryKey: ['health'],
    queryFn: () => apiRequest<HealthResponse>('/health'),
    refetchInterval: 10_000,
  })

  const currencyRates = useQuery({
    queryKey: ['currency-rates'],
    queryFn: () =>
      apiRequest<{ base: string; rates: Record<string, number> }>('/api/v1/currency/rates'),
    staleTime: 300_000,
  })
  const rates = currencyRates.data?.rates ?? { THB: 1, USD: 0.029, JPY: 4.45, EUR: 0.027 }

  const me = useQuery({
    queryKey: ['me', token],
    queryFn: () => apiRequest<UserDto>('/api/v1/auth/me', { token }),
    enabled: Boolean(token),
  })

  const wishlist = useQuery({
    queryKey: ['wishlist', token],
    queryFn: () => apiRequest<ProductSummary[]>('/api/v1/wishlist', { token }),
    enabled: Boolean(token),
  })

  const notifications = useQuery({
    queryKey: ['notifications', token],
    queryFn: () => apiRequest<NotificationDto[]>('/api/v1/notifications', { token }),
    enabled: Boolean(token),
  })

  const authMutation = useMutation({
    mutationFn: async () => {
      if (authMode === 'login') {
        const res = await apiRequest<AuthResponse>('/api/v1/auth/login', {
          method: 'POST',
          body: JSON.stringify({ email, password }),
        })
        return { kind: 'auth' as const, data: res }
      }
      if (authMode === 'register') {
        const res = await apiRequest<AuthResponse>('/api/v1/auth/register', {
          method: 'POST',
          body: JSON.stringify({
            email,
            password,
            display_name: displayName,
            role,
          }),
        })
        return { kind: 'auth' as const, data: res }
      }
      if (authMode === 'forgot') {
        const res = await apiRequest<{ message: string; dev_token?: string }>(
          '/api/v1/auth/forgot-password',
          {
            method: 'POST',
            body: JSON.stringify({ email }),
          },
        )
        return { kind: 'forgot' as const, data: res }
      }
      const res = await apiRequest<{ message: string }>('/api/v1/auth/reset-password', {
        method: 'POST',
        body: JSON.stringify({ token: resetToken, new_password: password }),
      })
      return { kind: 'reset' as const, data: res }
    },
    onSuccess: (result) => {
      setAuthError(null)
      if (result.kind === 'auth') {
        saveSessionTokens(result.data.access_token, result.data.refresh_token)
        setToken(result.data.access_token)
        setAuthMessage(null)
        setShowAuth(false)
        if (cart.length > 0) {
          void apiRequest('/api/v1/cart/items', {
            method: 'PUT',
            token: result.data.access_token,
            body: JSON.stringify({
              items: cart.map((e) => ({
                product_id: e.product.id,
                variant_id: e.variant?.id,
                quantity: e.quantity,
              })),
              merge: true,
            }),
          }).catch(() => {})
        }
        notifyToast({
          title: 'Signed In',
          subtitle: `Welcome back, ${result.data.user.display_name}`,
        })
        void queryClient.invalidateQueries()
      } else if (result.kind === 'forgot') {
        if (result.data.dev_token) setResetToken(result.data.dev_token)
        setAuthMessage(`${result.data.message} (check Mailpit :8035)`)
        notifyToast({ title: 'Reset Link Sent', subtitle: 'Check Mailpit (:8035)', tone: 'info' })
        setAuthMode('reset')
      } else {
        setAuthMessage('Password updated! You can now sign in.')
        notifyToast({ title: 'Password Updated', subtitle: 'You can now sign in.' })
        setAuthMode('login')
      }
    },
    onError: (err: Error) => setAuthError(err.message),
  })

  const requestVerifyMutation = useMutation({
    mutationFn: () =>
      apiRequest<{ message: string; dev_token?: string }>('/api/v1/auth/request-verify', {
        method: 'POST',
        token,
      }),
    onSuccess: (data) => {
      if (data.dev_token) setVerifyToken(data.dev_token)
      setAuthMessage(`${data.message} (check Mailpit :8035)`)
    },
  })

  const confirmVerifyMutation = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/auth/verify-email', {
        method: 'POST',
        body: JSON.stringify({ token: verifyToken }),
      }),
    onSuccess: () => {
      setVerifyToken('')
      setAuthMessage('Email verified!')
      void queryClient.invalidateQueries({ queryKey: ['me'] })
    },
  })

  const syncServerCart = (nextItems: CartItem[], merge = false) => {
    if (!token) return
    void apiRequest('/api/v1/cart/items', {
      method: 'PUT',
      token,
      body: JSON.stringify({
        items: nextItems.map((e) => ({
          product_id: e.product.id,
          variant_id: e.variant?.id,
          quantity: e.quantity,
        })),
        merge,
      }),
    }).catch(() => {
      // keep local cart optimistic if offline
    })
  }

  const handleAddToCart = (product: ProductSummary, variant?: ProductVariantDto) => {
    trackFunnelEvent('add_to_cart', {
      productId: product.id,
      valueCents: variant?.price_cents ?? product.price_cents,
    })
    const key = cartLineKey(product.id, variant?.id)
    const maxStock = variant?.stock ?? product.stock
    setCart((prev) => {
      const existing = prev.find((e) => cartLineKey(e.product.id, e.variant?.id) === key)
      const next = existing
        ? prev.map((e) =>
            cartLineKey(e.product.id, e.variant?.id) === key
              ? { ...e, quantity: Math.min(e.quantity + 1, maxStock) }
              : e,
          )
        : [...prev, { product, variant, quantity: 1 }]
      syncServerCart(next)
      return next
    })
    notifyToast({
      title: locale === 'th' ? 'เพิ่มลงตะกร้าแล้ว' : 'Added to Cart',
      subtitle: variant ? `${product.title} (${variant.label})` : product.title,
      actionLabel: locale === 'th' ? 'ดูตะกร้า' : 'View Cart',
      onAction: () => setActiveTab('cart'),
    })
  }

  const handleUpdateQty = (lineKey: string, delta: number) => {
    setCart((prev) => {
      const next = prev
        .map((e) => {
          if (cartLineKey(e.product.id, e.variant?.id) !== lineKey) return e
          const maxStock = e.variant?.stock ?? e.product.stock
          return { ...e, quantity: Math.min(e.quantity + delta, maxStock) }
        })
        .filter((e) => e.quantity > 0)
      syncServerCart(next)
      return next
    })
  }

  const handleLogout = async () => {
    const rt = localStorage.getItem(REFRESH_TOKEN_KEY)
    if (token) {
      try {
        await apiRequest('/api/v1/auth/logout', {
          method: 'POST',
          token,
          body: JSON.stringify({ refresh_token: rt }),
        })
      } catch {
        // ignore network/expiry errors on logout
      }
    }
    clearSessionTokens()
    setToken(null)
    queryClient.clear()
    notifyToast({ title: 'Signed Out', subtitle: 'Session revoked in Redis', tone: 'info' })
  }

  const isSellerOrAdmin = me.data?.role === 'seller' || me.data?.role === 'admin'
  const cartCount = cart.reduce((sum, e) => sum + e.quantity, 0)
  const unreadCount = notifications.data?.filter((n) => !n.is_read).length ?? 0
  const wishlistIds = new Set((wishlist.data ?? []).map((p) => p.id))

  return (
    <div className="min-h-screen bg-slate-950 text-slate-100">
      {toast && (
        <div
          role="status"
          aria-live="polite"
          className={`fixed right-5 top-5 z-50 flex max-w-sm items-center gap-3 rounded-xl border bg-slate-900/95 px-4 py-3 shadow-2xl shadow-black/60 backdrop-blur ${
            toast.tone === 'error'
              ? 'border-rose-500/40'
              : toast.tone === 'info'
                ? 'border-sky-500/40'
                : 'border-emerald-500/40'
          }`}
        >
          <CheckCircle2
            className={`h-5 w-5 shrink-0 ${
              toast.tone === 'error'
                ? 'text-rose-400'
                : toast.tone === 'info'
                  ? 'text-sky-400'
                  : 'text-emerald-400'
            }`}
          />
          <div className="min-w-0 flex-1">
            <p
              className={`text-xs font-semibold ${
                toast.tone === 'error'
                  ? 'text-rose-300'
                  : toast.tone === 'info'
                    ? 'text-sky-300'
                    : 'text-emerald-300'
              }`}
            >
              {toast.title}
            </p>
            {toast.subtitle && (
              <p className="truncate text-xs text-slate-200">{toast.subtitle}</p>
            )}
          </div>
          {toast.actionLabel && toast.onAction && (
            <button
              type="button"
              onClick={() => {
                toast.onAction?.()
                setToast(null)
              }}
              className="shrink-0 rounded-lg bg-emerald-500/15 px-2.5 py-1 text-[11px] font-semibold text-emerald-300 hover:bg-emerald-500/25"
            >
              {toast.actionLabel}
            </button>
          )}
          <button
            type="button"
            aria-label="Close notification"
            onClick={() => setToast(null)}
            className="rounded p-0.5 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}
      <header className="border-b border-slate-800 bg-slate-900/80 backdrop-blur">
        <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-3 px-6 py-4">
          <div className="flex items-center gap-3">
            <Store className="h-6 w-6 text-emerald-400" />
            <div>
              <h1 className="text-base font-bold tracking-tight">{t.appTitle}</h1>
              <p className="text-xs text-slate-400">
                PostgreSQL 18 · Redis 7 · Kafka KRaft · SeaweedFS S3 · Mailpit · {currency}
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={() => setPaletteOpen(true)}
              title="Open Command Palette (Ctrl+K)"
              className="hidden items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs text-slate-300 hover:border-emerald-500 hover:text-slate-100 sm:inline-flex"
            >
              <Search className="h-3.5 w-3.5 text-emerald-400" />
              <span>Quick Jump</span>
              <kbd className="rounded bg-slate-800 px-1 py-0.5 font-mono text-[10px] text-slate-400">
                Ctrl+K
              </kbd>
            </button>
            <button
              type="button"
              onClick={() => setTheme((prev) => (prev === 'dark' ? 'light' : 'dark'))}
              title={`Switch to ${theme === 'dark' ? 'Light' : 'Dark'} mode`}
              aria-label="Toggle color theme"
              className="rounded-lg border border-slate-700 bg-slate-950 p-1.5 text-slate-200 hover:bg-slate-800"
            >
              {theme === 'dark' ? (
                <Sun className="h-3.5 w-3.5 text-amber-300" />
              ) : (
                <Moon className="h-3.5 w-3.5 text-sky-400" />
              )}
            </button>
            <button
              type="button"
              onClick={() => setLocale(locale === 'en' ? 'th' : 'en')}
              className="rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-xs font-semibold text-slate-200 hover:bg-slate-800"
            >
              {locale.toUpperCase()}
            </button>
            <Select
              ariaLabel="Currency"
              size="sm"
              value={currency}
              onChange={(v) => setCurrency(v as DisplayCurrency)}
              options={[
                { value: 'THB', label: 'THB' },
                { value: 'USD', label: 'USD' },
                { value: 'JPY', label: 'JPY' },
                { value: 'EUR', label: 'EUR' },
              ]}
            />
            <button
              type="button"
              onClick={() => setActiveTab('infra')}
              className="flex items-center gap-1.5 rounded-full border border-slate-800 bg-slate-950 px-3 py-1 text-xs"
            >
              <Activity
                className={`h-3.5 w-3.5 ${
                  health.data?.database === 'up' && health.data?.kafka === 'up'
                    ? 'text-emerald-400'
                    : 'text-amber-400'
                }`}
              />
              <span>
                DB:{health.data?.database ?? '…'} · Kafka:{health.data?.kafka ?? '…'}
              </span>
            </button>

            {me.data ? (
              <button
                type="button"
                onClick={() => void handleLogout()}
                className="flex items-center gap-1.5 rounded-lg border border-slate-700 px-3 py-1.5 text-xs text-slate-200 hover:bg-slate-800"
              >
                <LogOut className="h-3.5 w-3.5" />
                {me.data.display_name} ({me.data.role})
              </button>
            ) : (
              <button
                type="button"
                onClick={() => setShowAuth((v) => !v)}
                className="flex items-center gap-1.5 rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400"
              >
                <UserCheck className="h-3.5 w-3.5" />
                Sign In / Register
              </button>
            )}
          </div>
        </div>

        <nav className="mx-auto flex max-w-7xl flex-wrap gap-1 px-6 pb-2">
          {[
            { id: 'catalog', label: t.catalog, icon: Package },
            {
              id: 'wishlist',
              label: `${t.wishlist} (${wishlist.data?.length ?? 0})`,
              icon: Heart,
            },
            { id: 'cart', label: `${t.cart} (${cartCount})`, icon: ShoppingCart },
            { id: 'orders', label: t.orders, icon: Package },
            { id: 'commerce', label: t.commerce, icon: Store },
            ...(isSellerOrAdmin
              ? [{ id: 'seller', label: t.seller, icon: Store }]
              : []),
            {
              id: 'infra',
              label: `${t.infra}${unreadCount > 0 ? ` (${unreadCount})` : ''}`,
              icon: Bell,
            },
            {
              id: 'render-lab',
              label: 'Render Lab',
              icon: Layers,
            },
          ].map((tab) => {
            const Icon = tab.icon
            const active = activeTab === tab.id
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setActiveTab(tab.id as TabKey)}
                className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition ${
                  active
                    ? 'bg-emerald-500/15 text-emerald-300'
                    : 'text-slate-400 hover:bg-slate-800 hover:text-slate-100'
                }`}
              >
                <Icon className="h-3.5 w-3.5" />
                {tab.label}
              </button>
            )
          })}
        </nav>
      </header>

      <main className="mx-auto max-w-7xl space-y-6 px-6 py-6">
        {me.data && me.data.email_verified === false && (
          <section className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/40 bg-amber-950/30 px-4 py-3 text-xs text-amber-200">
            <div>
              <span className="font-semibold">Email not verified:</span> verify{' '}
              <span className="font-mono">{me.data.email}</span> via Mailpit (`:8035`).
              {authMessage && <span className="ml-2 text-emerald-300">{authMessage}</span>}
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => requestVerifyMutation.mutate()}
                className="rounded-lg bg-amber-500 px-2.5 py-1 font-semibold text-slate-950"
              >
                Send Verify Email
              </button>
              <input
                value={verifyToken}
                onChange={(e) => setVerifyToken(e.target.value)}
                placeholder="Verification token"
                className="w-40 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-slate-100"
              />
              <button
                type="button"
                disabled={!verifyToken.trim()}
                onClick={() => confirmVerifyMutation.mutate()}
                className="rounded-lg bg-emerald-500 px-2.5 py-1 font-semibold text-slate-950 disabled:opacity-50"
              >
                Confirm
              </button>
            </div>
          </section>
        )}

        {showAuth && !token && (
          <section className="mx-auto max-w-md rounded-xl border border-slate-700 bg-slate-900 p-5">
            <div className="mb-3 flex items-center justify-between">
              <h2 className="text-sm font-semibold">
                {authMode === 'login'
                  ? 'Sign In'
                  : authMode === 'register'
                    ? 'Create Account'
                    : authMode === 'forgot'
                      ? 'Forgot Password'
                      : 'Reset Password'}
              </h2>
              <div className="flex gap-1.5 text-[11px]">
                <button
                  type="button"
                  onClick={() => {
                    setAuthMode('login')
                    setEmail('buyer@demo.local')
                    setPassword('Password123!')
                  }}
                  className="rounded bg-slate-800 px-2 py-0.5 text-sky-300"
                >
                  Buyer
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setAuthMode('login')
                    setEmail('seller@demo.local')
                    setPassword('Password123!')
                  }}
                  className="rounded bg-slate-800 px-2 py-0.5 text-emerald-300"
                >
                  Seller
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setAuthMode('login')
                    setEmail('admin@demo.local')
                    setPassword('Password123!')
                  }}
                  className="rounded bg-slate-800 px-2 py-0.5 text-violet-300"
                >
                  Admin
                </button>
              </div>
            </div>
            <form
              onSubmit={(e: FormEvent) => {
                e.preventDefault()
                authMutation.mutate()
              }}
              className="space-y-2.5"
            >
              {authMode === 'register' && (
                <>
                  <input
                    value={displayName}
                    onChange={(e) => setDisplayName(e.target.value)}
                    placeholder="Display name"
                    required
                    className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm"
                  />
                  <select
                    value={role}
                    onChange={(e) => setRole(e.target.value as 'buyer' | 'seller')}
                    className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm"
                  >
                    <option value="buyer">Buyer Account</option>
                    <option value="seller">Seller Account</option>
                  </select>
                </>
              )}
              {authMode !== 'reset' && (
                <input
                  type="email"
                  value={email}
                  onChange={(e) => setEmail(e.target.value)}
                  placeholder="Email"
                  required
                  className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm"
                />
              )}
              {authMode === 'reset' && (
                <input
                  value={resetToken}
                  onChange={(e) => setResetToken(e.target.value)}
                  placeholder="Reset token from email"
                  required
                  className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm"
                />
              )}
              {authMode !== 'forgot' && (
                <input
                  type="password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder={authMode === 'reset' ? 'New password' : 'Password'}
                  required
                  className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm"
                />
              )}
              {authMessage && <p className="text-xs text-emerald-300">{authMessage}</p>}
              {authError && <p className="text-xs text-rose-400">{authError}</p>}
              <button
                type="submit"
                disabled={authMutation.isPending}
                className="w-full rounded-lg bg-emerald-500 py-2 text-sm font-semibold text-slate-950"
              >
                {authMutation.isPending
                  ? 'Please wait...'
                  : authMode === 'login'
                    ? 'Sign In'
                    : authMode === 'register'
                      ? 'Register'
                      : authMode === 'forgot'
                        ? 'Send Reset Link'
                        : 'Set New Password'}
              </button>
              <div className="flex justify-between text-xs text-sky-400">
                <button
                  type="button"
                  onClick={() =>
                    setAuthMode(authMode === 'login' ? 'register' : 'login')
                  }
                  className="hover:underline"
                >
                  {authMode === 'login'
                    ? 'Need an account? Register'
                    : 'Back to Sign In'}
                </button>
                {authMode === 'login' && (
                  <button
                    type="button"
                    onClick={() => setAuthMode('forgot')}
                    className="hover:underline"
                  >
                    Forgot password?
                  </button>
                )}
              </div>
            </form>
          </section>
        )}

        {activeTab === 'catalog' && (
          <CatalogView
            token={token}
            wishlistIds={wishlistIds}
            currency={currency}
            rates={rates}
            onAddToCart={handleAddToCart}
          />
        )}

        {activeTab === 'wishlist' && (
          <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
            <h2 className="mb-4 flex items-center gap-2 text-base font-semibold">
              <Heart className="h-4 w-4 text-rose-400" />
              Saved Wishlist ({wishlist.data?.length ?? 0})
            </h2>
            {!token ? (
              <p className="text-sm text-slate-400">
                Sign in to save favorite products to your wishlist.
              </p>
            ) : wishlist.isLoading ? (
              <CardListSkeleton rows={3} />
            ) : wishlist.data?.length === 0 ? (
              <p className="text-sm text-slate-400">
                No saved items yet. Click the heart icon on any product in Catalog.
              </p>
            ) : (
              <ul className="divide-y divide-slate-800">
                {wishlist.data?.map((item) => (
                  <li
                    key={item.id}
                    className="flex items-center justify-between py-3 text-sm"
                  >
                    <div>
                      <p className="font-medium">{item.title}</p>
                      <p className="text-xs text-slate-400">
                        {formatDisplayPrice(item.price_cents, currency, rates)}
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => handleAddToCart(item)}
                      className="rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950"
                    >
                      Move to Cart
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>
        )}

        {activeTab === 'cart' && (
          <CartView
            token={token}
            items={cart}
            currency={currency}
            rates={rates}
            onUpdateQty={handleUpdateQty}
            onClear={() => setCart([])}
            onBrowseCatalog={() => setActiveTab('catalog')}
          />
        )}

        <Suspense fallback={<CardListSkeleton rows={4} />}>
          {activeTab === 'orders' && <OrdersAddressesView token={token} />}

          {activeTab === 'commerce' && (
            <CommerceHubView token={token} role={me.data?.role} />
          )}

          {activeTab === 'seller' && token && isSellerOrAdmin && (
            <SellerConsoleView token={token} />
          )}

          {activeTab === 'infra' && (
            <InfraNotificationsView
              token={token}
              isSellerOrAdmin={isSellerOrAdmin}
              health={health.data}
            />
          )}

          {activeTab === 'render-lab' && <RenderLabView />}
        </Suspense>
      </main>

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        locale={locale}
        currency={currency}
        onToggleLocale={() => setLocale((l) => (l === 'en' ? 'th' : 'en'))}
        onSelectCurrency={(c) => setCurrency(c)}
        onNavigateTab={(tab) => setActiveTab(tab)}
        onOpenProduct={(p) => {
          setActiveTab('catalog')
          setPaletteProduct(p)
        }}
      />

      {paletteProduct && (
        <ProductDetailModal
          product={paletteProduct}
          token={token}
          onClose={() => setPaletteProduct(null)}
          onAddToCart={handleAddToCart}
        />
      )}
    </div>
  )
}
