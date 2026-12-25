import { useCallback, useEffect, useRef, useState } from 'react'
import { errorMessage } from '../../shared/format'
import { api } from '../../shared/ipc'
import type { PlaylistInfo } from '../../shared/types'
import {
  MAX_PLAYLIST_ITEMS,
  playlistItemsFromInfo,
  type PlaylistItem,
} from './playlist'

export interface PlaylistProgress {
  current: number
  total: number
}

export function usePlaylist(desktop: boolean) {
  const [items, setItems] = useState<PlaylistItem[]>([])
  const [checking, setChecking] = useState(false)
  const [progress, setProgress] = useState<PlaylistProgress | null>(null)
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
    (id: string, patch: Partial<PlaylistItem>) => {
      setItems((previous) =>
        previous.map((item) =>
          item.id === id ? { ...item, ...patch } : item,
        ),
      )
    },
    [],
  )

  const probeInto = useCallback(
    async (item: PlaylistItem, token: number) => {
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

  const loadPlaylist = useCallback(
    async (playlist: PlaylistInfo) => {
      if (!desktop) {
        setError('Open the desktop app to read and download links.')
        return
      }

      const { items: initial, duplicates, overLimit } =
        playlistItemsFromInfo(playlist)
      const notes: string[] = []
      if (duplicates > 0) {
        notes.push(
          `${duplicates} duplicate entr${duplicates === 1 ? 'y' : 'ies'} skipped.`,
        )
      }
      if (overLimit > 0) {
        notes.push(
          `Only the first ${MAX_PLAYLIST_ITEMS} entries are shown; ${overLimit} skipped.`,
        )
      }
      if (playlist.truncated) {
        notes.push(
          `Playlist has ${playlist.total} entries; showing the first ${initial.length}.`,
        )
      }

      setError(null)
      setMessage(notes.length > 0 ? notes.join(' ') : null)
      setItems(initial)
      if (initial.length === 0) {
        setChecking(false)
        checkingRef.current = false
        setProgress(null)
        setError('This playlist has no downloadable entries.')
        return
      }

      setChecking(true)
      checkingRef.current = true
      const token = tokenRef.current + 1
      tokenRef.current = token
      for (let index = 0; index < initial.length; index += 1) {
        if (tokenRef.current !== token) break
        const item = initial[index]
        setProgress({ current: index + 1, total: initial.length })
        patchItem(item.id, { phase: 'probing' })
        await probeInto(item, token)
      }
      if (tokenRef.current === token) {
        setChecking(false)
        checkingRef.current = false
        setProgress(null)
      }
    },
    [desktop, patchItem, probeInto],
  )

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

  const toggleSelected = useCallback(
    (id: string) => {
      if (checkingRef.current) return
      setItems((previous) =>
        previous.map((item) =>
          item.id === id ? { ...item, selected: !item.selected } : item,
        ),
      )
    },
    [],
  )

  const setAllSelected = useCallback(
    (selected: boolean) => {
      if (checkingRef.current) return
      setItems((previous) => previous.map((item) => ({ ...item, selected })))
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
    tokenRef.current += 1
    checkingRef.current = false
    setItems([])
    setProgress(null)
    setMessage(null)
    setError(null)
    setChecking(false)
  }, [])

  return {
    items,
    checking,
    progress,
    message,
    error,
    setError,
    loadPlaylist,
    retryItem,
    toggleSelected,
    setAllSelected,
    removeItems,
    failItem,
    clear,
  }
}

export type PlaylistController = ReturnType<typeof usePlaylist>
