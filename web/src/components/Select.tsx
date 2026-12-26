import { Check, ChevronDown } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'

export interface SelectOption {
  value: string
  label: string
}

interface Props {
  value: string
  onChange: (value: string) => void
  options: SelectOption[]
  ariaLabel?: string
  className?: string
  menuAlign?: 'left' | 'right'
  size?: 'sm' | 'md'
}

export function Select({
  value,
  onChange,
  options,
  ariaLabel,
  className = '',
  menuAlign = 'left',
  size = 'md',
}: Props) {
  const [open, setOpen] = useState(false)
  const containerRef = useRef<HTMLDivElement>(null)

  const selected = options.find((o) => o.value === value) ?? options[0]

  useEffect(() => {
    if (!open) return
    const handleClickOutside = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false)
      }
    }
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false)
    }
    document.addEventListener('mousedown', handleClickOutside)
    document.addEventListener('keydown', handleKey)
    return () => {
      document.removeEventListener('mousedown', handleClickOutside)
      document.removeEventListener('keydown', handleKey)
    }
  }, [open])

  const padClass = size === 'sm' ? 'px-2.5 py-1 text-xs' : 'px-3 py-2 text-sm'

  return (
    <div ref={containerRef} className={`relative inline-block ${className}`}>
      <button
        type="button"
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className={`flex w-full items-center justify-between gap-2 rounded-lg border bg-slate-950 font-medium text-slate-100 transition ${padClass} ${
          open
            ? 'border-emerald-500 ring-2 ring-emerald-500/20'
            : 'border-slate-700 hover:border-slate-500 hover:bg-slate-900'
        }`}
      >
        <span className="truncate">{selected?.label ?? ''}</span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 text-slate-400 transition-transform ${
            open ? 'rotate-180 text-emerald-400' : ''
          }`}
        />
      </button>

      {open && (
        <ul
          role="listbox"
          className={`absolute z-50 mt-1.5 max-h-64 min-w-full w-max max-w-xs overflow-y-auto rounded-xl border border-slate-700/90 bg-slate-900/95 p-1 shadow-2xl shadow-black/60 backdrop-blur ${
            menuAlign === 'right' ? 'right-0' : 'left-0'
          }`}
        >
          {options.map((opt) => {
            const active = opt.value === value
            return (
              <li key={opt.value} role="option" aria-selected={active}>
                <button
                  type="button"
                  onClick={() => {
                    onChange(opt.value)
                    setOpen(false)
                  }}
                  className={`flex w-full items-center justify-between gap-3 rounded-lg px-2.5 py-1.5 text-left transition ${
                    size === 'sm' ? 'text-xs' : 'text-sm'
                  } ${
                    active
                      ? 'bg-emerald-500/15 font-semibold text-emerald-300'
                      : 'text-slate-200 hover:bg-slate-800 hover:text-white'
                  }`}
                >
                  <span className="whitespace-nowrap">{opt.label}</span>
                  {active && <Check className="h-3.5 w-3.5 shrink-0 text-emerald-400" />}
                </button>
              </li>
            )
          })}
        </ul>
      )}
    </div>
  )
}
