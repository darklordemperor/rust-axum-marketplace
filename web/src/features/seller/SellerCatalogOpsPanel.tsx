import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Plus, ShoppingBag, Upload } from 'lucide-react'
import { type FormEvent, useState } from 'react'

import { type ShopDto, apiRequest, uploadProductImage } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { SectionCard } from '../../shared/ui'

interface Props {
  token: string
  shops: ShopDto[]
}

export function SellerCatalogOpsPanel({ token, shops }: Props) {
  const queryClient = useQueryClient()

  // Create Product form state (isolated to this panel)
  const [selectedShopId, setSelectedShopId] = useState('')
  const [prodTitle, setProdTitle] = useState('')
  const [prodSlug, setProdSlug] = useState('')
  const [prodPriceThb, setProdPriceThb] = useState('490')
  const [prodStock, setProdStock] = useState('10')
  const [prodImageUrl, setProdImageUrl] = useState('')
  const [uploading, setUploading] = useState(false)

  // Target SKU metadata form states
  const [targetProductId, setTargetProductId] = useState('')
  const [highlightDraft, setHighlightDraft] = useState('')
  const [brandDraft, setBrandDraft] = useState('')
  const [warrantyMonthsDraft, setWarrantyMonthsDraft] = useState('12')
  const [maxQtyDraft, setMaxQtyDraft] = useState('5')
  const [weightGramsDraft, setWeightGramsDraft] = useState('500')
  const [lengthCmDraft, setLengthCmDraft] = useState('30')
  const [widthCmDraft, setWidthCmDraft] = useState('15')
  const [heightCmDraft, setHeightCmDraft] = useState('5')
  const [isFragileDraft, setIsFragileDraft] = useState(false)
  const [coldChainDraft, setColdChainDraft] = useState(false)
  const [handlingNoteDraft, setHandlingNoteDraft] = useState('')
  const [certCodeDraft, setCertCodeDraft] = useState('')
  const [certIssuerDraft, setCertIssuerDraft] = useState('TISI')
  const [docTitleDraft, setDocTitleDraft] = useState('')
  const [docUrlDraft, setDocUrlDraft] = useState('')

  const activeShopId = selectedShopId || shops[0]?.id || ''

  const productsList = useQuery({
    queryKey: queryKeys.seller.productsPicker,
    queryFn: () =>
      apiRequest<{ items: { id: string; title: string; price_cents: number }[] }>(
        '/api/v1/products?page_size=50',
      ),
  })

  const inventoryAlerts = useQuery({
    queryKey: queryKeys.seller.inventoryAlerts(token),
    queryFn: () =>
      apiRequest<
        { id: string; shop_name: string; title: string; stock: number; low_stock_threshold: number }[]
      >('/api/v1/seller/inventory/alerts', { token }),
  })

  const activeTargetProductId = targetProductId || productsList.data?.items?.[0]?.id || ''

  const createProduct = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/products', {
        method: 'POST',
        token,
        body: JSON.stringify({
          shop_id: activeShopId,
          title: prodTitle.trim(),
          slug: prodSlug.trim() || prodTitle.trim().toLowerCase().replace(/[^a-z0-9]+/g, '-'),
          description: prodTitle.trim(),
          image_url: prodImageUrl.trim() || null,
          price_cents: Math.max(100, Math.round(Number(prodPriceThb) * 100)),
          currency: 'THB',
          stock: Math.max(0, Number(prodStock) || 0),
        }),
      }),
    onSuccess: () => {
      setProdTitle('')
      setProdSlug('')
      setProdImageUrl('')
      notifyToast({ title: 'Product Published' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.productsPicker })
      void queryClient.invalidateQueries({ queryKey: queryKeys.catalog.all })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Publish Failed', subtitle: e.message, tone: 'error' }),
  })

  const quickRestock = useMutation({
    mutationFn: ({ id, nextStock }: { id: string; nextStock: number }) =>
      apiRequest(`/api/v1/products/${id}`, {
        method: 'PATCH',
        token,
        body: JSON.stringify({ stock: nextStock }),
      }),
    onSuccess: (_d, vars) => {
      notifyToast({ title: 'Inventory Restocked', subtitle: `Stock → ${vars.nextStock}` })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.inventoryAlerts(token) })
      void queryClient.invalidateQueries({ queryKey: queryKeys.catalog.all })
    },
  })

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
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.productHealth(token) })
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
    onSuccess: () =>
      notifyToast({ title: 'Max Order Qty Updated', subtitle: `Max ${maxQtyDraft}/order` }),
  })

  const duplicateSku = useMutation({
    mutationFn: () =>
      apiRequest<{ id: string; title: string }>(
        `/api/v1/seller/products/${activeTargetProductId}/duplicate`,
        { method: 'POST', token },
      ),
    onSuccess: (cloned) => {
      notifyToast({ title: 'SKU Duplicated (Stock = 0)', subtitle: cloned.title })
      void queryClient.invalidateQueries({ queryKey: queryKeys.seller.productsPicker })
      void queryClient.invalidateQueries({ queryKey: queryKeys.catalog.all })
    },
  })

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
    onSuccess: () => notifyToast({ title: 'Dimensions & Weight Saved' }),
  })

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
    onSuccess: () => notifyToast({ title: 'Fulfillment Care Saved' }),
  })

  const saveCerts = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/seller/products/${activeTargetProductId}/certifications`, {
        method: 'PUT',
        token,
        body: JSON.stringify({
          certifications: [{ cert_code: certCodeDraft.trim(), issuer: certIssuerDraft.trim() }],
        }),
      }),
    onSuccess: () => {
      setCertCodeDraft('')
      notifyToast({ title: 'Certification Saved' })
    },
  })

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
      notifyToast({ title: 'Document Attached' })
    },
  })

  return (
    <div className="space-y-4">
      <SectionCard
        title={
          <>
            <Plus className="h-4 w-4 text-emerald-400" />
            Publish New Product
          </>
        }
      >
        <form
          onSubmit={(e: FormEvent) => {
            e.preventDefault()
            createProduct.mutate()
          }}
          className="grid gap-2 text-xs sm:grid-cols-3"
        >
          <select
            value={activeShopId}
            onChange={(e) => setSelectedShopId(e.target.value)}
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5"
          >
            {shops.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
          <input
            value={prodTitle}
            onChange={(e) => setProdTitle(e.target.value)}
            placeholder="Product title"
            required
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5"
          />
          <input
            value={prodSlug}
            onChange={(e) => setProdSlug(e.target.value)}
            placeholder="Slug (optional)"
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 font-mono"
          />
          <input
            type="number"
            min={1}
            value={prodPriceThb}
            onChange={(e) => setProdPriceThb(e.target.value)}
            placeholder="Price (THB)"
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 font-mono"
          />
          <input
            type="number"
            min={0}
            value={prodStock}
            onChange={(e) => setProdStock(e.target.value)}
            placeholder="Initial stock"
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 font-mono"
          />
          <div className="flex gap-1.5">
            <label className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-300 hover:border-sky-500">
              <Upload className="h-3.5 w-3.5" />
              {uploading ? '...' : 'Image'}
              <input
                type="file"
                accept="image/*"
                className="hidden"
                onChange={async (e) => {
                  const file = e.target.files?.[0]
                  if (!file) return
                  setUploading(true)
                  try {
                    const res = await uploadProductImage(token, file)
                    setProdImageUrl(res.url)
                    notifyToast({ title: 'Image Uploaded' })
                  } finally {
                    setUploading(false)
                  }
                }}
              />
            </label>
            <button
              type="submit"
              disabled={!activeShopId || !prodTitle.trim() || createProduct.isPending}
              className="flex-1 rounded-lg bg-emerald-500 px-3 py-1.5 font-semibold text-slate-950 disabled:opacity-40"
            >
              Publish
            </button>
          </div>
        </form>
      </SectionCard>

      <SectionCard
        title={
          <>
            <ShoppingBag className="h-4 w-4 text-sky-400" />
            SKU Enrichment, Dimensions, Care &amp; Compliance
          </>
        }
        action={
          <select
            value={activeTargetProductId}
            onChange={(e) => setTargetProductId(e.target.value)}
            className="max-w-xs rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-xs"
          >
            {productsList.data?.items.map((p) => (
              <option key={p.id} value={p.id}>
                {p.title}
              </option>
            ))}
          </select>
        }
      >
        {activeTargetProductId && (
          <div className="space-y-3 text-xs">
            <div className="flex flex-wrap items-center gap-2">
              <input
                value={highlightDraft}
                onChange={(e) => setHighlightDraft(e.target.value)}
                placeholder="Highlights (separate with | )..."
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <button
                type="button"
                disabled={!highlightDraft.trim()}
                onClick={() => saveHighlights.mutate()}
                className="rounded bg-emerald-500 px-2.5 py-1 font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Highlights
              </button>
              <button
                type="button"
                disabled={duplicateSku.isPending}
                onClick={() => duplicateSku.mutate()}
                className="rounded bg-indigo-500 px-2.5 py-1 font-semibold text-white"
              >
                Duplicate SKU
              </button>
            </div>

            <div className="flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <input
                value={brandDraft}
                onChange={(e) => setBrandDraft(e.target.value)}
                placeholder="Brand"
                className="w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <input
                type="number"
                min={0}
                value={warrantyMonthsDraft}
                onChange={(e) => setWarrantyMonthsDraft(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <button
                type="button"
                disabled={!brandDraft.trim()}
                onClick={() => saveCompliance.mutate()}
                className="rounded bg-sky-500 px-2.5 py-1 font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Brand
              </button>
              <input
                type="number"
                min={1}
                value={maxQtyDraft}
                onChange={(e) => setMaxQtyDraft(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <button
                type="button"
                onClick={() => saveOrderLimit.mutate()}
                className="rounded bg-amber-500 px-2.5 py-1 font-semibold text-slate-950"
              >
                Max Qty
              </button>
            </div>

            <div className="flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-slate-400">Dimensions (g / L×W×H cm):</span>
              <input
                type="number"
                value={weightGramsDraft}
                onChange={(e) => setWeightGramsDraft(e.target.value)}
                className="w-20 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <input
                type="number"
                value={lengthCmDraft}
                onChange={(e) => setLengthCmDraft(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <input
                type="number"
                value={widthCmDraft}
                onChange={(e) => setWidthCmDraft(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <input
                type="number"
                value={heightCmDraft}
                onChange={(e) => setHeightCmDraft(e.target.value)}
                className="w-16 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
              />
              <button
                type="button"
                onClick={() => saveDimensions.mutate()}
                className="rounded bg-emerald-500 px-2.5 py-1 font-semibold text-slate-950"
              >
                Save Dimensions
              </button>
            </div>

            <div className="flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <span className="text-slate-400">Fulfillment Care:</span>
              <label className="flex items-center gap-1 text-amber-300">
                <input
                  type="checkbox"
                  checked={isFragileDraft}
                  onChange={(e) => setIsFragileDraft(e.target.checked)}
                />
                Fragile
              </label>
              <label className="flex items-center gap-1 text-sky-300">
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
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <button
                type="button"
                onClick={() => saveShippingAttrs.mutate()}
                className="rounded bg-amber-500 px-2.5 py-1 font-semibold text-slate-950"
              >
                Save Care
              </button>
            </div>

            <div className="flex flex-wrap items-center gap-2 border-t border-slate-800 pt-2">
              <input
                value={certCodeDraft}
                onChange={(e) => setCertCodeDraft(e.target.value)}
                placeholder="Cert (e.g. TISI-1985)"
                className="w-32 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <input
                value={certIssuerDraft}
                onChange={(e) => setCertIssuerDraft(e.target.value)}
                placeholder="Issuer"
                className="w-20 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <button
                type="button"
                disabled={!certCodeDraft.trim()}
                onClick={() => saveCerts.mutate()}
                className="rounded bg-emerald-500 px-2 py-1 font-semibold text-slate-950 disabled:opacity-40"
              >
                Save Cert
              </button>
              <input
                value={docTitleDraft}
                onChange={(e) => setDocTitleDraft(e.target.value)}
                placeholder="Manual title"
                className="w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <input
                value={docUrlDraft}
                onChange={(e) => setDocUrlDraft(e.target.value)}
                placeholder="https://...pdf"
                className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1"
              />
              <button
                type="button"
                disabled={!docTitleDraft.trim() || !docUrlDraft.trim()}
                onClick={() => addProductDoc.mutate()}
                className="rounded bg-sky-500 px-2 py-1 font-semibold text-slate-950 disabled:opacity-40"
              >
                Attach PDF
              </button>
            </div>
          </div>
        )}
      </SectionCard>

      {inventoryAlerts.data && inventoryAlerts.data.length > 0 && (
        <SectionCard title={`Low-Stock Alerts (${inventoryAlerts.data.length})`}>
          <ul className="space-y-1.5 text-xs">
            {inventoryAlerts.data.slice(0, 8).map((item) => (
              <li
                key={item.id}
                className="flex items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2"
              >
                <span>
                  <strong className="text-slate-200">{item.title}</strong> · stock{' '}
                  <span className="font-mono text-amber-300">{item.stock}</span> (threshold{' '}
                  {item.low_stock_threshold})
                </span>
                <button
                  type="button"
                  onClick={() => quickRestock.mutate({ id: item.id, nextStock: item.stock + 20 })}
                  className="rounded bg-emerald-500/20 px-2.5 py-1 font-semibold text-emerald-300 hover:bg-emerald-500/30"
                >
                  +20 Stock
                </button>
              </li>
            ))}
          </ul>
        </SectionCard>
      )}
    </div>
  )
}
