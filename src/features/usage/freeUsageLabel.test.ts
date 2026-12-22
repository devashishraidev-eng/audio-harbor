import { describe, expect, it } from 'vitest'
import { freeUsageLabel } from './freeUsageLabel'

describe('freeUsageLabel', () => {
  it('shows the remaining lifetime allowance', () => {
    expect(
      freeUsageLabel({ used: 1, limit: 5, remaining: 4, unlimited: false }),
    ).toBe('4 of 5 free downloads left')
    expect(
      freeUsageLabel({ used: 4, limit: 5, remaining: 1, unlimited: false }),
    ).toBe('1 of 5 free downloads left')
  })

  it('shows a used-up message without claiming a block', () => {
    expect(
      freeUsageLabel({ used: 5, limit: 5, remaining: 0, unlimited: false }),
    ).toBe('All 5 free downloads used. Paid passes are coming soon.')
  })

  it('hides the usage label when unlimited is set', () => {
    expect(
      freeUsageLabel({ used: 5, limit: 5, remaining: 0, unlimited: true }),
    ).toBe('')
  })
})
