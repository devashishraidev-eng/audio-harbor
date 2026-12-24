import type { DownloadKind, MediaInfo } from '../../shared/types'

export const MAX_BATCH_ITEMS = 8

export type BatchPhase = 'pending' | 'probing' | 'probed' | 'error'

export interface BatchItem {
  id: string
  url: string
  phase: BatchPhase
  info?: MediaInfo
  error?: string
}

export type BatchReadiness =
  | 'pending'
  | 'probing'
  | 'ready'
  | 'unsupported'
  | 'failed'

export interface ParsedBatchInput {
  urls: string[]
  invalid: string[]
  duplicates: number
  overLimit: number
}

function isHttpUrl(value: string): boolean {
  try {
    const parsed = new URL(value)
    return (
      (parsed.protocol === 'http:' || parsed.protocol === 'https:') &&
      parsed.hostname.length > 0
    )
  } catch {
    return false
  }
}

/**
 * Parse one-link-per-line batch input. Keeps order, drops duplicates, marks
 * malformed lines for review, and enforces the queue capacity.
 */
export function parseBatchUrls(text: string): ParsedBatchInput {
  const seen = new Set<string>()
  const urls: string[] = []
  const invalid: string[] = []
  let duplicates = 0

  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim()
    if (!line) continue
    if (seen.has(line)) {
      duplicates += 1
      continue
    }
    seen.add(line)
    if (!isHttpUrl(line)) {
      invalid.push(line)
      continue
    }
    urls.push(line)
  }

  const limited = urls.slice(0, MAX_BATCH_ITEMS)
  return {
    urls: limited,
    invalid,
    duplicates,
    overLimit: urls.length - limited.length,
  }
}

export function batchReadiness(
  item: BatchItem,
  kind: DownloadKind,
): BatchReadiness {
  if (item.phase === 'pending') return 'pending'
  if (item.phase === 'probing') return 'probing'
  if (item.phase === 'error' || !item.info) return 'failed'
  if (kind === 'video' && !item.info.video) return 'unsupported'
  return 'ready'
}

export function sourceLabel(item: BatchItem): string {
  if (item.info?.extractor) return item.info.extractor
  try {
    return new URL(item.url).hostname
  } catch {
    return item.url
  }
}
