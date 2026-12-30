import { useQuery } from '@tanstack/react-query'
import { BarChart3 } from 'lucide-react'
import { useState } from 'react'

import { type SellerAnalyticsDto, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { SectionCard, StatBadge } from '../../shared/ui'

interface Props {
  token: string
}

export function SellerAnalyticsPanel({ token }: Props) {
  const [analyticsDays, setAnalyticsDays] = useState<7 | 30 | 90>(7)

  const analytics = useQuery({
    queryKey: queryKeys.seller.analytics(token),
    queryFn: () => apiRequest<SellerAnalyticsDto>('/api/v1/seller/analytics', { token }),
  })

  const breakdown = useQuery({
    queryKey: queryKeys.seller.breakdown(token, analyticsDays),
    queryFn: () =>
      apiRequest<{
        daily_revenue: { day: string; orders: number; revenue_cents: number }[]
        top_products: {
          product_id: string
          title: string
          units_sold: number
          revenue_cents: number
        }[]
      }>(`/api/v1/seller/analytics/breakdown?days=${analyticsDays}`, { token }),
  })

  const topBuyers = useQuery({
    queryKey: queryKeys.seller.topBuyers(token),
    queryFn: () =>
      apiRequest<
        {
          buyer_id: string
          display_name: string
          order_count: number
          total_spent_cents: number
        }[]
      >('/api/v1/seller/analytics/top-buyers', { token }),
  })

  const productHealth = useQuery({
    queryKey: queryKeys.seller.productHealth(token),
    queryFn: () =>
      apiRequest<{ product_id: string; title: string; quality_score: number }[]>(
        '/api/v1/seller/analytics/product-health',
        { token },
      ),
  })

  const catalogCoverage = useQuery({
    queryKey: queryKeys.seller.catalogCoverage(token),
    queryFn: () =>
      apiRequest<{
        total_active_products: number
        brand_pct: number
        warranty_pct: number
        dimensions_pct: number
        highlights_pct: number
        accessories_pct: number
      }>('/api/v1/seller/analytics/catalog-coverage', { token }),
  })

  const cancelReasons = useQuery({
    queryKey: queryKeys.seller.cancelReasons(token),
    queryFn: () =>
      apiRequest<{ reason_code: string; order_count: number; cancelled_gmv_cents: number }[]>(
        '/api/v1/seller/analytics/cancellation-reasons',
        { token },
      ),
  })

  const reorderPlan = useQuery({
    queryKey: queryKeys.seller.reorderPlan(token),
    queryFn: () =>
      apiRequest<
        {
          product_id: string
          title: string
          current_stock: number
          suggested_reorder_qty: number
          urgency: string
        }[]
      >('/api/v1/seller/analytics/reorder-plan', { token }),
  })

  const dayOfWeekSales = useQuery({
    queryKey: queryKeys.seller.dayOfWeekSales(token),
    queryFn: () =>
      apiRequest<{ day_of_week: number; order_count: number; gmv_cents: number }[]>(
        '/api/v1/seller/analytics/day-of-week',
        { token },
      ),
  })

  return (
    <div className="space-y-4">
      {analytics.data && (
        <div className="grid gap-3 sm:grid-cols-4">
          <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4">
            <p className="text-xs text-slate-400">Shops / Active Products</p>
            <p className="mt-1 font-mono text-xl font-bold text-slate-100">
              {analytics.data.total_shops} / {analytics.data.active_products}
            </p>
          </div>
          <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4">
            <p className="text-xs text-slate-400">Total Orders</p>
            <p className="mt-1 font-mono text-xl font-bold text-sky-400">
              {analytics.data.total_orders}
            </p>
          </div>
          <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4">
            <p className="text-xs text-slate-400">Gross Revenue</p>
            <p className="mt-1 font-mono text-xl font-bold text-emerald-400">
              {(analytics.data.gross_revenue_cents / 100).toLocaleString()} THB
            </p>
          </div>
          <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4">
            <p className="text-xs text-slate-400">Pending Fulfillment</p>
            <p className="mt-1 font-mono text-xl font-bold text-amber-400">
              {analytics.data.pending_fulfillment_orders}
            </p>
          </div>
        </div>
      )}

      <SectionCard
        title={
          <>
            <BarChart3 className="h-4 w-4 text-emerald-400" />
            Performance Breakdown &amp; Catalog Health
          </>
        }
        action={
          <div className="flex gap-1">
            {([7, 30, 90] as const).map((d) => (
              <button
                key={d}
                type="button"
                onClick={() => setAnalyticsDays(d)}
                className={`rounded px-2 py-0.5 text-xs ${
                  analyticsDays === d
                    ? 'bg-emerald-500 font-semibold text-slate-950'
                    : 'bg-slate-800 text-slate-300'
                }`}
              >
                {d}d
              </button>
            ))}
          </div>
        }
      >
        <div className="space-y-3 text-xs">
          {breakdown.data && breakdown.data.top_products.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              <span className="text-slate-400">Top SKUs:</span>
              {breakdown.data.top_products.slice(0, 5).map((p) => (
                <StatBadge key={p.product_id} tone="emerald">
                  {p.title}: {p.units_sold}u ({(p.revenue_cents / 100).toLocaleString()} THB)
                </StatBadge>
              ))}
            </div>
          )}

          {catalogCoverage.data && (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-slate-400">
                Catalog Coverage ({catalogCoverage.data.total_active_products} SKUs):
              </span>
              <StatBadge tone="sky">Brand {catalogCoverage.data.brand_pct}%</StatBadge>
              <StatBadge tone="sky">Warranty {catalogCoverage.data.warranty_pct}%</StatBadge>
              <StatBadge tone="sky">Dimensions {catalogCoverage.data.dimensions_pct}%</StatBadge>
              <StatBadge tone="sky">Highlights {catalogCoverage.data.highlights_pct}%</StatBadge>
              <StatBadge tone="sky">Accessories {catalogCoverage.data.accessories_pct}%</StatBadge>
            </div>
          )}

          {productHealth.data && productHealth.data.length > 0 && (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-slate-400">Lowest Listing Quality:</span>
              {productHealth.data.slice(0, 4).map((h) => (
                <StatBadge key={h.product_id} tone="amber">
                  {h.title}: {h.quality_score}/100
                </StatBadge>
              ))}
            </div>
          )}

          {reorderPlan.data && reorderPlan.data.some((r) => r.suggested_reorder_qty > 0) && (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-slate-400">Reorder Plan (30d):</span>
              {reorderPlan.data
                .filter((r) => r.suggested_reorder_qty > 0)
                .slice(0, 5)
                .map((r) => (
                  <StatBadge key={r.product_id} tone="amber">
                    [{r.urgency}] {r.title}: +{r.suggested_reorder_qty}
                  </StatBadge>
                ))}
            </div>
          )}

          {cancelReasons.data && cancelReasons.data.length > 0 && (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-slate-400">30d Cancellations:</span>
              {cancelReasons.data.slice(0, 4).map((c) => (
                <StatBadge key={c.reason_code} tone="rose">
                  {c.reason_code}: {c.order_count} ({(c.cancelled_gmv_cents / 100).toLocaleString()} THB)
                </StatBadge>
              ))}
            </div>
          )}

          {dayOfWeekSales.data && dayOfWeekSales.data.length > 0 && (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-slate-400">Sales by Weekday:</span>
              {dayOfWeekSales.data.map((d) => (
                <StatBadge key={d.day_of_week} tone="indigo">
                  {['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'][d.day_of_week] ?? d.day_of_week}:{' '}
                  {d.order_count} ord
                </StatBadge>
              ))}
            </div>
          )}

          {topBuyers.data && topBuyers.data.length > 0 && (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-slate-400">Top Buyers:</span>
              {topBuyers.data.slice(0, 4).map((b) => (
                <StatBadge key={b.buyer_id} tone="violet">
                  {b.display_name}: {b.order_count} ord ({(b.total_spent_cents / 100).toLocaleString()} THB)
                </StatBadge>
              ))}
            </div>
          )}
        </div>
      </SectionCard>
    </div>
  )
}
