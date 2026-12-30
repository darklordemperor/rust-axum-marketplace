import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Store, Tag } from 'lucide-react'
import { type FormEvent, useState } from 'react'

import { type ShopDto, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { SectionCard } from '../../shared/ui'

interface Props {
  token: string
  shops: ShopDto[]
}

export function SellerShopOpsPanel({ token, shops }: Props) {
  const queryClient = useQueryClient()
  const activeShopId = shops[0]?.id ?? ''

  const [shopName, setShopName] = useState('')
  const [shopSlug, setShopSlug] = useState('')
  const [shopDesc, setShopDesc] = useState('')
  const [couponCode, setCouponCode] = useState('')
  const [couponPercent, setCouponPercent] = useState('15')
  const [pickupBranch, setPickupBranch] = useState('')
  const [pickupAddr, setPickupAddr] = useState('')
  const [pickupPhone, setPickupPhone] = useState('')
  const [returnAddr, setReturnAddr] = useState('')
  const [returnPhone, setReturnPhone] = useState('')
  const [cutoffHour, setCutoffHour] = useState('14')

  const createShop = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/shops', {
        method: 'POST',
        token,
        body: JSON.stringify({
          name: shopName.trim(),
          slug: shopSlug.trim() || shopName.trim().toLowerCase().replace(/[^a-z0-9]+/g, '-'),
          description: shopDesc.trim(),
        }),
      }),
    onSuccess: () => {
      setShopName('')
      setShopSlug('')
      setShopDesc('')
      notifyToast({ title: 'Shop Created' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.myShops(token) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Shop Create Failed', subtitle: e.message, tone: 'error' }),
  })

  const createCoupon = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/coupons', {
        method: 'POST',
        token,
        body: JSON.stringify({
          shop_id: activeShopId,
          code: couponCode.trim().toUpperCase(),
          discount_type: 'percent',
          discount_value: Math.max(1, Number(couponPercent) || 10),
        }),
      }),
    onSuccess: () => {
      setCouponCode('')
      notifyToast({ title: 'Coupon Created' })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Coupon Failed', subtitle: e.message, tone: 'error' }),
  })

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
  })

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
  })

  return (
    <div className="space-y-4">
      <SectionCard
        title={
          <>
            <Store className="h-4 w-4 text-emerald-400" />
            My Shops ({shops.length}) &amp; New Storefront
          </>
        }
      >
        <form
          onSubmit={(e: FormEvent) => {
            e.preventDefault()
            createShop.mutate()
          }}
          className="grid gap-2 text-xs sm:grid-cols-4"
        >
          <input
            value={shopName}
            onChange={(e) => setShopName(e.target.value)}
            placeholder="Shop name"
            required
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5"
          />
          <input
            value={shopSlug}
            onChange={(e) => setShopSlug(e.target.value)}
            placeholder="Slug"
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 font-mono"
          />
          <input
            value={shopDesc}
            onChange={(e) => setShopDesc(e.target.value)}
            placeholder="Description"
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5"
          />
          <button
            type="submit"
            disabled={!shopName.trim() || createShop.isPending}
            className="rounded-lg bg-emerald-500 px-3 py-1.5 font-semibold text-slate-950 disabled:opacity-40"
          >
            Create Shop
          </button>
        </form>
      </SectionCard>

      {activeShopId && (
        <SectionCard
          title={
            <>
              <Tag className="h-4 w-4 text-amber-400" />
              Coupons, Dispatch SLA, Pickup Points &amp; RMA Warehouse
            </>
          }
        >
          <div className="space-y-3 text-xs">
            <div className="flex flex-wrap items-center gap-2">
              <input
                value={couponCode}
                onChange={(e) => setCouponCode(e.target.value)}
                placeholder="Coupon code (e.g. SAVE15)"
                className="w-40 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono uppercase"
              />
              <input
                type="number"
                min={1}
                max={90}
                value={couponPercent}
                onChange={(e) => setCouponPercent(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <button
                type="button"
                disabled={!couponCode.trim() || createCoupon.isPending}
                onClick={() => createCoupon.mutate()}
                className="rounded bg-amber-500 px-2.5 py-1 font-semibold text-slate-950 disabled:opacity-40"
              >
                Create % Coupon
              </button>
              <span className="ml-auto text-slate-400">Dispatch Cutoff Hr:</span>
              <input
                type="number"
                min={0}
                max={23}
                value={cutoffHour}
                onChange={(e) => setCutoffHour(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <button
                type="button"
                onClick={() => saveShippingSla.mutate()}
                className="rounded bg-sky-500 px-2.5 py-1 font-semibold text-slate-950"
              >
                Save SLA
              </button>
            </div>

            <div className="flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-slate-400">Add Pickup Point:</span>
              <input
                value={pickupBranch}
                onChange={(e) => setPickupBranch(e.target.value)}
                placeholder="Branch name"
                className="w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <input
                value={pickupAddr}
                onChange={(e) => setPickupAddr(e.target.value)}
                placeholder="Branch address..."
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <input
                value={pickupPhone}
                onChange={(e) => setPickupPhone(e.target.value)}
                placeholder="Phone"
                className="w-24 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <button
                type="button"
                disabled={!pickupBranch.trim() || !pickupAddr.trim()}
                onClick={() => addPickupPoint.mutate()}
                className="rounded bg-sky-500 px-2.5 py-1 font-semibold text-slate-950 disabled:opacity-40"
              >
                Add Branch
              </button>
            </div>

            <div className="flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-slate-400">RMA Return Warehouse:</span>
              <input
                value={returnAddr}
                onChange={(e) => setReturnAddr(e.target.value)}
                placeholder="Return warehouse address..."
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <input
                value={returnPhone}
                onChange={(e) => setReturnPhone(e.target.value)}
                placeholder="Phone"
                className="w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <button
                type="button"
                disabled={!returnAddr.trim()}
                onClick={() => saveReturnAddress.mutate()}
                className="rounded bg-emerald-500 px-2.5 py-1 font-semibold text-slate-950 disabled:opacity-40"
              >
                Save RMA Addr
              </button>
            </div>
          </div>
        </SectionCard>
      )}
    </div>
  )
}
