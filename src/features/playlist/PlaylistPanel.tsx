import { useCallback, useEffect, useState } from 'react'
import { errorMessage, formatDuration } from '../../shared/format'
import { api } from '../../shared/ipc'
import { Alert, Button, Notice } from '../../shared/ui'
import type {
  DownloadKind,
  DownloadTask,
  FreeUsage,
  MediaInfo,
  PlaylistInfo,
} from '../../shared/types'
import {
  MAX_PLAYLIST_ITEMS,
  playlistReadiness,
  playlistSourceLabel,
  type PlaylistItem,
  type PlaylistReadiness,
} from './playlist'
import { usePlaylist } from './usePlaylist'

function statusLabel(readiness: PlaylistReadiness): string {
  switch (readiness) {
    case 'ready':
      return 'Ready'
    case 'unsupported':
      return 'Unsupported'
    case 'failed':
      return 'Failed'
    case 'probing':
      return 'Checking…'
    default:
      return 'Waiting'
  }
}

function statusClass(readiness: PlaylistReadiness): string {
  switch (readiness) {
    case 'ready':
      return 'text-mint'
    case 'unsupported':
      return 'text-amber'
    case 'failed':
      return 'text-coral'
    default:
      return 'text-faint'
  }
}

function PlaylistRow({
  item,
  kind,
  disabled,
  onToggle,
  onRetry,
}: {
  item: PlaylistItem
  kind: DownloadKind
  disabled: boolean
  onToggle: () => void
  onRetry: () => void
}) {
  const readiness = playlistReadiness(item, kind)
  const title = item.info?.title ?? item.title
  const canRetry = readiness === 'failed' || readiness === 'unsupported'

  return (
    <li className="flex flex-col gap-2 rounded-lg border border-line bg-panel p-3 sm:flex-row sm:items-start sm:justify-between">
      <div className="flex min-w-0 flex-1 items-start gap-2.5">
        <input
          type="checkbox"
          className="mt-0.5 size-4 shrink-0 accent-amber"
          checked={item.selected}
          disabled={disabled}
          onChange={onToggle}
          aria-label={`Select ${title}`}
        />
        <div className="min-w-0 flex-1">
          <div className="truncate text-sm font-medium" title={title}>
            {title}
          </div>
          <div className="mt-1 flex flex-wrap gap-2 text-[11.5px] text-muted">
            <span>{playlistSourceLabel(item)}</span>
            <span>
              {formatDuration(item.info?.durationSecs ?? item.durationSecs)}
            </span>
            <span className={statusClass(readiness)}>
              {statusLabel(readiness)}
            </span>
          </div>
          {item.error ? (
            <p className="mt-1 text-[11.5px] text-coral" role="alert">
              {item.error}
            </p>
          ) : null}
        </div>
      </div>
      {canRetry ? (
        <Button
          variant="ghost"
          size="sm"
          disabled={disabled}
          onClick={onRetry}
        >
          Retry
        </Button>
      ) : null}
    </li>
  )
}

