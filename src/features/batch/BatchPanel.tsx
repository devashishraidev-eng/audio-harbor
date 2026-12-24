import { useCallback, useState } from 'react'
import { errorMessage, formatDuration } from '../../shared/format'
import { api } from '../../shared/ipc'
import { Alert, Button, Notice } from '../../shared/ui'
import type {
  DownloadKind,
  DownloadTask,
  FreeUsage,
  MediaInfo,
} from '../../shared/types'
import {
  MAX_BATCH_ITEMS,
  batchReadiness,
  sourceLabel,
  type BatchItem,
  type BatchReadiness,
} from './batch'
import { useBatch } from './useBatch'

function statusLabel(readiness: BatchReadiness): string {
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

function statusClass(readiness: BatchReadiness): string {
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

function BatchRow({
  item,
  kind,
  disabled,
  onRetry,
  onRemove,
}: {
  item: BatchItem
  kind: DownloadKind
  disabled: boolean
  onRetry: () => void
  onRemove: () => void
}) {
  const readiness = batchReadiness(item, kind)
  const title = item.info?.title ?? item.url
  const canRetry = readiness === 'failed' || readiness === 'unsupported'

  return (
    <li className="flex flex-col gap-2 rounded-lg border border-line bg-panel p-3 sm:flex-row sm:items-center sm:justify-between">
      <div className="min-w-0 flex-1">
        <div className="truncate text-sm font-medium" title={title}>
          {title}
        </div>
        <div className="mt-1 flex flex-wrap gap-2 text-[11.5px] text-muted">
          <span>{sourceLabel(item)}</span>
          {item.info ? (
            <span>{formatDuration(item.info.durationSecs)}</span>
          ) : null}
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
      <div className="flex shrink-0 gap-2">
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
        <Button
          variant="ghost"
          size="sm"
          disabled={disabled}
          onClick={onRemove}
        >
          Remove
        </Button>
      </div>
    </li>
  )
}

export function BatchPanel({
  kind,
  desktop,
  usage,
  licenseValid,
  activeCount,
  onStartItem,
  onOpenLicense,
}: {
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
  const batch = useBatch(desktop)
  const [outputDir, setOutputDir] = useState<string | null>(null)
  const [starting, setStarting] = useState(false)
  const [actionMessage, setActionMessage] = useState<string | null>(null)
  const [actionError, setActionError] = useState<string | null>(null)

  const readyItems = batch.items.filter(
    (item) => batchReadiness(item, kind) === 'ready',
  )
  const disabled = batch.checking || starting
  const statusMessage = actionMessage ?? batch.message
  const displayError = actionError ?? batch.error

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

  const downloadAll = async () => {
    if (!desktop || disabled || readyItems.length === 0) return
    setActionError(null)

    let dir = outputDir
    if (!dir) {
      dir = await chooseFolder()
      if (!dir) return
    }

    let queue = readyItems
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
          `Only ${remaining} free download${remaining === 1 ? '' : 's'} left. Queued the first ${remaining} of ${readyItems.length} links.`,
        )
      }
    }

    const freeSlots = Math.max(0, MAX_BATCH_ITEMS - activeCount)
    if (freeSlots === 0) {
      setActionError(
        'Download queue is full (8 tasks). Wait for a download to finish.',
      )
      return
    }
    if (queue.length > freeSlots) {
      queue = queue.slice(0, freeSlots)
      warnings.push(
        `The queue allows ${MAX_BATCH_ITEMS} pending tasks; queued the first ${queue.length}.`,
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
          batch.failItem(item.id, 'Could not queue this download.')
        }
      } catch (caught) {
        failed += 1
        batch.failItem(item.id, errorMessage(caught))
      }
    }
    setStarting(false)
    batch.removeItems(queuedIds)

    const parts = [...warnings]
    if (queuedIds.size > 0) {
      parts.push(
        `Queued ${queuedIds.size} download${queuedIds.size === 1 ? '' : 's'}.`,
      )
    }
    if (failed > 0) {
      parts.push(
        `${failed} link${failed === 1 ? '' : 's'} could not be queued; check the row for details.`,
      )
    }
    setActionMessage(parts.length > 0 ? parts.join(' ') : null)
  }

  return (
    <section
      className="flex flex-col gap-3 rounded-card border border-line bg-ink-soft p-4 sm:p-5"
      aria-label="Batch download"
    >
      <div>
        <h2 className="text-base font-semibold">Batch download</h2>
        <p className="mt-1 text-[12px] leading-relaxed text-muted">
          Paste one link per line, up to {MAX_BATCH_ITEMS} links per batch.{' '}
          {kind === 'video'
            ? 'Each video downloads at the best available quality.'
            : 'Each audio download is converted to MP3 320 kbps.'}{' '}
          You will choose one save folder for the batch.
        </p>
      </div>

      <label className="sr-only" htmlFor="batch-links">
        Links, one per line
      </label>
      <textarea
        id="batch-links"
        className="min-h-[132px] w-full resize-y rounded-card border border-line-strong bg-panel px-4 py-3.5 text-[15px] text-paper outline-none transition placeholder:text-faint focus:border-amber focus:ring-4 focus:ring-amber-soft disabled:opacity-60"
        rows={5}
        placeholder={
          kind === 'video'
            ? 'Paste video links, one per line…\nhttps://…\nhttps://…'
            : 'Paste audio links, one per line…\nhttps://…\nhttps://…'
        }
        value={batch.input}
        onChange={(event) => batch.setInput(event.target.value)}
        disabled={batch.checking || starting}
        spellCheck={false}
      />

      <div className="flex flex-wrap items-center gap-2">
        <Button
          variant="primary"
          onClick={() => void batch.checkLinks()}
          disabled={!desktop || batch.checking || starting || !batch.input.trim()}
        >
          {batch.checking
            ? batch.progress
              ? `Checking ${batch.progress.current} of ${batch.progress.total}…`
              : 'Checking…'
            : 'Check links'}
        </Button>
        {batch.items.length > 0 ? (
          <Button
            variant="ghost"
            onClick={batch.clear}
            disabled={disabled}
          >
            Clear
          </Button>
        ) : null}
      </div>

      {batch.checking && batch.progress ? (
        <p className="text-[12px] text-muted" role="status">
          Checking {batch.progress.current} of {batch.progress.total}…
        </p>
      ) : null}

      {statusMessage ? <Notice>{statusMessage}</Notice> : null}
      {displayError ? <Alert>{displayError}</Alert> : null}

      {batch.items.length > 0 ? (
        <div className="flex flex-col gap-3 border-t border-line pt-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-xs uppercase tracking-[0.05em] text-muted">
              Review · {readyItems.length} ready
            </p>
            <Button
              variant="ghost"
              size="sm"
              disabled={!desktop || disabled}
              onClick={() => void chooseFolder()}
            >
              {outputDir ? 'Change folder' : 'Choose folder'}
            </Button>
          </div>
          <p className="break-all text-[11.5px] text-faint">
            {outputDir ? `Save folder: ${outputDir}` : 'No save folder chosen yet.'}
          </p>

          <ul className="flex list-none flex-col gap-2">
            {batch.items.map((item) => (
              <BatchRow
                key={item.id}
                item={item}
                kind={kind}
                disabled={disabled}
                onRetry={() => void batch.retryItem(item.id)}
                onRemove={() => batch.removeItem(item.id)}
              />
            ))}
          </ul>

          <div>
            <Button
              variant="primary"
              onClick={() => void downloadAll()}
              disabled={!desktop || disabled || readyItems.length === 0}
            >
              {starting
                ? 'Queueing…'
                : `Download all${readyItems.length > 0 ? ` (${readyItems.length})` : ''}`}
            </Button>
          </div>
        </div>
      ) : null}
    </section>
  )
}
