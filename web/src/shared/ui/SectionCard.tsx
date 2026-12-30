import type { ReactNode } from 'react'

interface SectionCardProps {
  title?: ReactNode
  action?: ReactNode
  className?: string
  children: ReactNode
}

export function SectionCard({ title, action, className = '', children }: SectionCardProps) {
  return (
    <section
      className={`rounded-xl border border-slate-800 bg-slate-900/60 p-5 ${className}`.trim()}
    >
      {(title || action) && (
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          {title && <h3 className="flex items-center gap-2 text-sm font-semibold text-slate-100">{title}</h3>}
          {action}
        </div>
      )}
      {children}
    </section>
  )
}
