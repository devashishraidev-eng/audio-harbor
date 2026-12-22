import { useCallback, useEffect, useState } from 'react'
import { errorMessage } from '../../shared/format'
import { api } from '../../shared/ipc'
import type { DownloadTask } from '../../shared/types'

export function useLibrary(desktop: boolean) {
  const [items, setItems] = useState<DownloadTask[]>([])
  const [error, setError] = useState<string | null>(null)

  const refresh = useCallback(async () => {
    if (!desktop) return
    try {
      setItems(await api.listHistory())
    } catch (caught) {
      setError(errorMessage(caught))
    }
  }, [desktop])

  useEffect(() => {
    void refresh()
  }, [refresh])

  const clear = useCallback(async () => {
    try {
      await api.clearHistory()
      setItems([])
    } catch (caught) {
      setError(errorMessage(caught))
    }
  }, [])

  return { items, refresh, clear, error }
}
