/**
 * Central TanStack Query Key Factory.
 *
 * Keep every React Query key defined here so cache invalidation stays
 * typo-proof, discoverable, and consistent across feature modules.
 */
export const queryKeys = {
  catalog: {
    all: ['products'] as const,
    facets: ['product-facets'] as const,
    brands: ['brands'] as const,
    popularTags: ['popular-tags'] as const,
  },
  product: {
    detail: (productId: string) => ['product', productId] as const,
    variants: (productId: string) => ['variants', productId] as const,
    images: (productId: string) => ['product-images', productId] as const,
    reviews: (productId: string) => ['reviews', productId] as const,
    reviewPhotos: (productId: string) => ['product-review-photos', productId] as const,
    questions: (productId: string) => ['product-questions', productId] as const,
    related: (productId: string) => ['related-products', productId] as const,
    priceTiers: (productId: string) => ['product-price-tiers', productId] as const,
    priceHistory: (productId: string) => ['product-price-history', productId] as const,
    specs: (productId: string) => ['product-specs', productId] as const,
    sizeGuide: (productId: string) => ['product-size-guide', productId] as const,
    careGuide: (productId: string) => ['product-care-guide', productId] as const,
    restockEta: (productId: string) => ['product-restock-eta', productId] as const,
    restockStatus: (productId: string, token: string | null) =>
      ['restock-status', productId, token] as const,
    buyerNote: (productId: string, token: string | null) =>
      ['product-buyer-note', productId, token] as const,
    highlights: (productId: string) => ['product-highlights', productId] as const,
    boxContents: (productId: string) => ['product-box-contents', productId] as const,
    compliance: (productId: string) => ['product-compliance', productId] as const,
    dimensions: (productId: string) => ['product-dimensions', productId] as const,
    accessories: (productId: string) => ['product-accessories', productId] as const,
    shippingAttrs: (productId: string) => ['product-shipping-attrs', productId] as const,
    safetyNotice: (productId: string) => ['product-safety-notice', productId] as const,
    certifications: (productId: string) => ['product-certifications', productId] as const,
    documents: (productId: string) => ['product-documents', productId] as const,
  },
  seller: {
    analytics: (token: string) => ['seller-analytics', token] as const,
    breakdown: (token: string, days: number) =>
      ['seller-analytics-breakdown', token, days] as const,
    myShops: (token: string) => ['my-shops', token] as const,
    orders: (token: string) => ['seller-orders', token] as const,
    returns: (token: string) => ['seller-returns', token] as const,
    reviews: (token: string) => ['seller-reviews', token] as const,
    questions: (token: string) => ['seller-questions', token] as const,
    coupons: (token: string) => ['seller-coupons', token] as const,
    productsPicker: ['seller-products-picker'] as const,
    inventoryAlerts: (token: string) => ['seller-inventory-alerts', token] as const,
    webhooks: (token: string) => ['seller-webhooks', token] as const,
    apiKeys: (token: string) => ['seller-api-keys', token] as const,
    topBuyers: (token: string) => ['seller-top-buyers', token] as const,
    velocity: (token: string) => ['seller-product-velocity', token] as const,
    productHealth: (token: string) => ['seller-product-health', token] as const,
    catalogCoverage: (token: string) => ['seller-catalog-coverage', token] as const,
    cancelReasons: (token: string) => ['seller-cancel-reasons', token] as const,
    reorderPlan: (token: string) => ['seller-reorder-plan', token] as const,
    dayOfWeekSales: (token: string) => ['seller-dow-sales', token] as const,
  },
  orders: {
    mine: (token: string) => ['my-orders', token] as const,
    returns: (token: string) => ['my-returns', token] as const,
    buyAgain: (token: string) => ['buy-again', token] as const,
    summaryStats: (token: string) => ['buyer-summary-stats', token] as const,
  },
  account: {
    addresses: (token: string) => ['my-addresses', token] as const,
    sessions: (token: string) => ['auth-sessions', token] as const,
    referrals: (token: string) => ['my-referrals', token] as const,
    collections: (token: string | null) => ['buyer-collections', token] as const,
    giftRecipients: (token: string) => ['buyer-gift-recipients', token] as const,
    spacePresets: (token: string) => ['buyer-space-presets', token] as const,
  },
  infra: {
    health: ['health'] as const,
    metrics: ['metrics'] as const,
    notifications: (token: string | null) => ['notifications', token] as const,
    outbox: (token: string | null) => ['outbox', token] as const,
    healthDigest: (token: string | null) => ['admin-health-digest', token] as const,
    migHistory: (token: string | null) => ['admin-db-mig-history', token] as const,
    roleDist: (token: string | null) => ['admin-role-dist', token] as const,
    autovacuumPressure: (token: string | null) =>
      ['admin-db-autovacuum-pressure', token] as const,
    seqScanAudit: (token: string | null) => ['admin-db-seq-scan-audit', token] as const,
  },
} as const
