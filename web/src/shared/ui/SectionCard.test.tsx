import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { EmptyState, SectionCard, StatBadge } from './index'

describe('shared/ui primitives', () => {
  it('renders SectionCard with title, action, and children', () => {
    render(
      <SectionCard title="Catalog Health" action={<button type="button">Refresh</button>}>
        <StatBadge tone="emerald">Brand 100%</StatBadge>
        <EmptyState message="All items verified" />
      </SectionCard>,
    )

    expect(screen.getByText('Catalog Health')).toBeTruthy()
    expect(screen.getByText('Refresh')).toBeTruthy()
    expect(screen.getByText('Brand 100%')).toBeTruthy()
    expect(screen.getByText('All items verified')).toBeTruthy()
  })
})