export function PlaylistPanel({
  playlist,
  kind,
  desktop,
  usage,
  licenseValid,
  activeCount,
  onStartItem,
  onOpenLicense,
}: {
  playlist: PlaylistInfo
  kind: DownloadKind
  desktop: boolean
  usage: FreeUsage | null
  licenseValid: boolean
  activeCount: number
  onStartItem: (
    info: MediaInfo,
    kind: DownloadKind,
    outputDir: string,
  ) => Promise<DownloadTask | null>
  onOpenLicense: () => void
}) {
  const state = usePlaylist(desktop)
  const [outputDir, setOutputDir] = useState<string | null>(null)
  const [starting, setStarting] = useState(false)
  const [actionMessage, setActionMessage] = useState<string | null>(null)
  const [actionError, setActionError] = useState<string | null>(null)

  useEffect(() => {
    setOutputDir(null)
    setActionMessage(null)
    setActionError(null)
    void state.loadPlaylist(playlist)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playlist])

  const readyItems = state.items.filter(
    (item) => playlistReadiness(item, kind) === 'ready',
  )
  const selectedReady = readyItems.filter((item) => item.selected)
  const disabled = state.checking || starting
  const statusMessage = actionMessage ?? state.message
  const displayError = actionError ?? state.error

  const chooseFolder = useCallback(async (): Promise<string | null> => {
    setActionError(null)
    try {
      const dir = await api.chooseDownloadDir()
      if (dir) setOutputDir(dir)
      return dir
    } catch (caught) {
      setActionError(errorMessage(caught))
      return null
    }
  }, [])

  const downloadSelected = async () => {
    if (!desktop || disabled || selectedReady.length === 0) return
    setActionError(null)

    let dir = outputDir
    if (!dir) {
      dir = await chooseFolder()
      if (!dir) return
    }

    let queue = selectedReady
    const warnings: string[] = []
    const licensed = Boolean(usage?.unlimited) || licenseValid

    if (!usage) {
      setActionError('Checking your download allowance. Try again in a moment.')
      return
    }

    if (!licensed) {
      const remaining = Math.max(0, usage.remaining - activeCount)
      if (remaining === 0) {
        setActionMessage(null)
        setActionError(
          activeCount > 0
            ? 'No free download slots available while downloads are running. Wait for them to finish or open License & plans.'
            : 'All 5 free downloads used. Open License & plans to continue.',
        )
        onOpenLicense()
        return
      }
      if (queue.length > remaining) {
        queue = queue.slice(0, remaining)
        warnings.push(
          `Only ${remaining} free download${remaining === 1 ? '' : 's'} left. Queued the first ${remaining} of ${selectedReady.length} selected entries.`,
        )
      }
    }

    const freeSlots = Math.max(0, MAX_PLAYLIST_ITEMS - activeCount)
    if (freeSlots === 0) {
      setActionError(
        `Download queue is full (${MAX_PLAYLIST_ITEMS} tasks). Wait for a download to finish.`,
      )
      return
    }
    if (queue.length > freeSlots) {
      queue = queue.slice(0, freeSlots)
      warnings.push(
        `The queue allows ${MAX_PLAYLIST_ITEMS} pending tasks; queued the first ${queue.length}.`,
      )
    }

    setStarting(true)
    const queuedIds = new Set<string>()
    let failed = 0
    for (const item of queue) {
      if (!item.info) continue
      try {
        const task = await onStartItem(item.info, kind, dir)
        if (task) {
          queuedIds.add(item.id)
        } else {
          failed += 1
          state.failItem(item.id, 'Could not queue this download.')
        }
      } catch (caught) {
        failed += 1
        state.failItem(item.id, errorMessage(caught))
      }
    }
    setStarting(false)
    state.removeItems(queuedIds)

    const parts = [...warnings]
    if (queuedIds.size > 0) {
      parts.push(
        `Queued ${queuedIds.size} download${queuedIds.size === 1 ? '' : 's'}.`,
      )
    }
    if (failed > 0) {
      parts.push(
        `${failed} entr${failed === 1 ? 'y' : 'ies'} could not be queued; check the row for details.`,
      )
    }
    setActionMessage(parts.length > 0 ? parts.join(' ') : null)
  }

  return (
    <section
      className="flex flex-col gap-3 rounded-card border border-line bg-ink-soft p-4 sm:p-5"
      aria-label="Playlist download"
    >
      <div>
        <h2 className="text-base font-semibold">
          {playlist.title || 'Playlist'}
        </h2>
        <p className="mt-1 text-[12px] leading-relaxed text-muted">
          {playlist.uploader ? `${playlist.uploader} · ` : ''}
          {playlist.total} entr{playlist.total === 1 ? 'y' : 'ies'} · Select
          entries to download.{' '}
          {kind === 'video'
            ? 'Videos use the best available quality.'
            : 'Audio is converted to MP3 320 kbps.'}
        </p>
      </div>

      {state.checking && state.progress ? (
        <p className="text-[12px] text-muted" role="status">
          Checking {state.progress.current} of {state.progress.total}…
        </p>
      ) : null}

      {statusMessage ? <Notice>{statusMessage}</Notice> : null}
      {displayError ? <Alert>{displayError}</Alert> : null}

      {state.items.length > 0 ? (
        <div className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-xs uppercase tracking-[0.05em] text-muted">
              {readyItems.length} ready · {selectedReady.length} selected
            </p>
            <div className="flex flex-wrap gap-2">
              <Button
                variant="ghost"
                size="sm"
                disabled={disabled}
                onClick={() => state.setAllSelected(true)}
              >
                Select all
              </Button>
              <Button
                variant="ghost"
                size="sm"
                disabled={disabled}
                onClick={() => state.setAllSelected(false)}
              >
                Clear selection
              </Button>
              <Button
                variant="ghost"
                size="sm"
                disabled={!desktop || disabled}
                onClick={() => void chooseFolder()}
              >
                {outputDir ? 'Change folder' : 'Choose folder'}
              </Button>
            </div>
          </div>
          <p className="break-all text-[11.5px] text-faint">
            {outputDir
              ? `Save folder: ${outputDir}`
              : 'No save folder chosen yet.'}
          </p>

          <ul className="flex list-none flex-col gap-2">
            {state.items.map((item) => (
              <PlaylistRow
                key={item.id}
                item={item}
                kind={kind}
                disabled={disabled}
                onToggle={() => state.toggleSelected(item.id)}
                onRetry={() => void state.retryItem(item.id)}
              />
            ))}
          </ul>

          <div>
            <Button
              variant="primary"
              onClick={() => void downloadSelected()}
              disabled={!desktop || disabled || selectedReady.length === 0}
            >
              {starting
                ? 'Queueing…'
                : `Download selected${selectedReady.length > 0 ? ` (${selectedReady.length})` : ''}`}
            </Button>
          </div>
        </div>
      ) : null}
    </section>
  )
}
