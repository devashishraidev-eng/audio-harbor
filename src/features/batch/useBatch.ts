import { useCallback, useEffect, useRef, useState } from 'react'
import { errorMessage } from '../../shared/format'
import { api } from '../../shared/ipc'
import {
  MAX_BATCH_ITEMS,
  parseBatchUrls,
  type BatchItem,
  type BatchPhase,
} from './batch'

export interface BatchProgress {
  current: number
  total: number
}

export function useBatch(desktop: boolean) {
  const [input, setInput] = useState('')
  const [items, setItems] = useState<BatchItem[]>([])
  const [checking, setChecking] = useState(false)
  const [progress, setProgress] = useState<BatchProgress | null>(null)
  const [message, setMessage] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const checkingRef = useRef(false)
  const tokenRef = useRef(0)

  useEffect(
    () => () => {
      tokenRef.current += 1
      checkingRef.current = false
    },
    [],
  )

  const patchItem = useCallback(
    (id: string, patch: Partial<BatchItem>) => {
      setItems((previous) =>
        previous.map((item) =>
          item.id === id ? { ...item, ...patch } : item,
        ),
      )
    },
    [],
  )

  const probeInto = useCallback(
    async (item: BatchItem, token: number) => {
      try {
        const info = await api.probe(item.url)
        if (tokenRef.current === token) {
          patchItem(item.id, { phase: 'probed', info, error: undefined })
        }
      } catch (caught) {
        if (tokenRef.current === token) {
          patchItem(item.id, {
            phase: 'error',
            info: undefined,
            error: errorMessage(caught),
          })
        }
      }
    },
    [patchItem],
  )

  const checkLinks = useCallback(async () => {
    if (!desktop) {
      setError('Open the desktop app to read and download links.')
      return
    }
    if (checkingRef.current) return

    const parsed = parseBatchUrls(input)
    const initial: BatchItem[] = [
      ...parsed.invalid.map((line, index) => ({
        id: `invalid-${index}`,
        url: line,
        phase: 'error' as BatchPhase,
        error: 'This does not look like a valid http(s) link.',
      })),
      ...parsed.urls.map((url) => ({
        id: url,
        url,
        phase: 'pending' as BatchPhase,
      })),
    ]

    if (initial.length === 0) {
      setItems([])
      setMessage(null)
      setError(
        parsed.duplicates > 0
          ? 'No new links to check — all links were duplicates.'
          : 'Paste at least one link, one per line.',
      )
      return
    }

    const notes: string[] = []
    if (parsed.duplicates > 0) {
      notes.push(
        `${parsed.duplicates} duplicate link${parsed.duplicates === 1 ? '' : 's'} skipped.`,
      )
    }
    if (parsed.overLimit > 0) {
      notes.push(
        `Only the first ${MAX_BATCH_ITEMS} links are allowed per batch; ${parsed.overLimit} skipped.`,
      )
    }

    setError(null)
    setMessage(notes.length > 0 ? notes.join(' ') : null)
    setItems(initial)
    setChecking(true)
    checkingRef.current = true
    const token = tokenRef.current + 1
    tokenRef.current = token

    const pending = initial.filter((item) => item.phase === 'pending')
    for (let index = 0; index < pending.length; index += 1) {
      if (tokenRef.current !== token) break
      const item = pending[index]
      setProgress({ current: index + 1, total: pending.length })
      patchItem(item.id, { phase: 'probing' })
      await probeInto(item, token)
    }

    if (tokenRef.current === token) {
      setChecking(false)
      checkingRef.current = false
      setProgress(null)
    }
  }, [desktop, input, patchItem, probeInto])

  const retryItem = useCallback(
    async (id: string) => {
      if (!desktop || checkingRef.current) return
      const target = items.find((item) => item.id === id)
      if (!target) return

      setError(null)
      setChecking(true)
      checkingRef.current = true
      const token = tokenRef.current + 1
      tokenRef.current = token
      setProgress({ current: 1, total: 1 })
      patchItem(id, { phase: 'probing', info: undefined, error: undefined })
      await probeInto({ ...target, phase: 'probing' }, token)

      if (tokenRef.current === token) {
        setChecking(false)
        checkingRef.current = false
        setProgress(null)
      }
    },
    [desktop, items, patchItem, probeInto],
  )

  const removeItem = useCallback(
    (id: string) => {
      if (checkingRef.current) return
      setItems((previous) => previous.filter((item) => item.id !== id))
    },
    [],
  )

  const removeItems = useCallback((ids: Set<string>) => {
    if (ids.size === 0) return
    setItems((previous) => previous.filter((item) => !ids.has(item.id)))
  }, [])

  const failItem = useCallback(
    (id: string, reason: string) => {
      patchItem(id, { phase: 'error', info: undefined, error: reason })
    },
    [patchItem],
  )

  const clear = useCallback(() => {
    if (checkingRef.current) return
    tokenRef.current += 1
    setItems([])
    setProgress(null)
    setMessage(null)
    setError(null)
  }, [])

  return {
    input,
    setInput,
    items,
    checking,
    progress,
    message,
    error,
    setMessage,
    setError,
    checkLinks,
    retryItem,
    removeItem,
    removeItems,
    failItem,
    clear,
  }
}
