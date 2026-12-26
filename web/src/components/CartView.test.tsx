import '@testing-library/jest-dom/vitest'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'

import { CartView } from './CartView'

function renderWithQuery(ui: React.ReactElement) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(<QueryClientProvider client={qc}>{ui}</QueryClientProvider>)
}

describe('CartView', () => {
  it('renders empty state when cart has no items', () => {
    renderWithQuery(
      <CartView
        token={null}
        items={[]}
        onUpdateQty={vi.fn()}
        onClear={vi.fn()}
      />,
    )
    expect(screen.getByText(/Your cart is empty/i)).toBeInTheDocument()
  })

  it('calculates multi-shop count and subtotal correctly', () => {
    renderWithQuery(
      <CartView
        token="demo-token"
        items={[
          {
            quantity: 2,
            product: {
              id: 'p1',
              shop_id: 's1',
              category_id: null,
              title: 'Mechanical Keyboard',
              slug: 'kb',
              description: '',
              image_url: null,
              price_cents: 100_000,
              currency: 'THB',
              stock: 5,
              is_active: true,
              created_at: new Date().toISOString(),
            },
          },
          {
            quantity: 1,
            product: {
              id: 'p2',
              shop_id: 's2',
              category_id: null,
              title: 'Arabica Coffee',
              slug: 'coffee',
              description: '',
              image_url: null,
              price_cents: 50_000,
              currency: 'THB',
              stock: 10,
              is_active: true,
              created_at: new Date().toISOString(),
            },
          },
        ]}
        onUpdateQty={vi.fn()}
        onClear={vi.fn()}
      />,
    )

    expect(screen.getByText('Mechanical Keyboard')).toBeInTheDocument()
    expect(screen.getByText('Arabica Coffee')).toBeInTheDocument()
    expect(screen.getByText('2,500 THB')).toBeInTheDocument()
    expect(screen.getByText(/Apply Wallet Credits/i)).toBeInTheDocument()
  })
})
