import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'

import { CommandPalette } from './CommandPalette'

describe('CommandPalette', () => {
  const renderPalette = (overrides?: Partial<React.ComponentProps<typeof CommandPalette>>) => {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const props: React.ComponentProps<typeof CommandPalette> = {
      open: true,
      onClose: vi.fn(),
      locale: 'en',
      currency: 'THB',
      onToggleLocale: vi.fn(),
      onSelectCurrency: vi.fn(),
      onNavigateTab: vi.fn(),
      onOpenProduct: vi.fn(),
      ...overrides,
    }
    render(
      <QueryClientProvider client={qc}>
        <CommandPalette {...props} />
      </QueryClientProvider>,
    )
    return props
  }

  it('filters navigation tabs and navigates on click', () => {
    const props = renderPalette()
    const input = screen.getByPlaceholderText(/Search products, jump to tabs/i)
    fireEvent.change(input, { target: { value: 'Seller' } })
    const btn = screen.getByText('Seller Console')
    fireEvent.click(btn)
    expect(props.onNavigateTab).toHaveBeenCalledWith('seller')
    expect(props.onClose).toHaveBeenCalled()
  })

  it('toggles locale, selects currency, and closes on Escape', () => {
    const props = renderPalette()
    fireEvent.click(screen.getByText(/Switch Language/i))
    expect(props.onToggleLocale).toHaveBeenCalledTimes(1)

    fireEvent.click(screen.getByRole('button', { name: 'USD' }))
    expect(props.onSelectCurrency).toHaveBeenCalledWith('USD')

    fireEvent.keyDown(window, { key: 'Escape' })
    expect(props.onClose).toHaveBeenCalled()
  })
})
