import { NotificationInboxPanel } from '../features/infra/NotificationInboxPanel'
import { OutboxStreamPanel } from '../features/infra/OutboxStreamPanel'
import { SreDbHealthPanel } from '../features/infra/SreDbHealthPanel'
import type { HealthResponse } from '../lib/api'

interface Props {
  token: string | null
  isSellerOrAdmin: boolean
  health?: HealthResponse
}

export function InfraNotificationsView({ token, isSellerOrAdmin, health }: Props) {
  return (
    <div className="space-y-6">
      <SreDbHealthPanel token={token} isSellerOrAdmin={isSellerOrAdmin} health={health} />
      <div className="grid gap-6 lg:grid-cols-2">
        <NotificationInboxPanel token={token} />
        <OutboxStreamPanel token={token} isSellerOrAdmin={isSellerOrAdmin} />
      </div>
    </div>
  )
}
