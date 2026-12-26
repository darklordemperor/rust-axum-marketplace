import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Activity,
  Bell,
  Heart,
  LogOut,
  Package,
  ShoppingCart,
  Store,
  UserCheck,
} from 'lucide-react'
import { type FormEvent, useState } from 'react'

import { type CartItem, CartView } from './components/CartView'
import { CatalogView } from './components/CatalogView'
import { CommerceHubView } from './components/CommerceHubView'
import { InfraNotificationsView } from './components/InfraNotificationsView'
import { OrdersAddressesView } from './components/OrdersAddressesView'
import { SellerConsoleView } from './components/SellerConsoleView'
import {
  type AuthResponse,
  type HealthResponse,
  type NotificationDto,
  type ProductSummary,
  type UserDto,
  apiRequest,
} from './lib/api'

const TOKEN_STORAGE_KEY = 'marketplace_console_token'

type TabKey = 'catalog' | 'wishlist' | 'cart' | 'orders' | 'commerce' | 'seller' | 'infra'

export default function App() {
  const queryClient = useQueryClient()
  const [token, setToken] = useState<string | null>(() =>
    localStorage.getItem(TOKEN_STORAGE_KEY),
  )
  const [activeTab, setActiveTab] = useState<TabKey>('catalog')
  const [cart, setCart] = useState<CartItem[]>([])
  const [showAuth, setShowAuth] = useState(false)
  const [authMode, setAuthMode] = useState<'login' | 'register'>('login')
  const [email, setEmail] = useState('seller@demo.local')
  const [password, setPassword] = useState('Password123!')
  const [displayName, setDisplayName] = useState('')
  const [role, setRole] = useState<'buyer' | 'seller'>('buyer')
  const [authError, setAuthError] = useState<string | null>(null)

  const health = useQuery({
    queryKey: ['health'],
    queryFn: () => apiRequest<HealthResponse>('/health'),
    refetchInterval: 10_000,
  })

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
    mutationFn: () =>
      authMode === 'login'
        ? apiRequest<AuthResponse>('/api/v1/auth/login', {
            method: 'POST',
            body: JSON.stringify({ email, password }),
          })
        : apiRequest<AuthResponse>('/api/v1/auth/register', {
            method: 'POST',
            body: JSON.stringify({
              email,
              password,
              display_name: displayName,
              role,
            }),
          }),
    onSuccess: (data) => {
      localStorage.setItem(TOKEN_STORAGE_KEY, data.access_token)
      setToken(data.access_token)
      setAuthError(null)
      setShowAuth(false)
      void queryClient.invalidateQueries()
    },
    onError: (err: Error) => setAuthError(err.message),
  })

  const handleAddToCart = (product: ProductSummary) => {
    setCart((prev) => {
      const existing = prev.find((e) => e.product.id === product.id)
      if (existing) {
        return prev.map((e) =>
          e.product.id === product.id
            ? { ...e, quantity: Math.min(e.quantity + 1, product.stock) }
            : e,
        )
      }
      return [...prev, { product, quantity: 1 }]
    })
  }

  const handleUpdateQty = (productId: string, delta: number) => {
    setCart((prev) =>
      prev
        .map((e) =>
          e.product.id === productId
            ? { ...e, quantity: Math.min(e.quantity + delta, e.product.stock) }
            : e,
        )
        .filter((e) => e.quantity > 0),
    )
  }

  const handleLogout = () => {
    localStorage.removeItem(TOKEN_STORAGE_KEY)
    setToken(null)
    queryClient.clear()
  }

  const isSellerOrAdmin = me.data?.role === 'seller' || me.data?.role === 'admin'
  const cartCount = cart.reduce((sum, e) => sum + e.quantity, 0)
  const unreadCount = notifications.data?.filter((n) => !n.is_read).length ?? 0
  const wishlistIds = new Set((wishlist.data ?? []).map((p) => p.id))

  return (
    <div className="min-h-screen bg-slate-950 text-slate-100">
      <header className="border-b border-slate-800 bg-slate-900/80 backdrop-blur">
        <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-3 px-6 py-4">
          <div className="flex items-center gap-3">
            <Store className="h-6 w-6 text-emerald-400" />
            <div>
              <h1 className="text-base font-bold tracking-tight">
                Rust Axum Modular Monolith Marketplace
              </h1>
              <p className="text-xs text-slate-400">
                PostgreSQL 18 · Redis 7 · Kafka KRaft · SeaweedFS S3 · Mailpit
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2.5">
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
                onClick={handleLogout}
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
            { id: 'catalog', label: 'Catalog', icon: Package },
            {
              id: 'wishlist',
              label: `Wishlist (${wishlist.data?.length ?? 0})`,
              icon: Heart,
            },
            { id: 'cart', label: `Cart (${cartCount})`, icon: ShoppingCart },
            { id: 'orders', label: 'Orders & Addresses', icon: Package },
            { id: 'commerce', label: 'Flash Sales & Wallet', icon: Store },
            ...(isSellerOrAdmin
              ? [{ id: 'seller', label: 'Seller & Admin Console', icon: Store }]
              : []),
            {
              id: 'infra',
              label: `Inbox & Infra${unreadCount > 0 ? ` (${unreadCount})` : ''}`,
              icon: Bell,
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
        {showAuth && !token && (
          <section className="mx-auto max-w-md rounded-xl border border-slate-700 bg-slate-900 p-5">
            <div className="mb-3 flex items-center justify-between">
              <h2 className="text-sm font-semibold">
                {authMode === 'login' ? 'Sign In' : 'Create Account'}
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
                  Demo Buyer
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
                  Demo Seller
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
              <input
                type="email"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                placeholder="Email"
                required
                className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm"
              />
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="Password"
                required
                className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm"
              />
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
                    : 'Register'}
              </button>
              <button
                type="button"
                onClick={() =>
                  setAuthMode(authMode === 'login' ? 'register' : 'login')
                }
                className="w-full text-center text-xs text-sky-400 hover:underline"
              >
                {authMode === 'login'
                  ? 'Need an account? Register'
                  : 'Already registered? Sign In'}
              </button>
            </form>
          </section>
        )}

        {activeTab === 'catalog' && (
          <CatalogView
            token={token}
            wishlistIds={wishlistIds}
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
                        {(item.price_cents / 100).toLocaleString()} {item.currency}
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
            onUpdateQty={handleUpdateQty}
            onClear={() => setCart([])}
          />
        )}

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
      </main>
    </div>
  )
}
