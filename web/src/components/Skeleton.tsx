export function ProductGridSkeleton({ count = 6 }: { count?: number }) {
  return (
    <div
      aria-busy="true"
      aria-label="Loading products"
      className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3"
    >
      {Array.from({ length: count }).map((_, idx) => (
        <div
          key={idx}
          className="flex flex-col justify-between rounded-xl border border-slate-800 bg-slate-900/60 p-4"
        >
          <div>
            <div className="mb-3 h-36 w-full animate-pulse rounded-lg bg-slate-800/80" />
            <div className="mb-2 h-4 w-3/4 animate-pulse rounded bg-slate-800" />
            <div className="h-3 w-full animate-pulse rounded bg-slate-800/60" />
            <div className="mt-1.5 h-3 w-2/3 animate-pulse rounded bg-slate-800/60" />
          </div>
          <div className="mt-4 flex items-center justify-between pt-2">
            <div className="space-y-1.5">
              <div className="h-4 w-20 animate-pulse rounded bg-slate-800" />
              <div className="h-3 w-14 animate-pulse rounded bg-slate-800/60" />
            </div>
            <div className="h-8 w-16 animate-pulse rounded-lg bg-slate-800" />
          </div>
        </div>
      ))}
    </div>
  )
}

export function CardListSkeleton({ rows = 3 }: { rows?: number }) {
  return (
    <div aria-busy="true" className="space-y-2.5">
      {Array.from({ length: rows }).map((_, idx) => (
        <div
          key={idx}
          className="flex items-center justify-between gap-4 rounded-lg border border-slate-800 bg-slate-950/60 p-3.5"
        >
          <div className="flex-1 space-y-2">
            <div className="h-3.5 w-1/2 animate-pulse rounded bg-slate-800" />
            <div className="h-3 w-3/4 animate-pulse rounded bg-slate-800/60" />
          </div>
          <div className="h-6 w-20 animate-pulse rounded-md bg-slate-800" />
        </div>
      ))}
    </div>
  )
}

export function KpiGridSkeleton({ count = 6 }: { count?: number }) {
  return (
    <div aria-busy="true" className="grid gap-3 sm:grid-cols-2 lg:grid-cols-6">
      {Array.from({ length: count }).map((_, idx) => (
        <div
          key={idx}
          className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-2"
        >
          <div className="h-3 w-2/3 animate-pulse rounded bg-slate-800/70" />
          <div className="h-6 w-1/2 animate-pulse rounded bg-slate-800" />
        </div>
      ))}
    </div>
  )
}

export function WalletSkeleton() {
  return (
    <div aria-busy="true" className="space-y-3">
      <div className="grid grid-cols-2 gap-3">
        <div className="rounded-lg border border-slate-800 bg-slate-950/60 p-3 space-y-2">
          <div className="h-3 w-20 animate-pulse rounded bg-slate-800/70" />
          <div className="h-6 w-24 animate-pulse rounded bg-slate-800" />
        </div>
        <div className="rounded-lg border border-slate-800 bg-slate-950/60 p-3 space-y-2">
          <div className="h-3 w-20 animate-pulse rounded bg-slate-800/70" />
          <div className="h-6 w-16 animate-pulse rounded bg-slate-800" />
        </div>
      </div>
      <CardListSkeleton rows={3} />
    </div>
  )
}
