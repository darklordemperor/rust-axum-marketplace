import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Code2, ExternalLink, Layers, Play, RefreshCw } from 'lucide-react'
import { useState } from 'react'

import { apiRequest } from '../lib/api'
import { notifyToast } from '../lib/toast'
import { Select } from './Select'

interface RenderLabConfig {
  categories: string
  product_detail: string
  shop_storefront: string
  catalog_search: string
  flash_sales: string
  orders_console: string
  isr_ttl_secs: number
  stream_chunk_delay_ms: number
}

interface RenderLabConfigResponse {
  config: RenderLabConfig
  supported_modes: string[]
  isr_cached_entries: number
}

interface ProbeResult {
  url: string
  modeLabel: string
  status: number
  ttfbMs: number
  bytes: number
  renderModeHeader: string
  cacheHeader: string
  serverTiming: string
  contentType: string
  body: string
}

const MODE_OPTIONS = [
  { value: 'isr', label: 'ISR (Static + Revalidate)' },
  { value: 'ssr', label: 'SSR (Server HTML + SEO)' },
  { value: 'streaming_ssr', label: 'Streaming SSR (Chunked)' },
  { value: 'html_fragment', label: 'HTML Fragment (HTMX)' },
  { value: 'islands', label: 'Islands (0-JS Shell + Hydrate)' },
  { value: 'csr', label: 'CSR (React SPA + JSON)' },
]

const PAGE_GROUPS: { key: keyof Pick<RenderLabConfig, 'categories' | 'product_detail' | 'shop_storefront' | 'catalog_search' | 'flash_sales' | 'orders_console'>; label: string; recommended: string }[] = [
  { key: 'categories', label: 'Category Directory', recommended: 'isr' },
  { key: 'product_detail', label: 'Product Detail Page', recommended: 'ssr' },
  { key: 'shop_storefront', label: 'Shop Storefront', recommended: 'ssr' },
  { key: 'catalog_search', label: 'Catalog Quick Search', recommended: 'html_fragment' },
  { key: 'flash_sales', label: 'Flash Sales Showcase', recommended: 'islands' },
  { key: 'orders_console', label: 'Orders, Cart & Console', recommended: 'csr' },
]

