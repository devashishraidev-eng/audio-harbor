import { useCallback, useEffect, useState } from 'react'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { api, onDownloadFinished } from '../../shared/ipc'
import type { FreeUsage } from '../../shared/types'

export function useFreeUsage(desktop: boolean) {
  const [usage, setUsage] = useState<FreeUsage | null>(null)

  const refresh = useCallback(async () => {
    try {
      setUsage(await api.getFreeUsage())
    } catch {
      /* soft display only; the next terminal event retries */
    }
  }, [])

  useEffect(() => {
    if (!desktop) return
    let alive = true
    let unlisten: UnlistenFn | undefined

    api
      .getFreeUsage()
      .then((value) => {
        if (alive) setUsage(value)
      })
      .catch(() => {
        /* hide the note rather than block anything */
      })

    // The count changes only when a download finishes, so refresh there.
    onDownloadFinished(() => {
      void refresh()
    }).then((stop) => {
      if (alive) unlisten = stop
      else stop()
    })

    return () => {
      alive = false
      unlisten?.()
    }
  }, [desktop, refresh])

  return { usage, refresh }
}
