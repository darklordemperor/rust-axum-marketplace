import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'

import { SellerAnalyticsPanel } from '../features/seller/SellerAnalyticsPanel'
import { SellerCatalogOpsPanel } from '../features/seller/SellerCatalogOpsPanel'
import { SellerDevAndQaPanel } from '../features/seller/SellerDevAndQaPanel'
import { SellerOrdersPanel } from '../features/seller/SellerOrdersPanel'
import { SellerShopOpsPanel } from '../features/seller/SellerShopOpsPanel'
import { type ShopDto, apiRequest } from '../lib/api'
import { queryKeys } from '../lib/queryKeys'

type SellerSubTab = 'overview' | 'orders' | 'catalog' | 'shop' | 'dev'

const SELLER_TABS: { id: SellerSubTab; label: string }[] = [
  { id: 'overview', label: 'Overview & Analytics' },
  { id: 'orders', label: 'Orders & Returns' },
  { id: 'catalog', label: 'Catalog & SKU Ops' },
  { id: 'shop', label: 'Shop & Pickup' },
  { id: 'dev', label: 'Q&A, Webhooks & API' },
]

interface Props {
  token: string
}

export function SellerConsoleView({ token }: Props) {
  const [activeTab, setActiveTab] = useState<SellerSubTab>('overview')

  const myShops = useQuery({
    queryKey: queryKeys.seller.myShops(token),
    queryFn: () => apiRequest<ShopDto[]>('/api/v1/shops/mine', { token }),
  })

  const shops = myShops.data ?? []

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap gap-1.5 rounded-xl border border-slate-800 bg-slate-900/60 p-2">
        {SELLER_TABS.map((tab) => (
          <button
            key={tab.id}
            type="button"
            onClick={() => setActiveTab(tab.id)}
            className={`rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
              activeTab === tab.id
                ? 'bg-emerald-500 text-slate-950'
                : 'text-slate-300 hover:bg-slate-800 hover:text-slate-100'
            }`}
          >
            {tab.label}
          </button>
        ))}
      </div>

      {activeTab === 'overview' && <SellerAnalyticsPanel token={token} />}
      {activeTab === 'orders' && <SellerOrdersPanel token={token} />}
      {activeTab === 'catalog' && <SellerCatalogOpsPanel token={token} shops={shops} />}
      {activeTab === 'shop' && <SellerShopOpsPanel token={token} shops={shops} />}
      {activeTab === 'dev' && <SellerDevAndQaPanel token={token} shops={shops} />}
    </div>
  )
}
