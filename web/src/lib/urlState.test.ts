import { describe, expect, it } from 'vitest'

import { buildUrlSearch, parseUrlState } from './urlState'

describe('urlState', () => {
  it('returns defaults for empty or invalid query strings', () => {
    expect(parseUrlState('')).toEqual({
      tab: 'catalog',
      productId: null,
      shopSlug: null,
      q: '',
      page: 1,
    })
    expect(parseUrlState('?tab=unknown&page=-5')).toEqual({
      tab: 'catalog',
      productId: null,
      shopSlug: null,
      q: '',
      page: 1,
    })
  })

  it('parses valid deep-link parameters', () => {
    expect(
      parseUrlState('?tab=orders&product=abc-123&shop=bangkok-tech&q=keyboard&page=3'),
    ).toEqual({
      tab: 'orders',
      productId: 'abc-123',
      shopSlug: 'bangkok-tech',
      q: 'keyboard',
      page: 3,
    })
  })

  it('builds clean query strings and strips default values', () => {
    const s1 = buildUrlSearch('', {
      tab: 'seller',
      productId: 'p-1',
      q: 'coffee',
      page: 2,
    })
    expect(s1).toBe('?tab=seller&product=p-1&q=coffee&page=2')

    const s2 = buildUrlSearch(s1, {
      tab: 'catalog',
      productId: null,
      q: '   ',
      page: 1,
    })
    expect(s2).toBe('')
  })
})
