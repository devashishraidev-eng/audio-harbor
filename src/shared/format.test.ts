import { describe, expect, it } from 'vitest'
import { basename, formatBytes, formatDuration } from './format'

describe('formatBytes', () => {
  it('formats byte sizes', () => {
    expect(formatBytes(0)).toBe('—')
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(1024)).toBe('1.0 KB')
    expect(formatBytes(5 * 1024 * 1024)).toBe('5.0 MB')
  })
})

describe('formatDuration', () => {
  it('formats minutes and hours', () => {
    expect(formatDuration(null)).toBe('—')
    expect(formatDuration(65)).toBe('1:05')
    expect(formatDuration(3661)).toBe('1:01:01')
  })
})

describe('basename', () => {
  it('handles both separators', () => {
    expect(basename('/home/me/Music/track.opus')).toBe('track.opus')
    expect(basename('C:\\Music\\track.opus')).toBe('track.opus')
  })
})
