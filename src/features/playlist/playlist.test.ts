import { describe, expect, it } from 'vitest'
import type { MediaInfo, PlaylistInfo } from '../../shared/types'
import {
  MAX_PLAYLIST_ITEMS,
  playlistItemsFromInfo,
  playlistReadiness,
  type PlaylistItem,
} from './playlist'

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

const playlist = (count: number): PlaylistInfo => ({
  isPlaylist: true,
  title: 'Set',
  total: count,
  truncated: false,
  entries: Array.from({ length: count }, (_, index) => ({
    url: `https://example.com/${index}`,
    title: `Track ${index}`,
    durationSecs: 120,
  })),
})

describe('playlistItemsFromInfo', () => {
  it('deduplicates entries and caps the selection list', () => {
    const info = playlist(MAX_PLAYLIST_ITEMS + 2)
    info.entries[1] = { ...info.entries[0] }
    const result = playlistItemsFromInfo(info)
    expect(result.items).toHaveLength(MAX_PLAYLIST_ITEMS)
    expect(result.duplicates).toBe(1)
    expect(result.overLimit).toBe(1)
    expect(result.items[0].selected).toBe(true)
  })
})

describe('playlistReadiness', () => {
  const base: PlaylistItem = {
    id: 'a',
    url: 'https://example.com/a',
    title: 'A',
    phase: 'probed',
    selected: true,
    info: media(true),
  }
  it('marks video-less entries unsupported for video mode', () => {
    expect(playlistReadiness(base, 'audio')).toBe('ready')
    expect(
      playlistReadiness({ ...base, info: media(false) }, 'video'),
    ).toBe('unsupported')
  })
  it('reports probing, failures and pending rows', () => {
    expect(playlistReadiness({ ...base, phase: 'probing' }, 'audio')).toBe(
      'probing',
    )
    expect(
      playlistReadiness({ ...base, phase: 'error', error: 'no' }, 'audio'),
    ).toBe('failed')
  })
})
