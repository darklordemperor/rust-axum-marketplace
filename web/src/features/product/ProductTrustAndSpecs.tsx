import { useMutation, useQuery } from '@tanstack/react-query'

import { type ProductSummary, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { StatBadge } from '../../shared/ui'

interface Props {
  product: ProductSummary
  token: string | null
  onAddToCart: (p: ProductSummary) => void
}

export function ProductTrustAndSpecs({ product, token, onAddToCart }: Props) {
  const specs = useQuery({
    queryKey: queryKeys.product.specs(product.id),
    queryFn: () =>
      apiRequest<{ spec_key: string; spec_value: string }[]>(
        `/api/v1/products/${product.id}/specs`,
      ),
  })

  const sizeGuide = useQuery({
    queryKey: queryKeys.product.sizeGuide(product.id),
    queryFn: () =>
      apiRequest<{ unit: string; rows_json: Record<string, string>[]; notes: string } | null>(
        `/api/v1/products/${product.id}/size-guide`,
      ),
  })

  const careGuide = useQuery({
    queryKey: queryKeys.product.careGuide(product.id),
    queryFn: () =>
      apiRequest<{ product_id: string; care_instructions: string }>(
        `/api/v1/products/${product.id}/care-guide`,
      ),
  })

  const highlights = useQuery({
    queryKey: queryKeys.product.highlights(product.id),
    queryFn: () =>
      apiRequest<{ id: string; bullet_text: string }[]>(
        `/api/v1/products/${product.id}/highlights`,
      ),
  })

  const boxContents = useQuery({
    queryKey: queryKeys.product.boxContents(product.id),
    queryFn: () =>
      apiRequest<{ item_name: string; quantity: number }[]>(
        `/api/v1/products/${product.id}/box-contents`,
      ),
  })

  const compliance = useQuery({
    queryKey: queryKeys.product.compliance(product.id),
    queryFn: () =>
      apiRequest<{
        brand_name: string
        country_of_origin: string
        warranty_months: number
        max_qty_per_order: number | null
      }>(`/api/v1/products/${product.id}/compliance`),
  })

  const dimensions = useQuery({
    queryKey: queryKeys.product.dimensions(product.id),
    queryFn: () =>
      apiRequest<{
        product_id: string
        weight_grams: number
        length_cm: number
        width_cm: number
        height_cm: number
      }>(`/api/v1/products/${product.id}/dimensions`),
  })

  const accessories = useQuery({
    queryKey: queryKeys.product.accessories(product.id),
    queryFn: () =>
      apiRequest<
        {
          accessory_product_id: string
          title: string
          slug: string
          price_cents: number
          currency: string
          stock: number
          note: string
        }[]
      >(`/api/v1/products/${product.id}/accessories`),
  })

  const shippingAttrs = useQuery({
    queryKey: queryKeys.product.shippingAttrs(product.id),
    queryFn: () =>
      apiRequest<{
        product_id: string
        is_fragile: boolean
        requires_cold_chain: boolean
        max_stack_units: number
        handling_notes: string
      }>(`/api/v1/products/${product.id}/shipping-attributes`),
  })

  const safetyNotice = useQuery({
    queryKey: queryKeys.product.safetyNotice(product.id),
    queryFn: () =>
      apiRequest<{
        product_id: string
        severity: 'info' | 'warning' | 'recall'
        headline: string
        details: string
      } | null>(`/api/v1/products/${product.id}/safety-notice`),
  })

  const certifications = useQuery({
    queryKey: queryKeys.product.certifications(product.id),
    queryFn: () =>
      apiRequest<
        {
          id: string
          cert_code: string
          issuer: string
          certificate_number: string
          verified_until: string | null
        }[]
      >(`/api/v1/products/${product.id}/certifications`),
  })

  const documents = useQuery({
    queryKey: queryKeys.product.documents(product.id),
    queryFn: () =>
      apiRequest<{ id: string; doc_type: string; title: string; file_url: string }[]>(
        `/api/v1/products/${product.id}/documents`,
      ),
  })

  const reportListingIssue = useMutation({
    mutationFn: () =>
      apiRequest(`/api/v1/products/${product.id}/report-listing`, {
        method: 'POST',
        token,
        body: JSON.stringify({
          issue_kind: 'inaccurate_description',
          details: 'Flagged from product detail modal for merchant review',
        }),
      }),
    onSuccess: () =>
      notifyToast({
        title: 'Listing Issue Reported',
        subtitle: 'Merchant has been notified to review this product.',
        tone: 'info',
      }),
    onError: (e: Error) =>
      notifyToast({ title: 'Report Failed', subtitle: e.message, tone: 'error' }),
  })

  return (
    <div className="space-y-4">
      {safetyNotice.data && (
        <div
          className={`rounded-xl border p-3 text-xs ${
            safetyNotice.data.severity === 'recall'
              ? 'border-rose-500/60 bg-rose-950/50 text-rose-200'
              : safetyNotice.data.severity === 'warning'
                ? 'border-amber-500/60 bg-amber-950/40 text-amber-200'
                : 'border-sky-500/50 bg-sky-950/40 text-sky-200'
          }`}
        >
          <p className="font-semibold uppercase tracking-wide">
            Safety Notice ({safetyNotice.data.severity}): {safetyNotice.data.headline}
          </p>
          {safetyNotice.data.details && (
            <p className="mt-1 opacity-90">{safetyNotice.data.details}</p>
          )}
        </div>
      )}

      {compliance.data &&
        (compliance.data.brand_name ||
          compliance.data.country_of_origin ||
          compliance.data.warranty_months > 0 ||
          compliance.data.max_qty_per_order) && (
          <div className="flex flex-wrap gap-2">
            {compliance.data.brand_name && (
              <StatBadge>Brand: {compliance.data.brand_name}</StatBadge>
            )}
            {compliance.data.country_of_origin && (
              <StatBadge>Origin: {compliance.data.country_of_origin}</StatBadge>
            )}
            {compliance.data.warranty_months > 0 && (
              <StatBadge tone="emerald">
                Warranty: {compliance.data.warranty_months} mo
              </StatBadge>
            )}
            {compliance.data.max_qty_per_order && (
              <StatBadge tone="amber">
                Limit: {compliance.data.max_qty_per_order}/order
              </StatBadge>
            )}
          </div>
        )}

      {shippingAttrs.data &&
        (shippingAttrs.data.is_fragile ||
          shippingAttrs.data.requires_cold_chain ||
          shippingAttrs.data.handling_notes) && (
          <div className="flex flex-wrap items-center gap-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-[11px]">
            <span className="font-semibold text-slate-300">Fulfillment Care:</span>
            {shippingAttrs.data.is_fragile && <StatBadge tone="amber">⚠ Fragile</StatBadge>}
            {shippingAttrs.data.requires_cold_chain && (
              <StatBadge tone="sky">❄ Cold-Chain Required</StatBadge>
            )}
            <StatBadge>Max Stack: {shippingAttrs.data.max_stack_units}</StatBadge>
            {shippingAttrs.data.handling_notes && (
              <span className="text-slate-400">{shippingAttrs.data.handling_notes}</span>
            )}
          </div>
        )}

      {highlights.data && highlights.data.length > 0 && (
        <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
          <p className="mb-1.5 font-semibold text-slate-200">Key Highlights</p>
          <ul className="list-disc space-y-1 pl-4 text-slate-300">
            {highlights.data.map((h) => (
              <li key={h.id}>{h.bullet_text}</li>
            ))}
          </ul>
        </div>
      )}

      {boxContents.data && boxContents.data.length > 0 && (
        <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
          <p className="mb-1.5 font-semibold text-sky-300">What&apos;s in the Box</p>
          <ul className="flex flex-wrap gap-1.5 font-mono text-[11px] text-slate-300">
            {boxContents.data.map((b) => (
              <li key={b.item_name} className="rounded bg-slate-900 px-2 py-0.5">
                {b.quantity}× {b.item_name}
              </li>
            ))}
          </ul>
        </div>
      )}

      {certifications.data && certifications.data.length > 0 && (
        <div className="flex flex-wrap items-center gap-2 rounded-xl border border-emerald-900/50 bg-emerald-950/20 p-3 text-[11px]">
          <span className="font-semibold text-emerald-300">Certifications:</span>
          {certifications.data.map((c) => (
            <StatBadge key={c.id} tone="emerald">
              ✓ {c.cert_code}
              {c.issuer ? ` (${c.issuer})` : ''}
            </StatBadge>
          ))}
        </div>
      )}

      {documents.data && documents.data.length > 0 && (
        <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
          <p className="mb-1.5 font-semibold text-slate-200">Manuals &amp; Spec Sheets</p>
          <div className="flex flex-wrap gap-2">
            {documents.data.map((doc) => (
              <a
                key={doc.id}
                href={doc.file_url}
                target="_blank"
                rel="noreferrer"
                className="rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 text-[11px] text-sky-300 hover:border-sky-500"
              >
                [{doc.doc_type}] {doc.title} ↗
              </a>
            ))}
          </div>
        </div>
      )}

      {dimensions.data &&
        (dimensions.data.weight_grams > 0 ||
          dimensions.data.length_cm > 0 ||
          dimensions.data.width_cm > 0 ||
          dimensions.data.height_cm > 0) && (
          <div className="flex flex-wrap items-center gap-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-[11px]">
            <span className="font-semibold text-slate-200">Dimensions &amp; Weight:</span>
            {dimensions.data.weight_grams > 0 && (
              <StatBadge>{dimensions.data.weight_grams} g</StatBadge>
            )}
            {(dimensions.data.length_cm > 0 ||
              dimensions.data.width_cm > 0 ||
              dimensions.data.height_cm > 0) && (
              <StatBadge>
                {dimensions.data.length_cm} × {dimensions.data.width_cm} ×{' '}
                {dimensions.data.height_cm} cm
              </StatBadge>
            )}
          </div>
        )}

      {specs.data && specs.data.length > 0 && (
        <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
          <p className="mb-1.5 font-semibold text-slate-200">Specifications</p>
          <dl className="grid grid-cols-2 gap-1.5 text-[11px]">
            {specs.data.map((s) => (
              <div key={s.spec_key} className="rounded bg-slate-900 px-2 py-1">
                <dt className="text-slate-400">{s.spec_key}</dt>
                <dd className="font-medium text-slate-200">{s.spec_value}</dd>
              </div>
            ))}
          </dl>
        </div>
      )}

      {sizeGuide.data && (
        <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
          <p className="mb-1 font-semibold text-sky-300">Size Guide ({sizeGuide.data.unit})</p>
          {sizeGuide.data.notes && (
            <p className="text-[11px] text-slate-400">{sizeGuide.data.notes}</p>
          )}
        </div>
      )}

      {careGuide.data?.care_instructions && (
        <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
          <p className="mb-1 font-semibold text-emerald-300">Care &amp; Usage Guide</p>
          <p className="text-[11px] text-slate-300">{careGuide.data.care_instructions}</p>
        </div>
      )}

      {accessories.data && accessories.data.length > 0 && (
        <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3 text-xs">
          <p className="mb-2 font-semibold text-emerald-300">Compatible Accessories</p>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {accessories.data.map((acc) => (
              <div
                key={acc.accessory_product_id}
                className="flex items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-900/70 p-2"
              >
                <div className="min-w-0">
                  <p className="truncate font-medium text-slate-200">{acc.title}</p>
                  <p className="font-mono text-[11px] text-emerald-400">
                    {(acc.price_cents / 100).toLocaleString()} {acc.currency}
                    {acc.note ? ` · ${acc.note}` : ''}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={acc.stock === 0}
                  onClick={() =>
                    onAddToCart({
                      id: acc.accessory_product_id,
                      shop_id: product.shop_id,
                      category_id: product.category_id,
                      title: acc.title,
                      slug: acc.slug,
                      description: acc.note,
                      image_url: null,
                      price_cents: acc.price_cents,
                      currency: acc.currency,
                      stock: acc.stock,
                      is_active: true,
                      created_at: product.created_at,
                    })
                  }
                  className="shrink-0 rounded bg-emerald-500/20 px-2 py-1 text-[11px] font-semibold text-emerald-300 hover:bg-emerald-500/30 disabled:opacity-50"
                >
                  + Cart
                </button>
              </div>
            ))}
          </div>
        </div>
      )}

      {token && (
        <div className="flex justify-end">
          <button
            type="button"
            disabled={reportListingIssue.isPending}
            onClick={() => reportListingIssue.mutate()}
            className="text-[11px] text-slate-500 underline hover:text-rose-400"
          >
            Report inaccurate product info
          </button>
        </div>
      )}
    </div>
  )
}
