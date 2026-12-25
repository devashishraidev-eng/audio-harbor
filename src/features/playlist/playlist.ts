import type { DownloadKind, MediaInfo, PlaylistInfo } from '../../shared/types'

export const MAX_PLAYLIST_ITEMS = 100

export type PlaylistPhase = 'pending' | 'probing' | 'probed' | 'error'

export interface PlaylistItem {
  id: string
  url: string
  title: string
  uploader?: string | null
  durationSecs?: number | null
  extractor?: string | null
  phase: PlaylistPhase
  selected: boolean
  info?: MediaInfo
  error?: string
}

export type PlaylistReadiness =
  | 'pending'
  | 'probing'
  | 'ready'
  | 'unsupported'
  | 'failed'

export interface PlaylistItemsResult {
  items: PlaylistItem[]
  duplicates: number
  overLimit: number
}

export function playlistItemsFromInfo(playlist: PlaylistInfo): PlaylistItemsResult {
  const seen = new Set<string>()
  const all: PlaylistItem[] = []
  let duplicates = 0

  for (const entry of playlist.entries) {
    if (seen.has(entry.url)) {
      duplicates += 1
      continue
    }
    seen.add(entry.url)
    all.push({
      id: entry.url,
      url: entry.url,
      title: entry.title || entry.url,
      uploader: entry.uploader,
      durationSecs: entry.durationSecs,
      extractor: entry.extractor,
      phase: 'pending',
      selected: true,
    })
  }

  const items = all.slice(0, MAX_PLAYLIST_ITEMS)
  return {
    items,
    duplicates,
    overLimit: all.length - items.length,
  }
}

export function playlistReadiness(
  item: PlaylistItem,
  kind: DownloadKind,
): PlaylistReadiness {
  if (item.phase === 'pending') return 'pending'
  if (item.phase === 'probing') return 'probing'
  if (item.phase === 'error' || !item.info) return 'failed'
  if (kind === 'video' && !item.info.video) return 'unsupported'
  return 'ready'
}

export function playlistSourceLabel(item: PlaylistItem): string {
  if (item.info?.extractor) return item.info.extractor
  if (item.extractor) return item.extractor
  if (item.uploader) return item.uploader
  try {
    return new URL(item.url).hostname
  } catch {
    return item.url
  }
}
