import { memo } from 'react'
import type { FreeUsage } from '../../shared/types'
import { freeUsageLabel } from './freeUsageLabel'

export const FreeUsageNote = memo(function FreeUsageNote({
  usage,
}: {
  usage: FreeUsage | null
}) {
  if (!usage) return null

  const exhausted = usage.remaining <= 0
  const tone = usage.unlimited
    ? 'text-mint'
    : exhausted
      ? 'text-amber'
      : 'text-faint'
  return (
    <p
      className={`pl-0.5 text-[12.5px] ${tone}`}
      role="status"
      aria-live="polite"
    >
      {freeUsageLabel(usage)}
    </p>
  )
})
