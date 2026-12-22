import { useCallback, useEffect, useState } from 'react'
import { errorMessage } from '../../shared/format'
import { api } from '../../shared/ipc'
import type { EngineStatus } from '../../shared/types'

export function useEngineStatus(desktop: boolean) {
  const [engine, setEngine] = useState<EngineStatus | null>(null)
  const [error, setError] = useState<string | null>(null)

  const refresh = useCallback(async () => {
    if (!desktop) {
      setEngine({
        ready: false,
        customFfmpeg: false,
        problem: 'Browser preview — run the desktop app to download',
      })
      return
    }
    try {
      setEngine(await api.engineStatus())
      setError(null)
    } catch (caught) {
      setError(errorMessage(caught))
    }
  }, [desktop])

  useEffect(() => {
    void refresh()
  }, [refresh])

  return { engine, error, refresh }
}
