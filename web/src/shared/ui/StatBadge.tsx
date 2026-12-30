import type { ReactNode } from 'react'

type BadgeTone = 'slate' | 'emerald' | 'sky' | 'amber' | 'rose' | 'violet' | 'indigo'

const TONE_CLASSES: Record<BadgeTone, string> = {
  slate: 'bg-slate-800 text-slate-200',
  emerald: 'bg-emerald-500/15 text-emerald-300',
  sky: 'bg-sky-500/15 text-sky-300',
  amber: 'bg-amber-500/15 text-amber-300',
  rose: 'bg-rose-500/15 text-rose-300',
  violet: 'bg-violet-500/15 text-violet-300',
  indigo: 'bg-indigo-500/15 text-indigo-300',
}

interface StatBadgeProps {
  tone?: BadgeTone
  className?: string
  children: ReactNode
}

export function StatBadge({ tone = 'slate', className = '', children }: StatBadgeProps) {
  return (
    <span
      className={`inline-flex items-center rounded px-2 py-0.5 font-mono text-[11px] ${TONE_CLASSES[tone]} ${className}`.trim()}
    >
      {children}
    </span>
  )
}