export function RenderLabView() {
  const queryClient = useQueryClient()
  const [draft, setDraft] = useState<RenderLabConfig | null>(null)
  const [selectedSlug, setSelectedSlug] = useState('')
  const [selectedShopSlug, setSelectedShopSlug] = useState('')
  const [fragmentQuery, setFragmentQuery] = useState('keyboard')
  const [probe, setProbe] = useState<ProbeResult | null>(null)
  const [showRaw, setShowRaw] = useState(false)
  const [probing, setProbing] = useState(false)

  const configQuery = useQuery({
    queryKey: ['render-lab-config'],
    queryFn: () => apiRequest<RenderLabConfigResponse>('/api/v1/render-lab/config'),
  })

  const sampleProducts = useQuery({
    queryKey: ['render-lab-sample-products'],
    queryFn: () =>
      apiRequest<{ items: { id: string; title: string; slug: string }[] }>(
        '/api/v1/products?page_size=12',
      ),
  })

  const sampleShops = useQuery({
    queryKey: ['render-lab-sample-shops'],
    queryFn: () => apiRequest<{ id: string; name: string; slug: string }[]>('/api/v1/shops'),
  })

  const currentConfig: RenderLabConfig = draft ??
    configQuery.data?.config ?? {
      categories: 'isr',
      product_detail: 'ssr',
      shop_storefront: 'ssr',
      catalog_search: 'html_fragment',
      flash_sales: 'islands',
      orders_console: 'csr',
      isr_ttl_secs: 60,
      stream_chunk_delay_ms: 120,
    }

  const activeProductSlug = selectedSlug || sampleProducts.data?.items?.[0]?.slug || ''
  const activeShopSlug = selectedShopSlug || sampleShops.data?.[0]?.slug || ''

  const saveConfig = useMutation({
    mutationFn: (cfg: RenderLabConfig) =>
      apiRequest<RenderLabConfigResponse>('/api/v1/render-lab/config', {
        method: 'PUT',
        body: JSON.stringify(cfg),
      }),
    onSuccess: (res) => {
      setDraft(res.config)
      notifyToast({
        title: 'Render Policy Saved',
        subtitle: `ISR TTL ${res.config.isr_ttl_secs}s · Stream delay ${res.config.stream_chunk_delay_ms}ms`,
      })
      void queryClient.invalidateQueries({ queryKey: ['render-lab-config'] })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Save Failed', subtitle: e.message, tone: 'error' }),
  })

  const revalidateIsr = useMutation({
    mutationFn: () =>
      apiRequest<{ cleared_entries: number }>('/api/v1/render-lab/revalidate', {
        method: 'POST',
      }),
    onSuccess: (res) => {
      notifyToast({
        title: 'ISR Cache Revalidated',
        subtitle: `Cleared ${res.cleared_entries} cached HTML page(s)`,
        tone: 'info',
      })
      void queryClient.invalidateQueries({ queryKey: ['render-lab-config'] })
    },
  })

  const runProbe = async (modeLabel: string, url: string) => {
    setProbing(true)
    const started = performance.now()
    try {
      const res = await fetch(url)
      const ttfbMs = Math.round((performance.now() - started) * 10) / 10
      const body = await res.text()
      setProbe({
        url,
        modeLabel,
        status: res.status,
        ttfbMs,
        bytes: new Blob([body]).size,
        renderModeHeader: res.headers.get('x-render-mode') ?? 'csr-json',
        cacheHeader: res.headers.get('x-cache') ?? 'n/a',
        serverTiming: res.headers.get('server-timing') ?? 'n/a',
        contentType: res.headers.get('content-type') ?? 'unknown',
        body,
      })
    } catch (err) {
      notifyToast({
        title: 'Probe Failed',
        subtitle: err instanceof Error ? err.message : String(err),
        tone: 'error',
      })
    } finally {
      setProbing(false)
    }
  }

  return (
    <div className="space-y-6">
      <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="flex items-center gap-2 text-base font-semibold text-slate-100">
              <Layers className="h-4 w-4 text-emerald-400" />
              Web Render Sandbox Lab — Configurable Per Page Group
            </h2>
            <p className="text-xs text-slate-400">
              Configure and compare ISR, SSR, Streaming SSR, HTML-over-the-Wire Fragments, Islands
              Architecture, and CSR JSON live against PostgreSQL 18.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={revalidateIsr.isPending}
              onClick={() => revalidateIsr.mutate()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-amber-500/40 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-300 hover:bg-amber-500/25"
            >
              <RefreshCw className="h-3.5 w-3.5" />
              Revalidate ISR ({configQuery.data?.isr_cached_entries ?? 0})
            </button>
            <button
              type="button"
              disabled={saveConfig.isPending}
              onClick={() => saveConfig.mutate(currentConfig)}
              className="rounded-lg bg-emerald-500 px-3.5 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400 disabled:opacity-50"
            >
              Save Render Policy
            </button>
          </div>
        </div>

        <div className="grid gap-3 md:grid-cols-2 lg:grid-cols-3">
          {PAGE_GROUPS.map((pg) => (
            <div
              key={pg.key}
              className="rounded-lg border border-slate-800 bg-slate-950/60 p-3 space-y-2"
            >
              <div className="flex items-center justify-between text-xs">
                <span className="font-semibold text-slate-200">{pg.label}</span>
                <span className="font-mono text-[10px] text-slate-500">rec: {pg.recommended}</span>
              </div>
              <Select
                ariaLabel={`${pg.label} render mode`}
                value={currentConfig[pg.key]}
                onChange={(val) =>
                  setDraft({
                    ...currentConfig,
                    [pg.key]: val,
                  })
                }
                options={MODE_OPTIONS}
              />
            </div>
          ))}
        </div>

        <div className="flex flex-wrap items-center gap-4 border-t border-slate-800 pt-3 text-xs">
          <label className="flex items-center gap-2 text-slate-300">
            ISR Cache TTL (secs):
            <input
              type="number"
              min={5}
              max={3600}
              value={currentConfig.isr_ttl_secs}
              onChange={(e) =>
                setDraft({ ...currentConfig, isr_ttl_secs: Number(e.target.value) || 60 })
              }
              className="w-20 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
            />
          </label>
          <label className="flex items-center gap-2 text-slate-300">
            Streaming SSR Chunk Delay (ms):
            <input
              type="number"
              min={0}
              max={500}
              value={currentConfig.stream_chunk_delay_ms}
              onChange={(e) =>
                setDraft({
                  ...currentConfig,
                  stream_chunk_delay_ms: Math.min(500, Math.max(0, Number(e.target.value) || 0)),
                })
              }
              className="w-20 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
            />
          </label>
        </div>
      </section>

      <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-4">
        <div className="flex flex-wrap items-end gap-3">
          <div className="min-w-[220px] flex-1 space-y-1">
            <label className="text-[11px] text-slate-400">Sample Product (for SSR / Streaming)</label>
            <Select
              ariaLabel="Sample product"
              value={activeProductSlug}
              onChange={setSelectedSlug}
              options={(sampleProducts.data?.items ?? []).map((p) => ({
                value: p.slug,
                label: p.title,
              }))}
            />
          </div>
          <div className="min-w-[200px] flex-1 space-y-1">
            <label className="text-[11px] text-slate-400">Sample Shop (for SSR Storefront)</label>
            <Select
              ariaLabel="Sample shop"
              value={activeShopSlug}
              onChange={setSelectedShopSlug}
              options={(sampleShops.data ?? []).slice(0, 15).map((s) => ({
                value: s.slug,
                label: s.name,
              }))}
            />
          </div>
          <div className="w-44 space-y-1">
            <label className="text-[11px] text-slate-400">Fragment Search Query</label>
            <input
              value={fragmentQuery}
              onChange={(e) => setFragmentQuery(e.target.value)}
              placeholder="e.g. keyboard"
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
            />
          </div>
        </div>

        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            disabled={probing}
            onClick={() => void runProbe('ISR · Categories', '/render/isr/categories')}
            className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-500/20 px-3 py-1.5 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/30"
          >
            <Play className="h-3.5 w-3.5" /> 1. Test ISR (Categories)
          </button>
          <button
            type="button"
            disabled={probing || !activeProductSlug}
            onClick={() =>
              void runProbe(
                'SSR · Product SEO',
                `/render/ssr/products/${encodeURIComponent(activeProductSlug)}`,
              )
            }
            className="inline-flex items-center gap-1.5 rounded-lg bg-sky-500/20 px-3 py-1.5 text-xs font-semibold text-sky-300 hover:bg-sky-500/30"
          >
            <Play className="h-3.5 w-3.5" /> 2. Test SSR (Product)
          </button>
          <button
            type="button"
            disabled={probing || !activeShopSlug}
            onClick={() =>
              void runProbe(
                'SSR · Shop Storefront',
                `/render/ssr/shops/${encodeURIComponent(activeShopSlug)}`,
              )
            }
            className="inline-flex items-center gap-1.5 rounded-lg bg-sky-500/20 px-3 py-1.5 text-xs font-semibold text-sky-300 hover:bg-sky-500/30"
          >
            <Play className="h-3.5 w-3.5" /> 2b. Test SSR (Shop)
          </button>
          <button
            type="button"
            disabled={probing || !activeProductSlug}
            onClick={() =>
              void runProbe(
                'Streaming SSR · Chunked Product',
                `/render/stream/products/${encodeURIComponent(activeProductSlug)}?delay_ms=${currentConfig.stream_chunk_delay_ms}`,
              )
            }
            className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-500/20 px-3 py-1.5 text-xs font-semibold text-indigo-300 hover:bg-indigo-500/30"
          >
            <Play className="h-3.5 w-3.5" /> 3. Test Streaming SSR
          </button>
          <button
            type="button"
            disabled={probing}
            onClick={() =>
              void runProbe(
                'HTML Fragment · Hypermedia',
                `/render/fragments/products?q=${encodeURIComponent(fragmentQuery)}&limit=8`,
              )
            }
            className="inline-flex items-center gap-1.5 rounded-lg bg-amber-500/20 px-3 py-1.5 text-xs font-semibold text-amber-300 hover:bg-amber-500/30"
          >
            <Play className="h-3.5 w-3.5" /> 4. Test HTML Fragment
          </button>
          <button
            type="button"
            disabled={probing}
            onClick={() => void runProbe('Islands · Flash Sales', '/render/islands/flash-sales')}
            className="inline-flex items-center gap-1.5 rounded-lg bg-violet-500/20 px-3 py-1.5 text-xs font-semibold text-violet-300 hover:bg-violet-500/30"
          >
            <Play className="h-3.5 w-3.5" /> 5. Test Islands
          </button>
          <button
            type="button"
            disabled={probing}
            onClick={() => void runProbe('CSR · JSON API', '/api/v1/products?page_size=8')}
            className="inline-flex items-center gap-1.5 rounded-lg bg-slate-800 px-3 py-1.5 text-xs font-semibold text-slate-200 hover:bg-slate-700"
          >
            <Play className="h-3.5 w-3.5" /> 6. Test CSR JSON
          </button>
        </div>

        {probe && (
          <div className="space-y-3 rounded-xl border border-slate-800 bg-slate-950/70 p-4">
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <div className="flex flex-wrap items-center gap-3 font-mono">
                <span className="rounded bg-emerald-500/20 px-2 py-0.5 font-semibold text-emerald-300">
                  {probe.modeLabel}
                </span>
                <span>HTTP {probe.status}</span>
                <span className="text-sky-300">TTFB: {probe.ttfbMs}ms</span>
                <span className="text-amber-300">Size: {probe.bytes.toLocaleString()} B</span>
                <span className="text-violet-300">X-Render-Mode: {probe.renderModeHeader}</span>
                <span className="text-emerald-300">X-Cache: {probe.cacheHeader}</span>
                <span className="text-slate-400">Server-Timing: {probe.serverTiming}</span>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setShowRaw((v) => !v)}
                  className="inline-flex items-center gap-1 rounded border border-slate-700 px-2.5 py-1 text-[11px] text-slate-200 hover:bg-slate-800"
                >
                  <Code2 className="h-3.5 w-3.5" />
                  {showRaw ? 'Live Preview' : 'View Raw Source'}
                </button>
                <a
                  href={probe.url}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex items-center gap-1 rounded border border-sky-500/40 bg-sky-500/10 px-2.5 py-1 text-[11px] text-sky-300 hover:bg-sky-500/20"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  Open Full Page
                </a>
              </div>
            </div>

            {showRaw || probe.contentType.includes('application/json') ? (
              <pre className="max-h-[420px] overflow-auto rounded-lg border border-slate-800 bg-slate-950 p-3 font-mono text-[11px] text-slate-300">
                {probe.body}
              </pre>
            ) : (
              <iframe
                title={probe.modeLabel}
                srcDoc={probe.body}
                className="h-[420px] w-full rounded-lg border border-slate-800 bg-slate-950"
              />
            )}
          </div>
        )}
      </section>
    </div>
  )
}
