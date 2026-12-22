import type { ReactNode } from 'react'

export function Alert({ children }: { children: ReactNode }) {
  return (
    <div
      className="rounded-control border border-coral/45 bg-coral/10 px-3.5 py-2.5 text-[13.5px] text-[#f2a79d]"
      role="alert"
    >
      {children}
    </div>
  )
}

export function Notice({ children }: { children: ReactNode }) {
  return (
    <div
      className="rounded-control border border-line-strong bg-panel-2 px-3.5 py-2.5 text-[13px] text-muted"
      role="status"
    >
      {children}
    </div>
  )
}

export function EmptyState({
  mark,
  children,
}: {
  mark: string
  children: ReactNode
}) {
  return (
    <div className="px-5 py-10 text-center text-muted">
      <div className="mb-1 text-3xl text-faint" aria-hidden="true">
        {mark}
      </div>
      <p className="text-[13.5px]">{children}</p>
    </div>
  )
}

export function ProgressBar({
  percent,
  label,
}: {
  percent: number
  label: string
}) {
  const value = Math.max(0, Math.min(100, percent))
  return (
    <div
      className="mt-2 h-1.5 overflow-hidden rounded-full bg-[#22262f]"
      role="progressbar"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(value)}
      aria-label={label}
    >
      <div
        className="h-full rounded-full bg-linear-to-r from-[#c77a2a] to-amber transition-[width] duration-200"
        style={{ width: `${value}%` }}
      />
    </div>
  )
}
