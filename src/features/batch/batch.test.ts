import { describe, expect, it } from 'vitest'
import type { MediaInfo } from '../../shared/types'
import {
  MAX_BATCH_ITEMS,
  batchReadiness,
  parseBatchUrls,
  type BatchItem,
} from './batch'

const media = (video: boolean): MediaInfo => ({
  url: 'https://example.com/media',
  title: 'Example',
  webpageUrl: 'https://example.com/media',
  formatId: 'best',
  formatLabel: 'best',
  ext: 'mp3',
  video: video
    ? {
        formatId: 'v',
        label: '1080p',
        ext: 'mp4',
        hasAudio: true,
        availableHeights: [1080],
      }
    : null,
})

describe('parseBatchUrls', () => {
  it('keeps order, trims lines, ignores blanks, and drops duplicates', () => {
    const parsed = parseBatchUrls(
      '\n https://example.com/a \n\nhttps://example.com/b\nhttps://example.com/a\n',
    )
    expect(parsed.urls).toEqual([
      'https://example.com/a',
      'https://example.com/b',
    ])
    expect(parsed.duplicates).toBe(1)
    expect(parsed.invalid).toEqual([])
    expect(parsed.overLimit).toBe(0)
  })

  it('flags non-http lines as invalid without losing valid ones', () => {
    const parsed = parseBatchUrls(
      'not a url\nhttps://example.com/a\nftp://example.com/b\n',
    )
    expect(parsed.urls).toEqual(['https://example.com/a'])
    expect(parsed.invalid).toEqual(['not a url', 'ftp://example.com/b'])
  })

  it('caps a batch at the pending queue capacity', () => {
    const lines = Array.from(
      { length: MAX_BATCH_ITEMS + 3 },
      (_, index) => `https://example.com/${index}`,
    ).join('\n')
    const parsed = parseBatchUrls(lines)
    expect(parsed.urls).toHaveLength(MAX_BATCH_ITEMS)
    expect(parsed.overLimit).toBe(3)
  })
})

describe('batchReadiness', () => {
  const base: BatchItem = {
    id: 'a',
    url: 'https://example.com/a',
    phase: 'probed',
    info: media(true),
  }

  it('accepts an audio or video probe for audio mode', () => {
    expect(batchReadiness(base, 'audio')).toBe('ready')
  })

  it('marks a probed video without a video stream as unsupported', () => {
    expect(
      batchReadiness({ ...base, info: media(false) }, 'video'),
    ).toBe('unsupported')
    expect(batchReadiness({ ...base, info: media(false) }, 'audio')).toBe(
      'ready',
    )
  })

  it('reports probe failures and in-progress rows', () => {
    expect(
      batchReadiness({ ...base, phase: 'error', error: 'no' }, 'audio'),
    ).toBe('failed')
    expect(batchReadiness({ ...base, phase: 'probing' }, 'audio')).toBe(
      'probing',
    )
  })
})
