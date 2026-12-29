import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  BarChart3,
  Download,
  HelpCircle,
  Plus,
  RotateCcw,
  ShoppingBag,
  Store,
  Tag,
  Truck,
  Upload,
} from 'lucide-react'
import { type FormEvent, useState } from 'react'

import {
  type CouponDto,
  type OrderDto,
  type ReturnRequestDto,
  type SellerAnalyticsDto,
  type ShopDto,
  apiRequest,
  uploadProductImage,
} from '../lib/api'
import { notifyToast } from '../lib/toast'
import { CardListSkeleton } from './Skeleton'

const NEXT_STATUS_ACTIONS: Record<string, { label: string; next: string }[]> = {
  paid: [
    { label: 'Process', next: 'processing' },
    { label: 'Cancel', next: 'cancelled' },
  ],
  processing: [
    { label: 'Ship', next: 'shipped' },
    { label: 'Cancel', next: 'cancelled' },
  ],
  shipped: [{ label: 'Deliver', next: 'delivered' }],
}

interface Props {
  token: string
}

export function SellerConsoleView({ token }: Props) {
  const queryClient = useQueryClient()
  const [shopName, setShopName] = useState('')
  const [shopSlug, setShopSlug] = useState('')
  const [shopDesc, setShopDesc] = useState('')
  const [shipOrderId, setShipOrderId] = useState<string | null>(null)
  const [shipCarrier, setShipCarrier] = useState('Kerry Express')
  const [shipTracking, setShipTracking] = useState('')
  const [qaDrafts, setQaDrafts] = useState<Record<string, string>>({})
  const [analyticsDays, setAnalyticsDays] = useState<7 | 30 | 90>(7)
  const [tierMinQty, setTierMinQty] = useState('5')
  const [tierPriceThb, setTierPriceThb] = useState('450')
  const [whUrl, setWhUrl] = useState('')
  const [whSecret, setWhSecret] = useState('shop-webhook-secret-123')
  const [apiKeyName, setApiKeyName] = useState('')
  const [lastRawKey, setLastRawKey] = useState<string | null>(null)

  const [selectedShopId, setSelectedShopId] = useState('')
  const [prodTitle, setProdTitle] = useState('')
  const [prodSlug, setProdSlug] = useState('')
  const [prodPriceThb, setProdPriceThb] = useState('490')
  const [prodStock, setProdStock] = useState('10')
  const [prodImageUrl, setProdImageUrl] = useState('')
  const [uploading, setUploading] = useState(false)

  const [couponCode, setCouponCode] = useState('')
  const [couponType, setCouponType] = useState<'percent' | 'fixed'>('percent')
  const [couponPercent, setCouponPercent] = useState('15')
  const [couponFixedThb, setCouponFixedThb] = useState('200')
  const [couponAutoApply, setCouponAutoApply] = useState(false)
  const [stdShipThb, setStdShipThb] = useState('50')
  const [expShipThb, setExpShipThb] = useState('120')
  const [freeShipThb, setFreeShipThb] = useState('1000')
  const [targetProductId, setTargetProductId] = useState('')
  const [varSku, setVarSku] = useState('')
  const [varLabel, setVarLabel] = useState('')
  const [varPriceThb, setVarPriceThb] = useState('590')
  const [varStock, setVarStock] = useState('5')
  const [galleryUrl, setGalleryUrl] = useState('')
  const [replyDrafts, setReplyDrafts] = useState<Record<string, string>>({})
  const [errMsg, setErrMsg] = useState<string | null>(null)

  const breakdown = useQuery({
    queryKey: ['seller-analytics-breakdown', token, analyticsDays],
    queryFn: () =>
      apiRequest<{
        daily_revenue: { day: string; orders: number; revenue_cents: number }[]
        top_products: { product_id: string; title: string; units_sold: number; revenue_cents: number }[]
      }>(`/api/v1/seller/analytics/breakdown?days=${analyticsDays}`, { token }),
  })

  const sellerReviews = useQuery({
    queryKey: ['seller-reviews', token],
    queryFn: () =>
      apiRequest<
        {
          id: string
          buyer_name: string
          rating: number
          comment: string
          seller_reply?: string | null
        }[]
      >('/api/v1/seller/reviews', { token }),
  })

  const replyReview = useMutation({
    mutationFn: ({ id, reply }: { id: string; reply: string }) =>
      apiRequest(`/api/v1/seller/reviews/${id}/reply`, {
        method: 'POST',
        token,
        body: JSON.stringify({ reply }),
      }),
    onSuccess: (_d, vars) => {
      setReplyDrafts((prev) => ({ ...prev, [vars.id]: '' }))
      notifyToast({ title: 'Reply Posted', subtitle: 'Visible on product reviews' })
      void queryClient.invalidateQueries({ queryKey: ['seller-reviews'] })
    },
    onError: (e: Error) => notifyToast({ title: 'Reply Failed', subtitle: e.message, tone: 'error' }),
  })

  const productsList = useQuery({
    queryKey: ['seller-products-picker'],
    queryFn: () =>
      apiRequest<{ items: { id: string; title: string; price_cents: number }[] }>(
        '/api/v1/products?page_size=50',
      ),
  })

  const activeTargetProductId = targetProductId || productsList.data?.items?.[0]?.id || ''

  const addVariant = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/products/${activeTargetProductId}/variants`, {
        method: 'POST',
        token,
        body: JSON.stringify({
          sku: varSku,
          label: varLabel,
          price_cents: Math.round(Number(varPriceThb) * 100),
          stock: Number(varStock),
        }),
      }),
    onSuccess: () => {
      setVarSku('')
      setVarLabel('')
      setErrMsg(null)
      notifyToast({ title: 'SKU Variant Added' })
      void queryClient.invalidateQueries({ queryKey: ['variants', activeTargetProductId] })
    },
    onError: (e: Error) => setErrMsg(e.message),
  })

  const addGalleryImage = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/products/${activeTargetProductId}/images`, {
        method: 'POST',
        token,
        body: JSON.stringify({
          url: galleryUrl,
          alt_text: 'Gallery image',
          is_primary: false,
        }),
      }),
    onSuccess: () => {
      setGalleryUrl('')
      setErrMsg(null)
      notifyToast({ title: 'Gallery Image Added' })
      void queryClient.invalidateQueries({ queryKey: ['product-images', activeTargetProductId] })
    },
    onError: (e: Error) => setErrMsg(e.message),
  })

  const analytics = useQuery({
    queryKey: ['seller-analytics', token],
    queryFn: () =>
      apiRequest<SellerAnalyticsDto>('/api/v1/seller/analytics', { token }),
  })

  const myShops = useQuery({
    queryKey: ['my-shops', token],
    queryFn: () => apiRequest<ShopDto[]>('/api/v1/shops/mine', { token }),
  })

  const sellerOrders = useQuery({
    queryKey: ['seller-orders', token],
    queryFn: () => apiRequest<OrderDto[]>('/api/v1/seller/orders', { token }),
  })

  const sellerQuestions = useQuery({
    queryKey: ['seller-questions', token],
    queryFn: () =>
      apiRequest<
        {
          id: string
          product_id: string
          product_title: string
          buyer_name: string
          question: string
          answer: string | null
          created_at: string
        }[]
      >('/api/v1/seller/questions', { token }),
  })

  const funnel = useQuery({
    queryKey: ['analytics-funnel', token, analyticsDays],
    queryFn: () =>
      apiRequest<{
        views: number
        add_to_carts: number
        checkouts_started: number
        orders_paid: number
        conversion_rate_pct: number
        average_order_value_cents: number
        repeat_buyer_rate_pct: number
        top_categories: { category_name: string; orders_count: number; gmv_cents: number }[]
      }>(`/api/v1/admin/analytics/funnel?days=${analyticsDays}`, { token }),
  })

  const inventoryAlerts = useQuery({
    queryKey: ['seller-inventory-alerts', token],
    queryFn: () =>
      apiRequest<
        {
          id: string
          shop_name: string
          title: string
          stock: number
          low_stock_threshold: number
          price_cents: number
          currency: string
        }[]
      >('/api/v1/seller/inventory/alerts', { token }),
  })

  const webhooks = useQuery({
    queryKey: ['seller-webhooks', token],
    queryFn: () =>
      apiRequest<{ id: string; shop_id: string; target_url: string; events: string[] }[]>(
        '/api/v1/seller/webhooks',
        { token },
      ),
  })

  const apiKeys = useQuery({
    queryKey: ['seller-api-keys', token],
    queryFn: () =>
      apiRequest<{ id: string; name: string; key_prefix: string; created_at: string }[]>(
        '/api/v1/seller/api-keys',
        { token },
      ),
  })

  const topBuyers = useQuery({
    queryKey: ['seller-top-buyers', token],
    queryFn: () =>
      apiRequest<
        {
          buyer_id: string
          display_name: string
          email: string
          order_count: number
          total_spent_cents: number
        }[]
      >('/api/v1/seller/analytics/top-buyers', { token }),
  })

  const productVelocity = useQuery({
    queryKey: ['seller-product-velocity', token],
    queryFn: () =>
      apiRequest<
        {
          product_id: string
          title: string
          stock: number
          units_sold_30d: number
          revenue_30d_cents: number
          daily_burn_rate: number
          days_until_stockout: number | null
        }[]
      >('/api/v1/seller/analytics/product-velocity', { token }),
  })

  const monthlyCohorts = useQuery({
    queryKey: ['admin-analytics-cohorts', token],
    queryFn: () =>
      apiRequest<
        {
          cohort_month: string
          new_buyers: number
          repeat_buyers: number
          retention_pct: number
          monthly_gmv_cents: number
        }[]
      >('/api/v1/admin/analytics/cohorts', { token }),
  })

  const refundRates = useQuery({
    queryKey: ['admin-analytics-refund-rates', token],
    queryFn: () =>
      apiRequest<
        {
          shop_id: string
          shop_name: string
          total_orders: number
          refunded_or_cancelled: number
          refund_rate_pct: number
          refunded_cents: number
        }[]
      >('/api/v1/admin/analytics/refund-rates', { token }),
  })

  const topSearches = useQuery({
    queryKey: ['admin-analytics-top-searches', token],
    queryFn: () =>
      apiRequest<{
        top_queries: { query: string; search_count: number; avg_results: number }[]
        zero_result_gaps: { query: string; search_count: number; avg_results: number }[]
      }>('/api/v1/admin/analytics/top-searches', { token }),
  })

  const fulfillmentSla = useQuery({
    queryKey: ['seller-fulfillment-sla', token],
    queryFn: () =>
      apiRequest<{
        shipped_orders: number
        pending_shipment_orders: number
        avg_hours_to_ship: number
        on_time_24h_pct: number
      }>('/api/v1/seller/analytics/fulfillment-sla', { token }),
  })

  const webhookHealth = useQuery({
    queryKey: ['seller-webhook-health', token],
    queryFn: () =>
      apiRequest<{
        active_webhooks: number
        disabled_webhooks: number
        total_deliveries: number
        success_rate_pct: number
        avg_latency_ms: number
      }>('/api/v1/seller/webhooks/health', { token }),
  })

  const execSummary = useQuery({
    queryKey: ['admin-executive-summary', token],
    queryFn: () =>
      apiRequest<{
        total_users: number
        active_shops: number
        active_products: number
        gmv_30d_cents: number
        open_disputes: number
        open_tickets: number
        open_reports: number
      }>('/api/v1/admin/analytics/executive-summary', { token }),
  })

  const abandonedCarts = useQuery({
    queryKey: ['seller-abandoned-carts', token],
    queryFn: () =>
      apiRequest<{
        abandoned_carts_count: number
        potential_revenue_cents: number
      }>('/api/v1/seller/analytics/abandoned-carts', { token }),
  })

  const taxSummary = useQuery({
    queryKey: ['seller-tax-summary', token],
    queryFn: () =>
      apiRequest<
        {
          month: string
          order_count: number
          gross_cents: number
          vat_7pct_cents: number
          net_payout_cents: number
        }[]
      >('/api/v1/seller/analytics/tax-summary', { token }),
  })

  const couponRoi = useQuery({
    queryKey: ['seller-coupon-roi', token],
    queryFn: () =>
      apiRequest<
        {
          coupon_code: string
          redemptions: number
          total_discount_cents: number
          attributed_gmv_cents: number
          roi_multiple: number
        }[]
      >('/api/v1/seller/analytics/coupon-roi', { token }),
  })

  const hourlyHeatmap = useQuery({
    queryKey: ['seller-hourly-heatmap', token],
    queryFn: () =>
      apiRequest<{ hour_of_day: number; order_count: number; gmv_cents: number }[]>(
        '/api/v1/seller/analytics/hourly-heatmap',
        { token },
      ),
  })

  const userGrowth = useQuery({
    queryKey: ['admin-user-growth', token],
    queryFn: () =>
      apiRequest<{ month: string; new_buyers: number; new_sellers: number; total_new: number }[]>(
        '/api/v1/admin/analytics/user-growth',
        { token },
      ),
  })

  const ratingDist = useQuery({
    queryKey: ['seller-rating-dist', token],
    queryFn: () =>
      apiRequest<{
        total_reviews: number
        average_rating: number
        buckets: { stars: number; count: number }[]
      }>('/api/v1/seller/analytics/rating-distribution', { token }),
  })

  const todoSummary = useQuery({
    queryKey: ['seller-todo-summary', token],
    queryFn: () =>
      apiRequest<{
        to_ship_orders: number
        open_returns: number
        unanswered_questions: number
        low_stock_products: number
        pending_rfq_quotes: number
      }>('/api/v1/seller/todo-summary', { token }),
  })

  const categoryPerf = useQuery({
    queryKey: ['admin-category-performance', token],
    queryFn: () =>
      apiRequest<
        {
          category_name: string
          active_products: number
          units_sold: number
          gmv_cents: number
          avg_rating: number
        }[]
      >('/api/v1/admin/analytics/category-performance', { token }),
  })

  const paymentMix = useQuery({
    queryKey: ['admin-payment-methods', token],
    queryFn: () =>
      apiRequest<{
        total_checkouts: number
        paid_checkouts: number
        wallet_assisted_checkouts: number
        coupon_assisted_checkouts: number
      }>('/api/v1/admin/analytics/payment-methods', { token }),
  })

  const deadStock = useQuery({
    queryKey: ['seller-dead-stock', token],
    queryFn: () =>
      apiRequest<{ product_id: string; title: string; stock: number; tied_up_value_cents: number }[]>(
        '/api/v1/seller/analytics/dead-stock',
        { token },
      ),
  })

  const lowStock = useQuery({
    queryKey: ['seller-low-stock', token],
    queryFn: () =>
      apiRequest<
        {
          product_id: string
          title: string
          stock: number
          min_stock_threshold: number
          price_cents: number
        }[]
      >('/api/v1/seller/inventory/low-stock', { token }),
  })

  const updateLowStockThreshold = useMutation({
    mutationFn: ({ id, threshold }: { id: string; threshold: number }) =>
      apiRequest(`/api/v1/seller/products/${id}/threshold`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ min_stock_threshold: threshold }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Low-Stock Threshold Updated' })
      void queryClient.invalidateQueries({ queryKey: ['seller-low-stock'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Threshold Update Failed', subtitle: e.message, tone: 'error' }),
  })

  const reservedStock = useQuery({
    queryKey: ['seller-reserved-stock', token],
    queryFn: () =>
      apiRequest<
        { product_id: string; title: string; available_stock: number; reserved_stock: number }[]
      >('/api/v1/seller/inventory/reserved-stock', { token }),
  })

  const conversionFunnel = useQuery({
    queryKey: ['seller-conversion-funnel', token],
    queryFn: () =>
      apiRequest<{
        product_views_30d: number
        active_cart_adds: number
        paid_orders_30d: number
        view_to_cart_pct: number
        view_to_order_pct: number
      }>('/api/v1/seller/analytics/conversion-funnel', { token }),
  })

  const [holidayDate, setHolidayDate] = useState('')
  const [holidayLabel, setHolidayLabel] = useState('')
  const createHoliday = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/seller/holidays', {
        method: 'POST',
        token,
        body: JSON.stringify({
          shop_id: activeShopId,
          holiday_date: holidayDate,
          label: holidayLabel.trim(),
        }),
      }),
    onSuccess: () => {
      setHolidayDate('')
      setHolidayLabel('')
      notifyToast({ title: 'Shop Holiday Saved' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Holiday Save Failed', subtitle: e.message, tone: 'error' }),
  })

  const archivedProducts = useQuery({
    queryKey: ['seller-archived-products', token],
    queryFn: () =>
      apiRequest<{ id: string; title: string; stock: number; archived_at: string }[]>(
        '/api/v1/seller/products/archived',
        { token },
      ),
  })

  const restoreArchivedProduct = useMutation({
    mutationFn: (id: string) =>
      apiRequest<void>(`/api/v1/seller/products/${id}/restore`, { method: 'POST', token }),
    onSuccess: () => {
      notifyToast({ title: 'Product Restored' })
      void queryClient.invalidateQueries({ queryKey: ['seller-archived-products'] })
      void queryClient.invalidateQueries({ queryKey: ['products'] })
    },
  })

  const shopQuality = useQuery({
    queryKey: ['admin-shop-quality', token],
    queryFn: () =>
      apiRequest<
        {
          shop_id: string
          shop_name: string
          total_orders: number
          fulfillment_rate_pct: number
          cancel_rate_pct: number
          return_rate_pct: number
        }[]
      >('/api/v1/admin/analytics/shop-quality', { token }),
  })

  const deliveryRating = useQuery({
    queryKey: ['seller-delivery-rating', token],
    queryFn: () =>
      apiRequest<{ total_feedback: number; average_rating: number; five_star_pct: number }>(
        '/api/v1/seller/analytics/delivery-rating',
        { token },
      ),
  })

  const [faqQ, setFaqQ] = useState('')
  const [faqA, setFaqA] = useState('')
  const createShopFaq = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/seller/faqs', {
        method: 'POST',
        token,
        body: JSON.stringify({ shop_id: activeShopId, question: faqQ.trim(), answer: faqA.trim() }),
      }),
    onSuccess: () => {
      setFaqQ('')
      setFaqA('')
      notifyToast({ title: 'Shop FAQ Added' })
    },
    onError: (e: Error) => notifyToast({ title: 'FAQ Failed', subtitle: e.message, tone: 'error' }),
  })

  const geoSales = useQuery({
    queryKey: ['admin-geo-sales', token],
    queryFn: () =>
      apiRequest<{ city: string; order_count: number; gmv_cents: number }[]>(
        '/api/v1/admin/analytics/geo-sales',
        { token },
      ),
  })

  const [seoTitle, setSeoTitle] = useState('')
  const [seoDesc, setSeoDesc] = useState('')
  const saveProductSeo = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/seo`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ seo_title: seoTitle.trim(), seo_description: seoDesc.trim() }),
      }),
    onSuccess: () => {
      setSeoTitle('')
      setSeoDesc('')
      notifyToast({ title: 'Product SEO Saved' })
    },
    onError: (e: Error) => notifyToast({ title: 'SEO Failed', subtitle: e.message, tone: 'error' }),
  })

  const wishlistDemand = useQuery({
    queryKey: ['seller-wishlist-demand', token],
    queryFn: () =>
      apiRequest<{ product_id: string; title: string; wishlist_count: number; stock: number }[]>(
        '/api/v1/seller/analytics/wishlist-demand',
        { token },
      ),
  })

  const [annTitle, setAnnTitle] = useState('')
  const [annBody, setAnnBody] = useState('')
  const postAnnouncement = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/seller/announcements', {
        method: 'POST',
        token,
        body: JSON.stringify({
          shop_id: activeShopId,
          title: annTitle.trim(),
          body: annBody.trim(),
          is_pinned: true,
        }),
      }),
    onSuccess: () => {
      setAnnTitle('')
      setAnnBody('')
      notifyToast({ title: 'Shop Announcement Posted' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Announcement Failed', subtitle: e.message, tone: 'error' }),
  })

  const stockoutRisk = useQuery({
    queryKey: ['admin-stockout-risk', token],
    queryFn: () =>
      apiRequest<
        {
          category_id: string
          category_name: string
          out_of_stock_count: number
          low_stock_count: number
          out_of_stock_pct: number
        }[]
      >('/api/v1/admin/analytics/stockout-risk', { token }),
  })

  const [brandTagline, setBrandTagline] = useState('')
  const [brandLineOa, setBrandLineOa] = useState('')
  const saveBrandProfile = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/seller/shop/brand-profile', {
        method: 'PATCH',
        token,
        body: JSON.stringify({
          shop_id: activeShopId,
          tagline: brandTagline.trim(),
          line_oa_handle: brandLineOa.trim(),
        }),
      }),
    onSuccess: () => {
      setBrandTagline('')
      setBrandLineOa('')
      notifyToast({ title: 'Shop Brand Profile Saved' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Brand Profile Failed', subtitle: e.message, tone: 'error' }),
  })

  const revenueSplit = useQuery({
    queryKey: ['admin-revenue-split', token],
    queryFn: () =>
      apiRequest<{
        new_buyer_orders_30d: number
        returning_buyer_orders_30d: number
        returning_revenue_pct: number
      }>('/api/v1/admin/analytics/revenue-split', { token }),
  })

  const orderStatusFunnel = useQuery({
    queryKey: ['admin-order-status-funnel', token],
    queryFn: () =>
      apiRequest<{ status: string; order_count: number; total_cents: number }[]>(
        '/api/v1/admin/analytics/order-status-funnel',
        { token },
      ),
  })

  const [careDraft, setCareDraft] = useState('')
  const saveCareGuide = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/care-guide`, {
        method: 'PUT',
        token,
        body: JSON.stringify({ care_instructions: careDraft.trim() }),
      }),
    onSuccess: () => {
      setCareDraft('')
      notifyToast({ title: 'Care Guide Saved' })
    },
    onError: (e: Error) => notifyToast({ title: 'Care Guide Failed', subtitle: e.message, tone: 'error' }),
  })

  const [cutoffHour, setCutoffHour] = useState('14')
  const saveShippingSla = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/seller/shop/shipping-sla', {
        method: 'PUT',
        token,
        body: JSON.stringify({
          shop_id: activeShopId,
          dispatch_sla_hours: 24,
          cutoff_hour_local: Number(cutoffHour) || 14,
        }),
      }),
    onSuccess: () => notifyToast({ title: 'Dispatch SLA Updated', subtitle: `Cutoff ${cutoffHour}:00` }),
    onError: (e: Error) => notifyToast({ title: 'SLA Failed', subtitle: e.message, tone: 'error' }),
  })

  const dayOfWeekSales = useQuery({
    queryKey: ['seller-dow-sales', token],
    queryFn: () =>
      apiRequest<{ day_of_week: number; order_count: number; gmv_cents: number }[]>(
        '/api/v1/seller/analytics/day-of-week',
        { token },
      ),
  })

  const topShopsGmv = useQuery({
    queryKey: ['admin-top-shops-gmv', token],
    queryFn: () =>
      apiRequest<{ shop_id: string; shop_name: string; order_count: number; gmv_30d_cents: number }[]>(
        '/api/v1/admin/analytics/top-shops-gmv',
        { token },
      ),
  })

  const [restockEtaDate, setRestockEtaDate] = useState('')
  const saveRestockEta = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/restock-eta`, {
        method: 'PUT',
        token,
        body: JSON.stringify({ restock_eta_date: restockEtaDate || null }),
      }),
    onSuccess: () => {
      setRestockEtaDate('')
      notifyToast({ title: 'Restock ETA Updated' })
    },
  })

  const [returnAddr, setReturnAddr] = useState('')
  const [returnPhone, setReturnPhone] = useState('')
  const saveReturnAddress = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/seller/shop/return-address', {
        method: 'PUT',
        token,
        body: JSON.stringify({
          shop_id: activeShopId,
          return_address_line: returnAddr.trim(),
          return_contact_phone: returnPhone.trim(),
        }),
      }),
    onSuccess: () => {
      setReturnAddr('')
      setReturnPhone('')
      notifyToast({ title: 'RMA Return Warehouse Saved' })
    },
  })

  const productHealth = useQuery({
    queryKey: ['seller-product-health', token],
    queryFn: () =>
      apiRequest<{ product_id: string; title: string; quality_score: number }[]>(
        '/api/v1/seller/analytics/product-health',
        { token },
      ),
  })

  const [highlightDraft, setHighlightDraft] = useState('')
  const [brandDraft, setBrandDraft] = useState('')
  const [warrantyMonthsDraft, setWarrantyMonthsDraft] = useState('12')
  const [maxQtyDraft, setMaxQtyDraft] = useState('5')

  const saveHighlights = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/highlights`, {
        method: 'PUT',
        token,
        body: JSON.stringify({
          highlights: highlightDraft
            .split('|')
            .map((s) => s.trim())
            .filter(Boolean),
        }),
      }),
    onSuccess: () => {
      setHighlightDraft('')
      notifyToast({ title: 'Product Highlights Saved' })
      void queryClient.invalidateQueries({ queryKey: ['seller-product-health'] })
    },
  })

  const saveCompliance = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/compliance`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({
          brand_name: brandDraft.trim(),
          country_of_origin: 'Thailand',
          warranty_months: Number(warrantyMonthsDraft) || 0,
        }),
      }),
    onSuccess: () => {
      setBrandDraft('')
      notifyToast({ title: 'Brand & Warranty Saved' })
    },
  })

  const saveOrderLimit = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/order-limits`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ max_qty_per_order: Number(maxQtyDraft) || null }),
      }),
    onSuccess: () => notifyToast({ title: 'Max Order Qty Updated', subtitle: `Max ${maxQtyDraft}/order` }),
  })

  const catalogCoverage = useQuery({
    queryKey: ['seller-catalog-coverage', token],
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

  const [weightGramsDraft, setWeightGramsDraft] = useState('500')
  const [lengthCmDraft, setLengthCmDraft] = useState('30')
  const [widthCmDraft, setWidthCmDraft] = useState('15')
  const [heightCmDraft, setHeightCmDraft] = useState('5')

  const saveDimensions = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/dimensions`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({
          weight_grams: Math.max(0, Number(weightGramsDraft) || 0),
          length_cm: Math.max(0, Number(lengthCmDraft) || 0),
          width_cm: Math.max(0, Number(widthCmDraft) || 0),
          height_cm: Math.max(0, Number(heightCmDraft) || 0),
        }),
      }),
    onSuccess: () => {
      notifyToast({
        title: 'Dimensions & Weight Saved',
        subtitle: `${weightGramsDraft}g · ${lengthCmDraft}×${widthCmDraft}×${heightCmDraft} cm`,
      })
      void queryClient.invalidateQueries({ queryKey: ['seller-catalog-coverage'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Dimensions Failed', subtitle: e.message, tone: 'error' }),
  })

  const duplicateSku = useMutation({
    mutationFn: () =>
      apiRequest<{ id: string; title: string }>(
        `/api/v1/seller/products/${activeTargetProductId}/duplicate`,
        { method: 'POST', token },
      ),
    onSuccess: (cloned) => {
      notifyToast({
        title: 'SKU Duplicated (Stock = 0)',
        subtitle: cloned.title,
      })
      void queryClient.invalidateQueries({ queryKey: ['seller-products-picker'] })
      void queryClient.invalidateQueries({ queryKey: ['products'] })
      void queryClient.invalidateQueries({ queryKey: ['seller-catalog-coverage'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Duplicate Failed', subtitle: e.message, tone: 'error' }),
  })

  const cancelReasons = useQuery({
    queryKey: ['seller-cancel-reasons', token],
    queryFn: () =>
      apiRequest<{ reason_code: string; order_count: number; cancelled_gmv_cents: number }[]>(
        '/api/v1/seller/analytics/cancellation-reasons',
        { token },
      ),
  })

  const [isFragileDraft, setIsFragileDraft] = useState(false)
  const [coldChainDraft, setColdChainDraft] = useState(false)
  const [handlingNoteDraft, setHandlingNoteDraft] = useState('')
  const saveShippingAttrs = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/shipping-attributes`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({
          is_fragile: isFragileDraft,
          requires_cold_chain: coldChainDraft,
          max_stack_units: isFragileDraft ? 3 : 10,
          handling_notes: handlingNoteDraft.trim(),
        }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Shipping Care Attributes Saved' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Shipping Attrs Failed', subtitle: e.message, tone: 'error' }),
  })

  const [pickupBranch, setPickupBranch] = useState('')
  const [pickupAddr, setPickupAddr] = useState('')
  const [pickupPhone, setPickupPhone] = useState('')
  const addPickupPoint = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/shops/${activeShopId}/pickup-points`, {
        method: 'POST',
        token,
        body: JSON.stringify({
          branch_name: pickupBranch.trim(),
          address: pickupAddr.trim(),
          contact_phone: pickupPhone.trim(),
        }),
      }),
    onSuccess: () => {
      setPickupBranch('')
      setPickupAddr('')
      setPickupPhone('')
      notifyToast({ title: 'Self-Pickup Branch Added' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Pickup Point Failed', subtitle: e.message, tone: 'error' }),
  })

  const reorderPlan = useQuery({
    queryKey: ['seller-reorder-plan', token],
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

  const [certCodeDraft, setCertCodeDraft] = useState('')
  const [certIssuerDraft, setCertIssuerDraft] = useState('TISI')
  const saveCerts = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/certifications`, {
        method: 'PUT',
        token,
        body: JSON.stringify({
          certifications: [
            { cert_code: certCodeDraft.trim(), issuer: certIssuerDraft.trim() },
          ],
        }),
      }),
    onSuccess: () => {
      setCertCodeDraft('')
      notifyToast({ title: 'Product Certification Saved' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Certification Failed', subtitle: e.message, tone: 'error' }),
  })

  const [docTitleDraft, setDocTitleDraft] = useState('')
  const [docUrlDraft, setDocUrlDraft] = useState('')
  const addProductDoc = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/documents`, {
        method: 'POST',
        token,
        body: JSON.stringify({
          doc_type: 'manual',
          title: docTitleDraft.trim(),
          file_url: docUrlDraft.trim(),
        }),
      }),
    onSuccess: () => {
      setDocTitleDraft('')
      setDocUrlDraft('')
      notifyToast({ title: 'Product Document Attached' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Document Failed', subtitle: e.message, tone: 'error' }),
  })

  const [vacationMode, setVacationMode] = useState(false)
  const [shopAnnouncement, setShopAnnouncement] = useState('')

  const saveShopSettings = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/seller/shop/settings', {
        method: 'PATCH',
        token,
        body: JSON.stringify({
          shop_id: activeShopId,
          is_vacation_mode: vacationMode,
          announcement_text: shopAnnouncement.trim() || null,
        }),
      }),
    onSuccess: () => {
      notifyToast({
        title: 'Shop Settings Saved',
        subtitle: vacationMode ? 'Vacation Mode ENABLED (checkout paused)' : 'Shop is live',
      })
      void queryClient.invalidateQueries({ queryKey: ['my-shops'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Settings Error', subtitle: e.message, tone: 'error' }),
  })

  const createWebhook = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/seller/webhooks', {
        method: 'POST',
        token,
        body: JSON.stringify({
          shop_id: activeShopId,
          target_url: whUrl,
          signing_secret: whSecret,
        }),
      }),
    onSuccess: () => {
      setWhUrl('')
      notifyToast({ title: 'Webhook Registered', subtitle: 'HMAC-SHA256 signing active' })
      void queryClient.invalidateQueries({ queryKey: ['seller-webhooks'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Webhook Failed', subtitle: e.message, tone: 'error' }),
  })

  const testWebhook = useMutation({
    mutationFn: (id: string) =>
      apiRequest<{ status_code: number | null; latency_ms: number; error_message: string | null }>(
        `/api/v1/seller/webhooks/${id}/test`,
        { method: 'POST', token },
      ),
    onSuccess: (res) =>
      notifyToast({
        title: res.status_code ? `Ping HTTP ${res.status_code}` : 'Ping Logged (Unreachable)',
        subtitle: `Latency: ${res.latency_ms}ms`,
        tone: res.status_code && res.status_code < 400 ? 'success' : 'info',
      }),
  })

  const createApiKey = useMutation({
    mutationFn: () =>
      apiRequest<{ raw_key: string; name: string }>('/api/v1/seller/api-keys', {
        method: 'POST',
        token,
        body: JSON.stringify({ name: apiKeyName }),
      }),
    onSuccess: (res) => {
      setApiKeyName('')
      setLastRawKey(res.raw_key)
      notifyToast({ title: 'B2B API Key Created', subtitle: 'Copy key now — shown once only' })
      void queryClient.invalidateQueries({ queryKey: ['seller-api-keys'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Key Create Failed', subtitle: e.message, tone: 'error' }),
  })

  const quickRestock = useMutation({
    mutationFn: ({ id, nextStock }: { id: string; nextStock: number }) =>
      apiRequest(`/api/v1/products/${id}`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ stock: nextStock }),
      }),
    onSuccess: (_d, vars) => {
      notifyToast({
        title: 'Inventory Restocked',
        subtitle: `Stock updated to ${vars.nextStock} (waitlist buyers alerted if restocked from 0)`,
      })
      void queryClient.invalidateQueries({ queryKey: ['seller-inventory-alerts'] })
      void queryClient.invalidateQueries({ queryKey: ['products'] })
      void queryClient.invalidateQueries({ queryKey: ['seller-analytics'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Restock Failed', subtitle: e.message, tone: 'error' }),
  })

  const upsertPriceTier = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/products/${activeTargetProductId}/price-tiers`, {
        method: 'POST',
        token,
        body: JSON.stringify({
          min_qty: Math.max(2, Number(tierMinQty)),
          unit_price_cents: Math.max(100, Math.round(Number(tierPriceThb) * 100)),
        }),
      }),
    onSuccess: () => {
      notifyToast({
        title: 'Wholesale Tier Saved',
        subtitle: `${tierMinQty}+ units @ ${tierPriceThb} THB/ea`,
      })
      void queryClient.invalidateQueries({ queryKey: ['product-price-tiers'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Tier Save Failed', subtitle: e.message, tone: 'error' }),
  })

  const bulkAdjustCatalog = useMutation({
    mutationFn: (pctDelta: number) => {
      const sample = (productsList.data?.items ?? []).slice(0, 10)
      return apiRequest<{ updated: number; skipped: number }>('/api/v1/seller/products/bulk', {
        method: 'PATCH',
        token,
        body: JSON.stringify({
          items: sample.map((p) => ({
            product_id: p.id,
            price_cents: Math.max(100, Math.round(p.price_cents * (1 + pctDelta))),
          })),
        }),
      })
    },
    onSuccess: (res) => {
      notifyToast({
        title: 'Bulk Price Update Applied',
        subtitle: `Updated ${res.updated} product(s) atomically`,
      })
      void queryClient.invalidateQueries({ queryKey: ['products'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Bulk Update Failed', subtitle: e.message, tone: 'error' }),
  })

  const answerQuestion = useMutation({
    mutationFn: ({ id, answer }: { id: string; answer: string }) =>
      apiRequest(`/api/v1/seller/questions/${id}/answer`, {
        method: 'POST',
        token,
        body: JSON.stringify({ answer }),
      }),
    onSuccess: (_d, vars) => {
      setQaDrafts((prev) => ({ ...prev, [vars.id]: '' }))
      notifyToast({
        title: 'Answer Posted',
        subtitle: 'Buyer has been notified automatically',
      })
      void queryClient.invalidateQueries({ queryKey: ['seller-questions'] })
      void queryClient.invalidateQueries({ queryKey: ['product-questions'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Answer Failed', subtitle: e.message, tone: 'error' }),
  })

  const shipOrder = useMutation({
    mutationFn: ({
      id,
      carrier,
      tracking_number,
    }: {
      id: string
      carrier: string
      tracking_number: string
    }) =>
      apiRequest<OrderDto>(`/api/v1/seller/orders/${id}/ship`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ carrier, tracking_number }),
      }),
    onSuccess: (ord) => {
      setShipOrderId(null)
      setShipTracking('')
      notifyToast({
        title: 'Order Shipped',
        subtitle: `${ord.carrier ?? 'Carrier'}: ${ord.tracking_number ?? ''}`,
      })
      void queryClient.invalidateQueries({ queryKey: ['seller-orders'] })
      void queryClient.invalidateQueries({ queryKey: ['seller-analytics'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Ship Failed', subtitle: e.message, tone: 'error' }),
  })

  const handleDownloadCsv = async (path: string, filename: string) => {
    try {
      const res = await fetch(path, {
        headers: { Authorization: `Bearer ${token}` },
      })
      if (!res.ok) throw new Error(`Export failed (${res.status})`)
      const text = await res.text()
      const blob = new Blob([text], { type: 'text/csv;charset=utf-8' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = filename
      a.click()
      URL.revokeObjectURL(url)
      notifyToast({ title: 'CSV Exported', subtitle: filename })
    } catch (err) {
      notifyToast({
        title: 'Export Failed',
        subtitle: err instanceof Error ? err.message : 'Unknown error',
        tone: 'error',
      })
    }
  }

  const returns = useQuery({
    queryKey: ['returns', token],
    queryFn: () => apiRequest<ReturnRequestDto[]>('/api/v1/returns', { token }),
  })

  const coupons = useQuery({
    queryKey: ['coupons'],
    queryFn: () => apiRequest<CouponDto[]>('/api/v1/coupons'),
  })

  const activeShopId = selectedShopId || myShops.data?.[0]?.id || ''

  const createShop = useMutation({
    mutationFn: () =>
      apiRequest<ShopDto>('/api/v1/shops', {
        method: 'POST',
        token,
        body: JSON.stringify({ name: shopName, slug: shopSlug, description: shopDesc }),
      }),
    onSuccess: () => {
      setShopName('')
      setShopSlug('')
      setShopDesc('')
      setErrMsg(null)
      void queryClient.invalidateQueries({ queryKey: ['my-shops'] })
      void queryClient.invalidateQueries({ queryKey: ['seller-analytics'] })
    },
    onError: (e: Error) => setErrMsg(e.message),
  })

  const createProduct = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/products', {
        method: 'POST',
        token,
        body: JSON.stringify({
          shop_id: activeShopId,
          title: prodTitle,
          slug: prodSlug,
          image_url: prodImageUrl || undefined,
          price_cents: Math.round(Number(prodPriceThb) * 100),
          currency: 'THB',
          stock: Number(prodStock),
        }),
      }),
    onSuccess: () => {
      setProdTitle('')
      setProdSlug('')
      setProdImageUrl('')
      setErrMsg(null)
      void queryClient.invalidateQueries({ queryKey: ['products'] })
      void queryClient.invalidateQueries({ queryKey: ['seller-analytics'] })
    },
    onError: (e: Error) => setErrMsg(e.message),
  })

  const updateOrderStatus = useMutation({
    mutationFn: ({ id, status }: { id: string; status: string }) =>
      apiRequest<OrderDto>(`/api/v1/seller/orders/${id}/status`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ status }),
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['seller-orders'] })
      void queryClient.invalidateQueries({ queryKey: ['seller-analytics'] })
      void queryClient.invalidateQueries({ queryKey: ['outbox'] })
    },
    onError: (e: Error) => setErrMsg(e.message),
  })

  const resolveReturn = useMutation({
    mutationFn: ({ id, decision }: { id: string; decision: 'approved' | 'rejected' }) =>
      apiRequest<ReturnRequestDto>(`/api/v1/seller/returns/${id}`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ decision, resolution_note: `Marked ${decision}` }),
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['returns'] })
      void queryClient.invalidateQueries({ queryKey: ['seller-orders'] })
      void queryClient.invalidateQueries({ queryKey: ['seller-analytics'] })
    },
    onError: (e: Error) => setErrMsg(e.message),
  })

  const saveShippingProfile = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/shops/${activeShopId}/shipping`, {
        method: 'PUT',
        token,
        body: JSON.stringify({
          standard_fee_cents: Math.round(Number(stdShipThb) * 100),
          express_fee_cents: Math.round(Number(expShipThb) * 100),
          free_shipping_threshold_cents: Math.round(Number(freeShipThb) * 100),
        }),
      }),
    onSuccess: () => {
      notifyToast({ title: 'Shipping Profile Saved', subtitle: 'Updated shop shipping rates' })
    },
    onError: (e: Error) => notifyToast({ title: 'Shipping Error', subtitle: e.message, tone: 'error' }),
  })

  const createCoupon = useMutation({
    mutationFn: () =>
      apiRequest<CouponDto>('/api/v1/coupons', {
        method: 'POST',
        token,
        body: JSON.stringify({
          shop_id: couponAutoApply ? null : activeShopId,
          code: couponCode,
          discount_type: couponType,
          discount_percent: Number(couponPercent),
          fixed_discount_cents: Math.round(Number(couponFixedThb) * 100),
          auto_apply: couponAutoApply,
        }),
      }),
    onSuccess: () => {
      setCouponCode('')
      setErrMsg(null)
      notifyToast({ title: 'Promotion Created' })
      void queryClient.invalidateQueries({ queryKey: ['coupons'] })
    },
    onError: (e: Error) => setErrMsg(e.message),
  })

  const handleFileUpload = async (file: File | undefined) => {
    if (!file) return
    setUploading(true)
    setErrMsg(null)
    try {
      const res = await uploadProductImage(token, file)
      setProdImageUrl(res.url)
    } catch (e) {
      setErrMsg((e as Error).message)
    } finally {
      setUploading(false)
    }
  }

  return (
    <div className="space-y-6">
      {errMsg && (
        <div className="rounded-lg border border-rose-800 bg-rose-950/60 px-4 py-2 text-xs text-rose-300">
          {errMsg}
        </div>
      )}

      {/* KPI Analytics Grid */}
      <section className="grid gap-4 sm:grid-cols-2 lg:grid-cols-6">
        {[
          {
            label: 'Gross Revenue',
            value: `${((analytics.data?.gross_revenue_cents ?? 0) / 100).toLocaleString()} THB`,
            accent: 'text-emerald-400',
          },
          { label: 'Total Orders', value: analytics.data?.total_orders ?? 0, accent: 'text-sky-400' },
          {
            label: 'Pending Ship',
            value: analytics.data?.pending_fulfillment_orders ?? 0,
            accent: 'text-amber-400',
          },
          {
            label: 'Open Returns',
            value: analytics.data?.open_return_requests ?? 0,
            accent: 'text-rose-400',
          },
          {
            label: 'Active Products',
            value: analytics.data?.active_products ?? 0,
            accent: 'text-slate-100',
          },
          {
            label: 'My Shops',
            value: analytics.data?.total_shops ?? 0,
            accent: 'text-violet-400',
          },
        ].map((kpi) => (
          <div
            key={kpi.label}
            className="rounded-xl border border-slate-800 bg-slate-900/60 p-4"
          >
            <p className="flex items-center gap-1 text-[11px] uppercase tracking-wider text-slate-400">
              <BarChart3 className="h-3 w-3" />
              {kpi.label}
            </p>
            <p className={`mt-1 font-mono text-lg font-bold ${kpi.accent}`}>
              {analytics.isLoading ? (
                <span className="inline-block h-6 w-14 animate-pulse rounded bg-slate-800" />
              ) : (
                kpi.value
              )}
            </p>
          </div>
        ))}
      </section>

      <div className="grid gap-6 md:grid-cols-2">
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <h3 className="mb-3 flex items-center gap-2 text-sm font-semibold">
            <Store className="h-4 w-4 text-emerald-400" />
            My Shops
          </h3>
          {myShops.isLoading ? (
            <div className="mb-4">
              <CardListSkeleton rows={2} />
            </div>
          ) : (
            <ul className="mb-4 space-y-2 text-xs">
              {myShops.data?.map((s) => (
                <li
                  key={s.id}
                  className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
                >
                  <span className="font-medium text-slate-100">{s.name}</span>
                  <span className="text-slate-400">/{s.slug}</span>
                </li>
              ))}
            </ul>
          )}
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault()
              createShop.mutate()
            }}
            className="space-y-2"
          >
            <div className="grid grid-cols-2 gap-2">
              <input
                value={shopName}
                onChange={(e) => setShopName(e.target.value)}
                placeholder="Shop name"
                required
                className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs"
              />
              <input
                value={shopSlug}
                onChange={(e) => setShopSlug(e.target.value)}
                placeholder="shop-slug"
                required
                className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs"
              />
            </div>
            <input
              value={shopDesc}
              onChange={(e) => setShopDesc(e.target.value)}
              placeholder="Description"
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs"
            />
            <button
              type="submit"
              className="inline-flex items-center gap-1 rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950"
            >
              <Plus className="h-3.5 w-3.5" />
              Create Shop
            </button>
          </form>
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <h3 className="mb-3 flex items-center gap-2 text-sm font-semibold">
            <Plus className="h-4 w-4 text-sky-400" />
            Add Product (+ SeaweedFS S3 Image Upload)
          </h3>
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault()
              createProduct.mutate()
            }}
            className="space-y-2"
          >
            <select
              value={activeShopId}
              onChange={(e) => setSelectedShopId(e.target.value)}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs"
            >
              {myShops.data?.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
            <div className="grid grid-cols-2 gap-2">
              <input
                value={prodTitle}
                onChange={(e) => setProdTitle(e.target.value)}
                placeholder="Product title"
                required
                className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs"
              />
              <input
                value={prodSlug}
                onChange={(e) => setProdSlug(e.target.value)}
                placeholder="product-slug"
                required
                className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs"
              />
            </div>
            <div className="grid grid-cols-2 gap-2">
              <input
                type="number"
                value={prodPriceThb}
                onChange={(e) => setProdPriceThb(e.target.value)}
                placeholder="Price (THB)"
                required
                className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs"
              />
              <input
                type="number"
                value={prodStock}
                onChange={(e) => setProdStock(e.target.value)}
                placeholder="Stock"
                required
                className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs"
              />
            </div>
            <div className="flex items-center gap-2">
              <label className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs text-slate-300 hover:bg-slate-800">
                <Upload className="h-3.5 w-3.5 text-sky-400" />
                {uploading ? 'Uploading to S3...' : 'Upload Image (SeaweedFS)'}
                <input
                  type="file"
                  accept="image/*"
                  className="hidden"
                  onChange={(e) => void handleFileUpload(e.target.files?.[0])}
                />
              </label>
              {prodImageUrl && (
                <span className="truncate text-[11px] text-emerald-400">
                  Uploaded ✓
                </span>
              )}
            </div>
            <button
              type="submit"
              className="inline-flex items-center gap-1 rounded-lg bg-sky-500 px-3 py-1.5 text-xs font-semibold text-slate-950"
            >
              <Plus className="h-3.5 w-3.5" />
              Create Product
            </button>
          </form>
        </section>
      </div>

      {/* Orders & Returns */}
      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
            <h3 className="flex items-center gap-2 text-sm font-semibold">
              <ShoppingBag className="h-4 w-4 text-amber-400" />
              Seller Fulfillment Queue ({sellerOrders.data?.length ?? 0})
            </h3>
            <div className="flex gap-1.5">
              <button
                type="button"
                onClick={() =>
                  void handleDownloadCsv('/api/v1/seller/orders/export.csv', 'orders.csv')
                }
                className="inline-flex items-center gap-1 rounded bg-slate-800 px-2 py-1 text-[11px] text-slate-200 hover:bg-slate-700"
              >
                <Download className="h-3 w-3 text-emerald-400" />
                Orders CSV
              </button>
              <button
                type="button"
                onClick={() =>
                  void handleDownloadCsv('/api/v1/seller/products/export.csv', 'products.csv')
                }
                className="inline-flex items-center gap-1 rounded bg-slate-800 px-2 py-1 text-[11px] text-slate-200 hover:bg-slate-700"
              >
                <Download className="h-3 w-3 text-sky-400" />
                Products CSV
              </button>
            </div>
          </div>
          <ul className="space-y-2.5 text-xs">
            {sellerOrders.data?.map((o) => (
              <li
                key={o.id}
                className="space-y-2 rounded-lg border border-slate-800 bg-slate-950/60 p-3"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <p className="font-semibold text-slate-100">
                      {o.shop_name} · {o.id.slice(0, 8)}
                    </p>
                    <p className="text-slate-400">
                      {(o.subtotal_cents / 100).toLocaleString()} {o.currency} ·{' '}
                      <span className="uppercase text-amber-300">{o.status}</span>
                    </p>
                    {o.tracking_number && (
                      <p className="mt-0.5 font-mono text-[11px] text-sky-300">
                        <Truck className="mr-1 inline h-3 w-3" />
                        {o.carrier}: {o.tracking_number}
                      </p>
                    )}
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(o.status === 'paid' || o.status === 'processing') && (
                      <button
                        type="button"
                        onClick={() =>
                          setShipOrderId(shipOrderId === o.id ? null : o.id)
                        }
                        className="inline-flex items-center gap-1 rounded bg-emerald-500/20 px-2 py-1 font-medium text-emerald-300 hover:bg-emerald-500/30"
                      >
                        <Truck className="h-3 w-3" />
                        Ship + Track
                      </button>
                    )}
                    {(NEXT_STATUS_ACTIONS[o.status] ?? []).map((act) => (
                      <button
                        key={act.next}
                        type="button"
                        onClick={() =>
                          updateOrderStatus.mutate({ id: o.id, status: act.next })
                        }
                        className="rounded bg-sky-500/20 px-2 py-1 font-medium text-sky-300 hover:bg-sky-500/30"
                      >
                        {act.label}
                      </button>
                    ))}
                  </div>
                </div>
                {shipOrderId === o.id && (
                  <div className="flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
                    <input
                      value={shipCarrier}
                      onChange={(e) => setShipCarrier(e.target.value)}
                      placeholder="Carrier (e.g. Kerry Express)"
                      className="w-36 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-xs"
                    />
                    <input
                      value={shipTracking}
                      onChange={(e) => setShipTracking(e.target.value)}
                      placeholder="Tracking # (min 4 chars)"
                      className="flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-xs font-mono"
                    />
                    <button
                      type="button"
                      disabled={shipTracking.trim().length < 4 || shipOrder.isPending}
                      onClick={() =>
                        shipOrder.mutate({
                          id: o.id,
                          carrier: shipCarrier,
                          tracking_number: shipTracking,
                        })
                      }
                      className="rounded bg-emerald-500 px-2.5 py-1 text-xs font-semibold text-slate-950 disabled:opacity-40"
                    >
                      Save Tracking
                    </button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        </section>

        <section className="space-y-5 rounded-xl border border-slate-800 bg-slate-900/60 p-5">
          <div>
            <h3 className="mb-3 flex items-center gap-2 text-sm font-semibold">
              <RotateCcw className="h-4 w-4 text-rose-400" />
              Return Requests ({returns.data?.length ?? 0})
            </h3>
            <ul className="space-y-2 text-xs">
              {returns.data?.map((r) => (
                <li
                  key={r.id}
                  className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 p-3"
                >
                  <div>
                    <p className="font-medium text-slate-200">
                      Order {r.order_id.slice(0, 8)} ({r.status})
                    </p>
                    <p className="text-slate-400">{r.reason}</p>
                  </div>
                  {r.status === 'requested' && (
                    <div className="flex gap-1.5">
                      <button
                        type="button"
                        onClick={() =>
                          resolveReturn.mutate({ id: r.id, decision: 'approved' })
                        }
                        className="rounded bg-emerald-500/20 px-2 py-1 text-emerald-300"
                      >
                        Approve &amp; Refund
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          resolveReturn.mutate({ id: r.id, decision: 'rejected' })
                        }
                        className="rounded bg-rose-500/20 px-2 py-1 text-rose-300"
                      >
                        Reject
                      </button>
                    </div>
                  )}
                </li>
              ))}
            </ul>
          </div>

          <div className="border-t border-slate-800 pt-4">
            <h3 className="mb-2 flex items-center gap-2 text-sm font-semibold">
              <Tag className="h-4 w-4 text-violet-400" />
              Shop Coupons
            </h3>
            <div className="mb-3 flex flex-wrap gap-1.5">
              {coupons.data?.map((c) => (
                <span
                  key={c.id}
                  className="rounded-full border border-violet-500/40 bg-violet-500/10 px-2.5 py-0.5 text-[11px] text-violet-200"
                >
                  {c.code} ({c.discount_percent}%)
                </span>
              ))}
            </div>
            <form
              onSubmit={(e: FormEvent) => {
                e.preventDefault()
                createCoupon.mutate()
              }}
              className="space-y-2"
            >
              <div className="flex flex-wrap gap-2">
                <input
                  value={couponCode}
                  onChange={(e) => setCouponCode(e.target.value)}
                  placeholder="CODE20"
                  required
                  className="min-w-28 flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs uppercase"
                />
                <button
                  type="button"
                  onClick={() => setCouponType(couponType === 'percent' ? 'fixed' : 'percent')}
                  className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs text-slate-200"
                >
                  {couponType === 'percent' ? '% Off' : 'THB Off'}
                </button>
                {couponType === 'percent' ? (
                  <input
                    type="number"
                    min="1"
                    max="90"
                    value={couponPercent}
                    onChange={(e) => setCouponPercent(e.target.value)}
                    className="w-20 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
                  />
                ) : (
                  <input
                    type="number"
                    min="1"
                    value={couponFixedThb}
                    onChange={(e) => setCouponFixedThb(e.target.value)}
                    placeholder="THB"
                    className="w-24 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
                  />
                )}
                <button
                  type="submit"
                  className="rounded-lg bg-violet-500 px-3 py-1.5 text-xs font-semibold text-slate-950"
                >
                  Create
                </button>
              </div>
              <label className="flex items-center gap-1.5 text-[11px] text-slate-400">
                <input
                  type="checkbox"
                  checked={couponAutoApply}
                  onChange={(e) => setCouponAutoApply(e.target.checked)}
                />
                Auto-apply promotion at checkout (Admin platform-wide)
              </label>
            </form>
          </div>

          <div className="border-t border-slate-800 pt-4 space-y-2">
            <h3 className="text-sm font-semibold text-slate-100">
              Shop Shipping Profile (THB)
            </h3>
            <div className="grid grid-cols-3 gap-2 text-xs">
              <input
                type="number"
                min="0"
                value={stdShipThb}
                onChange={(e) => setStdShipThb(e.target.value)}
                placeholder="Standard THB"
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5"
              />
              <input
                type="number"
                min="0"
                value={expShipThb}
                onChange={(e) => setExpShipThb(e.target.value)}
                placeholder="Express THB"
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5"
              />
              <input
                type="number"
                min="0"
                value={freeShipThb}
                onChange={(e) => setFreeShipThb(e.target.value)}
                placeholder="Free ≥ THB"
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5"
              />
            </div>
            <button
              type="button"
              disabled={!activeShopId || saveShippingProfile.isPending}
              onClick={() => saveShippingProfile.mutate()}
              className="rounded-lg bg-emerald-500/20 px-3 py-1.5 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/30"
            >
              Save Shipping Rates
            </button>
          </div>

          <div className="border-t border-slate-800 pt-4 space-y-3">
            <h3 className="text-sm font-semibold text-slate-100">
              SKU Variants &amp; Multi-Image Gallery Manager
            </h3>
            <select
              value={activeTargetProductId}
              onChange={(e) => setTargetProductId(e.target.value)}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
            >
              {productsList.data?.items.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.title}
                </option>
              ))}
            </select>
            <form
              onSubmit={(e: FormEvent) => {
                e.preventDefault()
                addVariant.mutate()
              }}
              className="grid grid-cols-2 gap-2"
            >
              <input
                value={varSku}
                onChange={(e) => setVarSku(e.target.value)}
                placeholder="SKU (e.g. KB-BLU)"
                required
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
              />
              <input
                value={varLabel}
                onChange={(e) => setVarLabel(e.target.value)}
                placeholder="Label (e.g. Blue Switch)"
                required
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
              />
              <input
                type="number"
                value={varPriceThb}
                onChange={(e) => setVarPriceThb(e.target.value)}
                placeholder="Price THB"
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
              />
              <div className="flex gap-2">
                <input
                  type="number"
                  value={varStock}
                  onChange={(e) => setVarStock(e.target.value)}
                  placeholder="Stock"
                  className="w-20 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1.5 text-xs"
                />
                <button
                  type="submit"
                  className="flex-1 rounded-lg bg-sky-500 px-2.5 py-1.5 text-xs font-semibold text-slate-950"
                >
                  + Variant
                </button>
              </div>
            </form>
            <form
              onSubmit={(e: FormEvent) => {
                e.preventDefault()
                addGalleryImage.mutate()
              }}
              className="flex gap-2"
            >
              <input
                value={galleryUrl}
                onChange={(e) => setGalleryUrl(e.target.value)}
                placeholder="Gallery Image URL (or S3 URL)"
                required
                className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
              />
              <button
                type="submit"
                className="rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950"
              >
                + Gallery
              </button>
            </form>
            <div className="flex flex-wrap items-center gap-2 border-t border-slate-800 pt-3">
              <input
                type="number"
                min="2"
                value={tierMinQty}
                onChange={(e) => setTierMinQty(e.target.value)}
                placeholder="Min Qty"
                className="w-20 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-xs"
              />
              <input
                type="number"
                min="1"
                value={tierPriceThb}
                onChange={(e) => setTierPriceThb(e.target.value)}
                placeholder="Tier THB"
                className="w-24 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-xs"
              />
              <button
                type="button"
                disabled={!activeTargetProductId || upsertPriceTier.isPending}
                onClick={() => upsertPriceTier.mutate()}
                className="rounded-lg bg-violet-500/20 px-2.5 py-1 text-xs font-semibold text-violet-300 hover:bg-violet-500/30"
              >
                + Wholesale Tier
              </button>
              <button
                type="button"
                disabled={bulkAdjustCatalog.isPending}
                onClick={() => bulkAdjustCatalog.mutate(-0.05)}
                className="ml-auto rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs text-amber-300 hover:border-amber-500"
              >
                Bulk -5% Sale
              </button>
            </div>
          </div>
        </section>
      </div>

      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="flex items-center gap-2 text-sm font-semibold">
              <BarChart3 className="h-4 w-4 text-emerald-400" />
              {analyticsDays}-Day Revenue Trend &amp; Top Selling Products
            </h3>
            <div className="flex gap-1">
              {([7, 30, 90] as const).map((d) => (
                <button
                  key={d}
                  type="button"
                  onClick={() => setAnalyticsDays(d)}
                  className={`rounded px-2 py-0.5 font-mono text-[11px] ${
                    analyticsDays === d
                      ? 'bg-emerald-500/20 font-semibold text-emerald-300'
                      : 'bg-slate-800 text-slate-400 hover:text-slate-200'
                  }`}
                >
                  {d}D
                </button>
              ))}
            </div>
          </div>
          {breakdown.data && (
            <>
              <div className="flex h-28 items-end gap-2 rounded-lg border border-slate-800 bg-slate-950/60 p-3">
                {(() => {
                  const maxRev = Math.max(
                    1,
                    ...breakdown.data.daily_revenue.map((d) => d.revenue_cents),
                  )
                  return breakdown.data.daily_revenue.map((d) => {
                    const pct = Math.max(8, Math.round((d.revenue_cents / maxRev) * 100))
                    return (
                      <div key={d.day} className="flex flex-1 flex-col items-center gap-1">
                        <div
                          title={`${d.day}: ${(d.revenue_cents / 100).toLocaleString()} THB (${d.orders} orders)`}
                          style={{ height: `${pct}%` }}
                          className="w-full rounded-t bg-emerald-500/70 transition hover:bg-emerald-400"
                        />
                        <span className="font-mono text-[10px] text-slate-400">{d.day}</span>
                      </div>
                    )
                  })
                })()}
              </div>
              <ul className="space-y-1.5 text-xs">
                {breakdown.data.top_products.length === 0 ? (
                  <li className="text-slate-400">No completed sales yet.</li>
                ) : (
                  breakdown.data.top_products.map((tp) => (
                    <li
                      key={tp.product_id}
                      className="flex items-center justify-between rounded-lg bg-slate-950/60 px-3 py-1.5"
                    >
                      <span className="truncate text-slate-200">
                        {tp.title} ({tp.units_sold} sold)
                      </span>
                      <span className="font-mono text-emerald-400">
                        {(tp.revenue_cents / 100).toLocaleString()} THB
                      </span>
                    </li>
                  ))
                )}
              </ul>
            </>
          )}
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
          <h3 className="text-sm font-semibold text-slate-100">
            Customer Reviews &amp; Seller Replies ({sellerReviews.data?.length ?? 0})
          </h3>
          {sellerReviews.data?.length === 0 ? (
            <p className="text-xs text-slate-400">No customer reviews yet.</p>
          ) : (
            <ul className="space-y-2.5 text-xs">
              {sellerReviews.data?.slice(0, 6).map((rev) => (
                <li
                  key={rev.id}
                  className="space-y-2 rounded-lg border border-slate-800 bg-slate-950/60 p-3"
                >
                  <div className="flex justify-between">
                    <span className="font-semibold text-slate-200">{rev.buyer_name}</span>
                    <span className="text-amber-300">{'★'.repeat(rev.rating)}</span>
                  </div>
                  <p className="text-slate-300">{rev.comment}</p>
                  {rev.seller_reply ? (
                    <p className="rounded bg-slate-900 px-2 py-1 text-emerald-300">
                      Replied: {rev.seller_reply}
                    </p>
                  ) : (
                    <div className="flex gap-2">
                      <input
                        value={replyDrafts[rev.id] ?? ''}
                        onChange={(e) =>
                          setReplyDrafts((prev) => ({ ...prev, [rev.id]: e.target.value }))
                        }
                        placeholder="Write merchant reply..."
                        className="flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-xs"
                      />
                      <button
                        type="button"
                        disabled={!(replyDrafts[rev.id] ?? '').trim()}
                        onClick={() =>
                          replyReview.mutate({ id: rev.id, reply: replyDrafts[rev.id] ?? '' })
                        }
                        className="rounded bg-emerald-500 px-2.5 py-1 font-semibold text-slate-950 disabled:opacity-40"
                      >
                        Reply
                      </button>
                    </div>
                  )}
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>

      {/* Low-Stock & Out-of-Stock Quick Restock Alerts */}
      {inventoryAlerts.data && inventoryAlerts.data.length > 0 && (
        <section className="rounded-xl border border-amber-800/60 bg-amber-950/20 p-5 space-y-3">
          <h3 className="text-sm font-semibold text-amber-300">
            Low-Stock &amp; Out-of-Stock Alerts ({inventoryAlerts.data.length})
          </h3>
          <ul className="space-y-2 text-xs">
            {inventoryAlerts.data.slice(0, 8).map((item) => (
              <li
                key={item.id}
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/70 px-3 py-2"
              >
                <div>
                  <span className="font-semibold text-slate-100">{item.title}</span>{' '}
                  <span className="text-slate-400">({item.shop_name})</span>
                  <span
                    className={`ml-2 rounded px-1.5 py-0.5 font-mono text-[10px] ${
                      item.stock === 0
                        ? 'bg-rose-500/20 text-rose-300'
                        : 'bg-amber-500/20 text-amber-300'
                    }`}
                  >
                    Stock: {item.stock} / min {item.low_stock_threshold}
                  </span>
                </div>
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    disabled={quickRestock.isPending}
                    onClick={() =>
                      quickRestock.mutate({ id: item.id, nextStock: item.stock + 10 })
                    }
                    className="rounded bg-emerald-500/20 px-2 py-1 font-semibold text-emerald-300 hover:bg-emerald-500/30"
                  >
                    +10
                  </button>
                  <button
                    type="button"
                    disabled={quickRestock.isPending}
                    onClick={() =>
                      quickRestock.mutate({ id: item.id, nextStock: item.stock + 50 })
                    }
                    className="rounded bg-sky-500/20 px-2 py-1 font-semibold text-sky-300 hover:bg-sky-500/30"
                  >
                    +50
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}

      {/* Conversion Funnel & Category GMV Analytics */}
      {funnel.data && (
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="flex items-center gap-2 text-sm font-semibold text-slate-100">
              <BarChart3 className="h-4 w-4 text-sky-400" />
              E-Commerce Conversion Funnel &amp; Category GMV
            </h3>
            <div className="flex flex-wrap gap-3 text-xs font-mono">
              <span className="text-emerald-400">
                Conv: {funnel.data.conversion_rate_pct.toFixed(2)}%
              </span>
              <span className="text-sky-300">
                AOV: {(funnel.data.average_order_value_cents / 100).toLocaleString()} THB
              </span>
              <span className="text-violet-300">
                Repeat Buyers: {funnel.data.repeat_buyer_rate_pct.toFixed(1)}%
              </span>
            </div>
          </div>
          <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
            {[
              { label: 'Product Views', value: funnel.data.views, color: 'text-slate-100' },
              { label: 'Add to Cart', value: funnel.data.add_to_carts, color: 'text-sky-300' },
              { label: 'Checkout Started', value: funnel.data.checkouts_started, color: 'text-amber-300' },
              { label: 'Paid Orders', value: funnel.data.orders_paid, color: 'text-emerald-400' },
            ].map((stage) => (
              <div
                key={stage.label}
                className="rounded-lg border border-slate-800 bg-slate-950/60 p-3 text-center"
              >
                <p className={`font-mono text-lg font-bold ${stage.color}`}>
                  {stage.value.toLocaleString()}
                </p>
                <p className="text-[11px] text-slate-400">{stage.label}</p>
              </div>
            ))}
          </div>
          {funnel.data.top_categories.length > 0 && (
            <ul className="grid gap-1.5 text-xs sm:grid-cols-2">
              {funnel.data.top_categories.map((cat) => (
                <li
                  key={cat.category_name}
                  className="flex items-center justify-between rounded-lg bg-slate-950/60 px-3 py-1.5"
                >
                  <span className="text-slate-200">
                    {cat.category_name} ({cat.orders_count} orders)
                  </span>
                  <span className="font-mono text-emerald-400">
                    {(cat.gmv_cents / 100).toLocaleString()} THB
                  </span>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}

      {/* Product Q&A Management Inbox */}
      <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
        <h3 className="flex items-center gap-2 text-sm font-semibold text-slate-100">
          <HelpCircle className="h-4 w-4 text-sky-400" />
          Product Q&amp;A Inbox ({sellerQuestions.data?.filter((q) => !q.answer).length ?? 0} unanswered /{' '}
          {sellerQuestions.data?.length ?? 0} total)
        </h3>
        {!sellerQuestions.data || sellerQuestions.data.length === 0 ? (
          <p className="text-xs text-slate-400">No buyer questions yet.</p>
        ) : (
          <ul className="space-y-2.5 text-xs">
            {sellerQuestions.data.slice(0, 12).map((q) => (
              <li
                key={q.id}
                className="space-y-2 rounded-lg border border-slate-800 bg-slate-950/60 p-3"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-semibold text-emerald-300">{q.product_title}</span>
                  <span className="text-[11px] text-slate-400">
                    Asked by {q.buyer_name}
                  </span>
                </div>
                <p className="text-slate-200">Q: {q.question}</p>
                {q.answer ? (
                  <p className="rounded bg-slate-900 px-2.5 py-1.5 text-emerald-300">
                    A: {q.answer}
                  </p>
                ) : (
                  <div className="flex gap-2">
                    <input
                      value={qaDrafts[q.id] ?? ''}
                      onChange={(e) =>
                        setQaDrafts((prev) => ({ ...prev, [q.id]: e.target.value }))
                      }
                      placeholder="Write official seller answer..."
                      className="flex-1 rounded border border-slate-700 bg-slate-900 px-2.5 py-1 text-xs"
                    />
                    <button
                      type="button"
                      disabled={(qaDrafts[q.id] ?? '').trim().length < 2 || answerQuestion.isPending}
                      onClick={() =>
                        answerQuestion.mutate({ id: q.id, answer: qaDrafts[q.id] ?? '' })
                      }
                      className="rounded bg-emerald-500 px-3 py-1 font-semibold text-slate-950 disabled:opacity-40"
                    >
                      Answer
                    </button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        )}
      </section>

      {/* Developer Console: Outbound Webhooks & B2B API Keys */}
      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
          <h3 className="text-sm font-semibold text-slate-100">
            Outbound Shop Webhooks ({webhooks.data?.length ?? 0})
          </h3>
          <div className="flex flex-wrap gap-2">
            <input
              value={whUrl}
              onChange={(e) => setWhUrl(e.target.value)}
              placeholder="https://erp.example.com/webhook"
              className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
            />
            <input
              value={whSecret}
              onChange={(e) => setWhSecret(e.target.value)}
              placeholder="Signing secret"
              className="w-40 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 font-mono text-xs"
            />
            <button
              type="button"
              disabled={!activeShopId || !whUrl.trim() || createWebhook.isPending}
              onClick={() => createWebhook.mutate()}
              className="rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950 disabled:opacity-40"
            >
              Add
            </button>
          </div>
          <ul className="space-y-1.5 text-xs">
            {webhooks.data?.map((wh) => (
              <li
                key={wh.id}
                className="flex items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
              >
                <span className="truncate font-mono text-slate-300">{wh.target_url}</span>
                <button
                  type="button"
                  onClick={() => testWebhook.mutate(wh.id)}
                  className="shrink-0 rounded bg-sky-500/20 px-2 py-0.5 text-[11px] text-sky-300 hover:bg-sky-500/30"
                >
                  Send Test Ping
                </button>
              </li>
            ))}
          </ul>
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
          <h3 className="text-sm font-semibold text-slate-100">
            B2B Merchant API Keys (`X-Api-Key`) ({apiKeys.data?.length ?? 0})
          </h3>
          <div className="flex gap-2">
            <input
              value={apiKeyName}
              onChange={(e) => setApiKeyName(e.target.value)}
              placeholder="Key label (e.g. ERP Sync)"
              className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
            />
            <button
              type="button"
              disabled={apiKeyName.trim().length < 2 || createApiKey.isPending}
              onClick={() => createApiKey.mutate()}
              className="rounded-lg bg-violet-500 px-3 py-1.5 text-xs font-semibold text-slate-950 disabled:opacity-40"
            >
              Generate Key
            </button>
          </div>
          {lastRawKey && (
            <p className="break-all rounded-lg border border-emerald-700/50 bg-emerald-950/30 p-2 font-mono text-[11px] text-emerald-300">
              {lastRawKey}
            </p>
          )}
          <ul className="space-y-1.5 text-xs">
            {apiKeys.data?.map((k) => (
              <li
                key={k.id}
                className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-1.5"
              >
                <span className="font-medium text-slate-200">{k.name}</span>
                <span className="font-mono text-slate-400">{k.key_prefix}…</span>
              </li>
            ))}
          </ul>
        </section>
      </div>

      {/* Top VIP Buyers (CLV Leaderboard) */}
      {topBuyers.data && topBuyers.data.length > 0 && (
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-2.5">
          <h3 className="text-sm font-semibold text-slate-100">
            Top VIP Buyers &amp; Customer Lifetime Value ({topBuyers.data.length})
          </h3>
          <ul className="grid gap-2 text-xs sm:grid-cols-2">
            {topBuyers.data.slice(0, 6).map((b) => (
              <li
                key={b.buyer_id}
                className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
              >
                <div className="min-w-0">
                  <p className="truncate font-semibold text-slate-100">{b.display_name}</p>
                  <p className="truncate font-mono text-[11px] text-slate-400">
                    {b.order_count} orders · {b.email}
                  </p>
                </div>
                <span className="shrink-0 font-mono font-semibold text-emerald-400">
                  {(b.total_spent_cents / 100).toLocaleString()} THB
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}

      {/* Batch 16: Shop Vacation Mode / Announcement & Product Velocity Forecast */}
      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-3">
          <h3 className="text-sm font-semibold text-slate-100">
            Shop Vacation Mode &amp; Storefront Banner
          </h3>
          <label className="flex items-center gap-2 text-xs text-slate-300">
            <input
              type="checkbox"
              checked={vacationMode}
              onChange={(e) => setVacationMode(e.target.checked)}
              className="rounded border-slate-700"
            />
            Enable Vacation Mode (temporarily pauses new checkouts for this shop)
          </label>
          <input
            value={shopAnnouncement}
            onChange={(e) => setShopAnnouncement(e.target.value)}
            placeholder="Storefront banner (e.g. Holiday shipping resumes Jan 2)"
            className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs"
          />
          <button
            type="button"
            disabled={!activeShopId || saveShopSettings.isPending}
            onClick={() => saveShopSettings.mutate()}
            className="rounded-lg bg-amber-500 px-3 py-1.5 text-xs font-semibold text-slate-950 disabled:opacity-40"
          >
            Save Shop Settings
          </button>
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-2.5">
          <h3 className="text-sm font-semibold text-slate-100">
            Product Velocity &amp; Stockout Forecast (30d)
          </h3>
          {!productVelocity.data || productVelocity.data.length === 0 ? (
            <p className="text-xs text-slate-400">No active SKUs to forecast yet.</p>
          ) : (
            <ul className="space-y-1.5 text-xs">
              {productVelocity.data.slice(0, 6).map((v) => (
                <li
                  key={v.product_id}
                  className="flex items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
                >
                  <div className="min-w-0">
                    <p className="truncate font-medium text-slate-200">{v.title}</p>
                    <p className="font-mono text-[11px] text-slate-400">
                      Sold 30d: {v.units_sold_30d} · Burn: {v.daily_burn_rate}/day · Stock: {v.stock}
                    </p>
                  </div>
                  <span
                    className={`shrink-0 rounded px-2 py-0.5 font-mono text-[11px] ${
                      v.days_until_stockout !== null && v.days_until_stockout <= 14
                        ? 'bg-rose-500/20 text-rose-300'
                        : 'bg-emerald-500/15 text-emerald-300'
                    }`}
                  >
                    {v.days_until_stockout !== null ? `${v.days_until_stockout}d left` : 'Stable'}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>

      {/* Batch 17: Monthly Buyer Cohort Retention & GMV Growth */}
      {monthlyCohorts.data && monthlyCohorts.data.length > 0 && (
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-2.5">
          <h3 className="text-sm font-semibold text-slate-100">
            Monthly Buyer Cohort Retention &amp; GMV ({monthlyCohorts.data.length} months)
          </h3>
          <ul className="grid gap-2 text-xs sm:grid-cols-3">
            {monthlyCohorts.data.slice(0, 6).map((c) => (
              <li
                key={c.cohort_month}
                className="rounded-lg border border-slate-800 bg-slate-950/60 p-3"
              >
                <div className="flex items-center justify-between">
                  <span className="font-mono font-semibold text-sky-300">{c.cohort_month}</span>
                  <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 font-mono text-[11px] text-emerald-300">
                    {c.retention_pct}% repeat
                  </span>
                </div>
                <p className="mt-1 font-mono text-[11px] text-slate-400">
                  Buyers: {c.new_buyers} ({c.repeat_buyers} repeat) · GMV:{' '}
                  {(c.monthly_gmv_cents / 100).toLocaleString()} THB
                </p>
              </li>
            ))}
          </ul>
        </section>
      )}

      {/* Batch 18: Refund-Rate Diagnostics & Search Demand Gaps */}
      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-2.5">
          <h3 className="text-sm font-semibold text-slate-100">
            Shop Refund &amp; Cancellation Rate Diagnostics
          </h3>
          {!refundRates.data || refundRates.data.length === 0 ? (
            <p className="text-xs text-slate-400">No order history yet.</p>
          ) : (
            <ul className="space-y-1.5 text-xs">
              {refundRates.data.slice(0, 6).map((r) => (
                <li
                  key={r.shop_id}
                  className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
                >
                  <div>
                    <p className="font-medium text-slate-200">{r.shop_name}</p>
                    <p className="font-mono text-[11px] text-slate-400">
                      {r.refunded_or_cancelled}/{r.total_orders} orders ·{' '}
                      {(r.refunded_cents / 100).toLocaleString()} THB
                    </p>
                  </div>
                  <span
                    className={`rounded px-2 py-0.5 font-mono text-[11px] ${
                      r.refund_rate_pct > 15
                        ? 'bg-rose-500/20 text-rose-300'
                        : 'bg-emerald-500/15 text-emerald-300'
                    }`}
                  >
                    {r.refund_rate_pct}%
                  </span>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-2.5">
          <h3 className="text-sm font-semibold text-slate-100">
            Search Intelligence: Top Queries &amp; Zero-Result Gaps
          </h3>
          <div className="grid gap-3 sm:grid-cols-2 text-xs">
            <div>
              <p className="mb-1 text-[11px] font-semibold text-sky-300">Top Queries</p>
              {topSearches.data?.top_queries.length ? (
                <ul className="space-y-1">
                  {topSearches.data.top_queries.slice(0, 5).map((q) => (
                    <li
                      key={q.query}
                      className="flex justify-between rounded bg-slate-950/60 px-2 py-1 font-mono"
                    >
                      <span className="truncate text-slate-200">{q.query}</span>
                      <span className="text-slate-400">{q.search_count}x</span>
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="text-[11px] text-slate-500">No searches logged yet.</p>
              )}
            </div>
            <div>
              <p className="mb-1 text-[11px] font-semibold text-amber-300">Zero-Result Gaps</p>
              {topSearches.data?.zero_result_gaps.length ? (
                <ul className="space-y-1">
                  {topSearches.data.zero_result_gaps.slice(0, 5).map((q) => (
                    <li
                      key={q.query}
                      className="flex justify-between rounded bg-amber-950/20 px-2 py-1 font-mono"
                    >
                      <span className="truncate text-amber-200">{q.query}</span>
                      <span className="text-amber-400">{q.search_count}x</span>
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="text-[11px] text-slate-500">No demand gaps detected.</p>
              )}
            </div>
          </div>
        </section>
      </div>

      {/* Batch 19: Fulfillment SLA & Webhook Delivery Health */}
      <div className="grid gap-6 lg:grid-cols-2">
        {fulfillmentSla.data && (
          <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 text-xs space-y-1.5">
            <h3 className="text-sm font-semibold text-slate-100">
              Seller Fulfillment SLA Performance
            </h3>
            <p className="font-mono text-emerald-300">
              On-Time (&le;24h): {fulfillmentSla.data.on_time_24h_pct}% · Avg Ship Time:{' '}
              {fulfillmentSla.data.avg_hours_to_ship}h
            </p>
            <p className="text-slate-400">
              Shipped: {fulfillmentSla.data.shipped_orders} · Pending Shipment:{' '}
              {fulfillmentSla.data.pending_shipment_orders}
            </p>
          </section>
        )}
        {webhookHealth.data && (
          <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 text-xs space-y-1.5">
            <h3 className="text-sm font-semibold text-slate-100">
              Outbound Webhook Delivery Health
            </h3>
            <p className="font-mono text-sky-300">
              Success Rate: {webhookHealth.data.success_rate_pct}% · Avg Latency:{' '}
              {webhookHealth.data.avg_latency_ms}ms
            </p>
            <p className="text-slate-400">
              Active: {webhookHealth.data.active_webhooks} · Auto-Disabled:{' '}
              {webhookHealth.data.disabled_webhooks} · Deliveries:{' '}
              {webhookHealth.data.total_deliveries}
            </p>
          </section>
        )}
      </div>
      {/* Batch 20: Platform Executive Summary */}
      {execSummary.data && (
        <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 text-xs">
          <h3 className="mb-2 text-sm font-semibold text-slate-100">
            Platform Executive Summary (30d)
          </h3>
          <div className="flex flex-wrap gap-4 font-mono text-slate-300">
            <span>Users: {execSummary.data.total_users}</span>
            <span>Shops: {execSummary.data.active_shops}</span>
            <span>Products: {execSummary.data.active_products}</span>
            <span className="text-emerald-400">
              30d GMV: {(execSummary.data.gmv_30d_cents / 100).toLocaleString()} THB
            </span>
            <span className="text-amber-300">
              Open Ops: {execSummary.data.open_disputes} disputes · {execSummary.data.open_tickets}{' '}
              tickets · {execSummary.data.open_reports} reports
            </span>
            {abandonedCarts.data && (
              <span className="text-sky-300">
                Abandoned Carts: {abandonedCarts.data.abandoned_carts_count} (
                {(abandonedCarts.data.potential_revenue_cents / 100).toLocaleString()} THB
                recoverable)
              </span>
            )}
          </div>
          {taxSummary.data && taxSummary.data.length > 0 && (
            <div className="mt-3 flex flex-wrap gap-2 border-t border-slate-800 pt-2 font-mono text-[11px] text-slate-400">
              {taxSummary.data.slice(0, 3).map((m) => (
                <span key={m.month} className="rounded bg-slate-950/60 px-2 py-1">
                  {m.month}: Gross {(m.gross_cents / 100).toLocaleString()} · VAT{' '}
                  {(m.vat_7pct_cents / 100).toLocaleString()} · Net{' '}
                  {(m.net_payout_cents / 100).toLocaleString()} THB
                </span>
              ))}
            </div>
          )}
          {couponRoi.data && couponRoi.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-2 font-mono text-[11px] text-emerald-300">
              {couponRoi.data.slice(0, 4).map((c) => (
                <span key={c.coupon_code} className="rounded bg-emerald-950/30 px-2 py-1">
                  {c.coupon_code}: {c.redemptions}x · {c.roi_multiple}x ROI
                </span>
              ))}
            </div>
          )}
          {hourlyHeatmap.data && hourlyHeatmap.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-sky-300">
              {hourlyHeatmap.data.slice(0, 8).map((h) => (
                <span key={h.hour_of_day} className="rounded bg-sky-950/40 px-2 py-0.5">
                  {String(h.hour_of_day).padStart(2, '0')}:00 ({h.order_count} ord)
                </span>
              ))}
            </div>
          )}
          {userGrowth.data && userGrowth.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-violet-300">
              {userGrowth.data.slice(0, 4).map((g) => (
                <span key={g.month} className="rounded bg-violet-950/40 px-2 py-0.5">
                  {g.month}: +{g.total_new} users ({g.new_buyers}B/{g.new_sellers}S)
                </span>
              ))}
            </div>
          )}
          {ratingDist.data && ratingDist.data.total_reviews > 0 && (
            <div className="mt-2 flex flex-wrap items-center gap-1.5 font-mono text-[10px] text-amber-300">
              <span>
                Reviews: {ratingDist.data.average_rating}★ ({ratingDist.data.total_reviews})
              </span>
              {ratingDist.data.buckets.map((b) => (
                <span key={b.stars} className="rounded bg-amber-950/40 px-2 py-0.5">
                  {b.stars}★: {b.count}
                </span>
              ))}
            </div>
          )}
          {todoSummary.data && (
            <div className="mt-2 flex flex-wrap gap-2 border-t border-slate-800 pt-2 font-mono text-[11px] text-amber-200">
              <span>To-Ship: {todoSummary.data.to_ship_orders}</span>
              <span>Returns: {todoSummary.data.open_returns}</span>
              <span>Q&amp;A: {todoSummary.data.unanswered_questions}</span>
              <span>Low Stock: {todoSummary.data.low_stock_products}</span>
              <span>RFQ: {todoSummary.data.pending_rfq_quotes}</span>
            </div>
          )}
          {categoryPerf.data && categoryPerf.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-emerald-300">
              {categoryPerf.data.slice(0, 5).map((c) => (
                <span key={c.category_name} className="rounded bg-emerald-950/30 px-2 py-0.5">
                  {c.category_name}: {(c.gmv_cents / 100).toLocaleString()} THB ({c.units_sold} sold)
                </span>
              ))}
            </div>
          )}
          {paymentMix.data && (
            <p className="mt-2 font-mono text-[11px] text-sky-300">
              Payment Mix: {paymentMix.data.paid_checkouts}/{paymentMix.data.total_checkouts} paid ·
              Wallet-assisted: {paymentMix.data.wallet_assisted_checkouts} · Coupon-assisted:{' '}
              {paymentMix.data.coupon_assisted_checkouts}
            </p>
          )}
          {deadStock.data && deadStock.data.length > 0 && (
            <p className="mt-1 font-mono text-[11px] text-rose-300">
              Dead Stock (30d 0-sales): {deadStock.data.length} SKUs · Tied-up:{' '}
              {(
                deadStock.data.reduce((s, d) => s + d.tied_up_value_cents, 0) / 100
              ).toLocaleString()}{' '}
              THB
            </p>
          )}
          {lowStock.data && lowStock.data.length > 0 && (
            <div className="mt-2 space-y-1 border-t border-slate-800 pt-2">
              <p className="font-mono text-[11px] font-semibold text-amber-300">
                Low-Stock Reorder Alerts ({lowStock.data.length} SKUs ≤ threshold)
              </p>
              <div className="flex flex-wrap gap-1.5">
                {lowStock.data.slice(0, 5).map((item) => (
                  <span
                    key={item.product_id}
                    className="inline-flex items-center gap-1.5 rounded bg-amber-950/30 px-2 py-0.5 font-mono text-[10px] text-amber-200"
                  >
                    {item.title} ({item.stock}/{item.min_stock_threshold})
                    <button
                      type="button"
                      onClick={() =>
                        updateLowStockThreshold.mutate({
                          id: item.product_id,
                          threshold: item.min_stock_threshold + 5,
                        })
                      }
                      className="rounded bg-amber-500/20 px-1 text-[9px] text-amber-300 hover:bg-amber-500/30"
                    >
                      +5 th
                    </button>
                  </span>
                ))}
              </div>
            </div>
          )}
          {conversionFunnel.data && (
            <p className="mt-2 font-mono text-[11px] text-emerald-300">
              30d Funnel: {conversionFunnel.data.product_views_30d} views →{' '}
              {conversionFunnel.data.active_cart_adds} carts ({conversionFunnel.data.view_to_cart_pct}
              %) → {conversionFunnel.data.paid_orders_30d} paid ({conversionFunnel.data.view_to_order_pct}
              %)
            </p>
          )}
          {reservedStock.data && reservedStock.data.length > 0 && (
            <p className="mt-1 font-mono text-[11px] text-sky-300">
              Reserved Stock (pending payment):{' '}
              {reservedStock.data.reduce((s, r) => s + r.reserved_stock, 0)} units across{' '}
              {reservedStock.data.length} SKUs
            </p>
          )}
          {shopQuality.data && shopQuality.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-emerald-300">
              {shopQuality.data.slice(0, 4).map((q) => (
                <span key={q.shop_id} className="rounded bg-emerald-950/30 px-2 py-0.5">
                  {q.shop_name}: Fulfill {q.fulfillment_rate_pct}% · Cancel {q.cancel_rate_pct}% ·
                  Ret {q.return_rate_pct}%
                </span>
              ))}
            </div>
          )}
          {archivedProducts.data && archivedProducts.data.length > 0 && (
            <div className="mt-2 flex flex-wrap items-center gap-1.5 font-mono text-[10px] text-slate-300">
              <span>Archived ({archivedProducts.data.length}):</span>
              {archivedProducts.data.slice(0, 4).map((p) => (
                <span
                  key={p.id}
                  className="inline-flex items-center gap-1 rounded bg-slate-800 px-2 py-0.5"
                >
                  {p.title}
                  <button
                    type="button"
                    onClick={() => restoreArchivedProduct.mutate(p.id)}
                    className="rounded bg-emerald-500/20 px-1 text-[9px] text-emerald-300 hover:bg-emerald-500/30"
                  >
                    Restore
                  </button>
                </span>
              ))}
            </div>
          )}
          {deliveryRating.data && (
            <p className="mt-1 font-mono text-[11px] text-amber-300">
              Courier Delivery Rating: {deliveryRating.data.average_rating}★ (
              {deliveryRating.data.total_feedback} ratings · {deliveryRating.data.five_star_pct}%
              5★)
            </p>
          )}
          {geoSales.data && geoSales.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-sky-300">
              {geoSales.data.slice(0, 5).map((g) => (
                <span key={g.city} className="rounded bg-sky-950/30 px-2 py-0.5">
                  {g.city}: {(g.gmv_cents / 100).toLocaleString()} THB ({g.order_count} ord)
                </span>
              ))}
            </div>
          )}
          {wishlistDemand.data && wishlistDemand.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-pink-300">
              {wishlistDemand.data.slice(0, 5).map((w) => (
                <span key={w.product_id} className="rounded bg-pink-950/30 px-2 py-0.5">
                  ♥ {w.title}: {w.wishlist_count} saved (stock {w.stock})
                </span>
              ))}
            </div>
          )}
          {stockoutRisk.data && stockoutRisk.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-rose-300">
              {stockoutRisk.data.slice(0, 4).map((r) => (
                <span key={r.category_id} className="rounded bg-rose-950/30 px-2 py-0.5">
                  {r.category_name}: {r.out_of_stock_count} OOS ({r.out_of_stock_pct}%) ·{' '}
                  {r.low_stock_count} low
                </span>
              ))}
            </div>
          )}
          {revenueSplit.data && (
            <p className="mt-1 font-mono text-[11px] text-emerald-300">
              30d Split: {revenueSplit.data.new_buyer_orders_30d} new ·{' '}
              {revenueSplit.data.returning_buyer_orders_30d} returning (
              {revenueSplit.data.returning_revenue_pct}% returning GMV)
            </p>
          )}
          {orderStatusFunnel.data && orderStatusFunnel.data.length > 0 && (
            <div className="mt-1 flex flex-wrap gap-1.5 font-mono text-[10px] text-slate-300">
              {orderStatusFunnel.data.map((s) => (
                <span key={s.status} className="rounded bg-slate-800 px-2 py-0.5 uppercase">
                  {s.status}: {s.order_count}
                </span>
              ))}
            </div>
          )}
          {activeTargetProductId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Care Guide:</span>
              <input
                value={careDraft}
                onChange={(e) => setCareDraft(e.target.value)}
                placeholder="Washing / usage instructions..."
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={!careDraft.trim() || saveCareGuide.isPending}
                onClick={() => saveCareGuide.mutate()}
                className="rounded bg-sky-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Care
              </button>
            </div>
          )}
          {activeShopId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Same-Day Cutoff (0-23h):</span>
              <input
                type="number"
                min={0}
                max={23}
                value={cutoffHour}
                onChange={(e) => setCutoffHour(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px]"
              />
              <button
                type="button"
                disabled={saveShippingSla.isPending}
                onClick={() => saveShippingSla.mutate()}
                className="rounded bg-amber-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950"
              >
                Save SLA
              </button>
            </div>
          )}
          {dayOfWeekSales.data && dayOfWeekSales.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-indigo-300">
              {dayOfWeekSales.data.map((d) => (
                <span key={d.day_of_week} className="rounded bg-indigo-950/30 px-2 py-0.5">
                  {['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'][d.day_of_week] ?? d.day_of_week}
                  : {d.order_count} ord
                </span>
              ))}
            </div>
          )}
          {topShopsGmv.data && topShopsGmv.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-emerald-300">
              {topShopsGmv.data.slice(0, 4).map((s, i) => (
                <span key={s.shop_id} className="rounded bg-emerald-950/30 px-2 py-0.5">
                  #{i + 1} {s.shop_name}: {(s.gmv_30d_cents / 100).toLocaleString()} THB
                </span>
              ))}
            </div>
          )}
          {activeTargetProductId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Restock ETA:</span>
              <input
                type="date"
                value={restockEtaDate}
                onChange={(e) => setRestockEtaDate(e.target.value)}
                className="rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={!restockEtaDate || saveRestockEta.isPending}
                onClick={() => saveRestockEta.mutate()}
                className="rounded bg-sky-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Set ETA
              </button>
            </div>
          )}
          {productHealth.data && productHealth.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-amber-300">
              <span>Lowest Listing Quality:</span>
              {productHealth.data.slice(0, 4).map((h) => (
                <span key={h.product_id} className="rounded bg-amber-950/30 px-2 py-0.5">
                  {h.title}: {h.quality_score}/100
                </span>
              ))}
            </div>
          )}
          {activeTargetProductId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <input
                value={highlightDraft}
                onChange={(e) => setHighlightDraft(e.target.value)}
                placeholder="Highlights (separate with | )..."
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={!highlightDraft.trim() || saveHighlights.isPending}
                onClick={() => saveHighlights.mutate()}
                className="rounded bg-emerald-500 px-2 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Highlights
              </button>
              <input
                value={brandDraft}
                onChange={(e) => setBrandDraft(e.target.value)}
                placeholder="Brand"
                className="w-24 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                type="number"
                min={0}
                max={120}
                value={warrantyMonthsDraft}
                onChange={(e) => setWarrantyMonthsDraft(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px]"
              />
              <button
                type="button"
                disabled={!brandDraft.trim() || saveCompliance.isPending}
                onClick={() => saveCompliance.mutate()}
                className="rounded bg-sky-500 px-2 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Brand
              </button>
              <input
                type="number"
                min={1}
                max={1000}
                value={maxQtyDraft}
                onChange={(e) => setMaxQtyDraft(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px]"
              />
              <button
                type="button"
                disabled={saveOrderLimit.isPending}
                onClick={() => saveOrderLimit.mutate()}
                className="rounded bg-amber-500 px-2 py-1 text-[11px] font-semibold text-slate-950"
              >
                Max Qty
              </button>
              <button
                type="button"
                disabled={duplicateSku.isPending}
                onClick={() => duplicateSku.mutate()}
                className="rounded bg-indigo-500 px-2 py-1 text-[11px] font-semibold text-white disabled:opacity-40"
              >
                Duplicate SKU
              </button>
            </div>
          )}
          {catalogCoverage.data && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-sky-300">
              <span>Catalog Coverage ({catalogCoverage.data.total_active_products} SKUs):</span>
              <span className="rounded bg-sky-950/40 px-2 py-0.5">
                Brand {catalogCoverage.data.brand_pct}%
              </span>
              <span className="rounded bg-sky-950/40 px-2 py-0.5">
                Warranty {catalogCoverage.data.warranty_pct}%
              </span>
              <span className="rounded bg-sky-950/40 px-2 py-0.5">
                Dimensions {catalogCoverage.data.dimensions_pct}%
              </span>
              <span className="rounded bg-sky-950/40 px-2 py-0.5">
                Highlights {catalogCoverage.data.highlights_pct}%
              </span>
              <span className="rounded bg-sky-950/40 px-2 py-0.5">
                Accessories {catalogCoverage.data.accessories_pct}%
              </span>
            </div>
          )}
          {activeTargetProductId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Dimensions (g / L×W×H cm):</span>
              <input
                type="number"
                min={0}
                value={weightGramsDraft}
                onChange={(e) => setWeightGramsDraft(e.target.value)}
                className="w-20 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px]"
                placeholder="g"
              />
              <input
                type="number"
                min={0}
                step="0.5"
                value={lengthCmDraft}
                onChange={(e) => setLengthCmDraft(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px]"
                placeholder="L"
              />
              <input
                type="number"
                min={0}
                step="0.5"
                value={widthCmDraft}
                onChange={(e) => setWidthCmDraft(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px]"
                placeholder="W"
              />
              <input
                type="number"
                min={0}
                step="0.5"
                value={heightCmDraft}
                onChange={(e) => setHeightCmDraft(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px]"
                placeholder="H"
              />
              <button
                type="button"
                disabled={saveDimensions.isPending}
                onClick={() => saveDimensions.mutate()}
                className="rounded bg-emerald-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Dimensions
              </button>
            </div>
          )}
          {cancelReasons.data && cancelReasons.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-rose-300">
              <span>30d Cancellations:</span>
              {cancelReasons.data.slice(0, 4).map((c) => (
                <span key={c.reason_code} className="rounded bg-rose-950/40 px-2 py-0.5">
                  {c.reason_code}: {c.order_count} ({(c.cancelled_gmv_cents / 100).toLocaleString()} THB)
                </span>
              ))}
            </div>
          )}
          {activeTargetProductId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Fulfillment Care:</span>
              <label className="flex items-center gap-1 text-[11px] text-amber-300">
                <input
                  type="checkbox"
                  checked={isFragileDraft}
                  onChange={(e) => setIsFragileDraft(e.target.checked)}
                />
                Fragile
              </label>
              <label className="flex items-center gap-1 text-[11px] text-sky-300">
                <input
                  type="checkbox"
                  checked={coldChainDraft}
                  onChange={(e) => setColdChainDraft(e.target.checked)}
                />
                Cold-Chain
              </label>
              <input
                value={handlingNoteDraft}
                onChange={(e) => setHandlingNoteDraft(e.target.value)}
                placeholder="Handling note..."
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={saveShippingAttrs.isPending}
                onClick={() => saveShippingAttrs.mutate()}
                className="rounded bg-amber-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950"
              >
                Save Care
              </button>
            </div>
          )}
          {activeShopId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Add Pickup Point:</span>
              <input
                value={pickupBranch}
                onChange={(e) => setPickupBranch(e.target.value)}
                placeholder="Branch name"
                className="w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                value={pickupAddr}
                onChange={(e) => setPickupAddr(e.target.value)}
                placeholder="Branch address..."
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                value={pickupPhone}
                onChange={(e) => setPickupPhone(e.target.value)}
                placeholder="Phone"
                className="w-24 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px]"
              />
              <button
                type="button"
                disabled={!pickupBranch.trim() || !pickupAddr.trim() || addPickupPoint.isPending}
                onClick={() => addPickupPoint.mutate()}
                className="rounded bg-sky-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Add Branch
              </button>
            </div>
          )}
          {reorderPlan.data && reorderPlan.data.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px] text-amber-300">
              <span>Reorder Plan (30d):</span>
              {reorderPlan.data
                .filter((r) => r.suggested_reorder_qty > 0)
                .slice(0, 4)
                .map((r) => (
                  <span key={r.product_id} className="rounded bg-amber-950/40 px-2 py-0.5">
                    [{r.urgency}] {r.title}: +{r.suggested_reorder_qty}
                  </span>
                ))}
            </div>
          )}
          {activeTargetProductId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Cert &amp; Manual:</span>
              <input
                value={certCodeDraft}
                onChange={(e) => setCertCodeDraft(e.target.value)}
                placeholder="Cert (e.g. TISI-1985)"
                className="w-32 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                value={certIssuerDraft}
                onChange={(e) => setCertIssuerDraft(e.target.value)}
                placeholder="Issuer"
                className="w-20 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={!certCodeDraft.trim() || saveCerts.isPending}
                onClick={() => saveCerts.mutate()}
                className="rounded bg-emerald-500 px-2 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Cert
              </button>
              <input
                value={docTitleDraft}
                onChange={(e) => setDocTitleDraft(e.target.value)}
                placeholder="Manual title"
                className="w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                value={docUrlDraft}
                onChange={(e) => setDocUrlDraft(e.target.value)}
                placeholder="https://...pdf"
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={!docTitleDraft.trim() || !docUrlDraft.trim() || addProductDoc.isPending}
                onClick={() => addProductDoc.mutate()}
                className="rounded bg-sky-500 px-2 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Attach PDF
              </button>
            </div>
          )}
          {activeShopId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">RMA Return Warehouse:</span>
              <input
                value={returnAddr}
                onChange={(e) => setReturnAddr(e.target.value)}
                placeholder="Return warehouse address..."
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                value={returnPhone}
                onChange={(e) => setReturnPhone(e.target.value)}
                placeholder="Phone"
                className="w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px]"
              />
              <button
                type="button"
                disabled={!returnAddr.trim() || saveReturnAddress.isPending}
                onClick={() => saveReturnAddress.mutate()}
                className="rounded bg-emerald-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Save RMA Addr
              </button>
            </div>
          )}
          {activeShopId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Brand Profile:</span>
              <input
                value={brandTagline}
                onChange={(e) => setBrandTagline(e.target.value)}
                placeholder="Shop tagline..."
                className="rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                value={brandLineOa}
                onChange={(e) => setBrandLineOa(e.target.value)}
                placeholder="@lineoa"
                className="w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px]"
              />
              <button
                type="button"
                disabled={(!brandTagline.trim() && !brandLineOa.trim()) || saveBrandProfile.isPending}
                onClick={() => saveBrandProfile.mutate()}
                className="rounded bg-emerald-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Brand
              </button>
            </div>
          )}
          {activeShopId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Pin Announcement:</span>
              <input
                value={annTitle}
                onChange={(e) => setAnnTitle(e.target.value)}
                placeholder="Announcement title..."
                className="rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                value={annBody}
                onChange={(e) => setAnnBody(e.target.value)}
                placeholder="Details..."
                className="rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={annTitle.trim().length < 3 || annBody.trim().length < 3 || postAnnouncement.isPending}
                onClick={() => postAnnouncement.mutate()}
                className="rounded bg-pink-500 px-2.5 py-1 text-[11px] font-semibold text-white disabled:opacity-40"
              >
                Post
              </button>
            </div>
          )}
          {activeTargetProductId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Product SEO:</span>
              <input
                value={seoTitle}
                onChange={(e) => setSeoTitle(e.target.value)}
                placeholder="SEO title..."
                className="rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                value={seoDesc}
                onChange={(e) => setSeoDesc(e.target.value)}
                placeholder="Meta description..."
                className="rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={!seoTitle.trim() || saveProductSeo.isPending}
                onClick={() => saveProductSeo.mutate()}
                className="rounded bg-indigo-500 px-2.5 py-1 text-[11px] font-semibold text-white disabled:opacity-40"
              >
                Save SEO
              </button>
            </div>
          )}
          {activeShopId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Add Shop FAQ:</span>
              <input
                value={faqQ}
                onChange={(e) => setFaqQ(e.target.value)}
                placeholder="FAQ question..."
                className="rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                value={faqA}
                onChange={(e) => setFaqA(e.target.value)}
                placeholder="Answer..."
                className="rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={faqQ.trim().length < 4 || faqA.trim().length < 2 || createShopFaq.isPending}
                onClick={() => createShopFaq.mutate()}
                className="rounded bg-sky-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Save FAQ
              </button>
            </div>
          )}
          {activeShopId && (
            <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-[11px] text-slate-400">Add Shop Holiday:</span>
              <input
                type="date"
                value={holidayDate}
                onChange={(e) => setHolidayDate(e.target.value)}
                className="rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <input
                value={holidayLabel}
                onChange={(e) => setHolidayLabel(e.target.value)}
                placeholder="Holiday label (e.g. Songkran)"
                className="rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px]"
              />
              <button
                type="button"
                disabled={!holidayDate || holidayLabel.trim().length < 2 || createHoliday.isPending}
                onClick={() => createHoliday.mutate()}
                className="rounded bg-emerald-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Holiday
              </button>
            </div>
          )}
        </section>
      )}
    </div>
  )
}
