import { describe, expect, it } from 'vitest'

import { queryKeys } from './queryKeys'

describe('queryKeys factory', () => {
  it('builds stable domain keys for product and seller scopes', () => {
    expect(queryKeys.product.reviews('p-1')).toEqual(['reviews', 'p-1'])
    expect(queryKeys.product.certifications('p-1')).toEqual(['product-certifications', 'p-1'])
    expect(queryKeys.seller.breakdown('tok', 30)).toEqual(['seller-analytics-breakdown', 'tok', 30])
    expect(queryKeys.seller.reorderPlan('tok')).toEqual(['seller-reorder-plan', 'tok'])
  })

  it('builds distinct account and infra keys', () => {
    expect(queryKeys.account.giftRecipients('tok')).toEqual(['buyer-gift-recipients', 'tok'])
    expect(queryKeys.account.spacePresets('tok')).toEqual(['buyer-space-presets', 'tok'])
    expect(queryKeys.infra.autovacuumPressure('tok')).toEqual([
      'admin-db-autovacuum-pressure',
      'tok',
    ])
    expect(queryKeys.infra.seqScanAudit('tok')).toEqual(['admin-db-seq-scan-audit', 'tok'])
  })
})
