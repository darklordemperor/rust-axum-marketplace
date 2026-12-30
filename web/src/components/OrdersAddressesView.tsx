import { AccountSecurityPanel } from '../features/orders/AccountSecurityPanel'
import { BuyerPersonalBooksPanel } from '../features/orders/BuyerPersonalBooksPanel'
import { OrderHistoryPanel } from '../features/orders/OrderHistoryPanel'
import { ShippingAddressesPanel } from '../features/orders/ShippingAddressesPanel'

interface Props {
  token: string | null
}

export function OrdersAddressesView({ token }: Props) {
  if (!token) {
    return (
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-6 text-sm text-slate-400">
        Please sign in to view your orders, shipping addresses, and personal shopping books.
      </div>
    )
  }

  return (
    <div className="grid gap-6 lg:grid-cols-3">
      <div className="space-y-4 lg:col-span-2">
        <OrderHistoryPanel token={token} />
      </div>
      <div className="space-y-4">
        <ShippingAddressesPanel token={token} />
        <BuyerPersonalBooksPanel token={token} />
        <AccountSecurityPanel token={token} />
      </div>
    </div>
  )
}
