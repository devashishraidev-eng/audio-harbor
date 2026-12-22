import type { FreeUsage } from '../../shared/types'

export function freeUsageLabel(usage: FreeUsage): string {
  if (usage.unlimited) {
    return ''
  }
  if (usage.remaining <= 0) {
    return `All ${usage.limit} free downloads used. Paid passes are coming soon.`
  }
  return `${usage.remaining} of ${usage.limit} free downloads left`
}
