import { useCallback, useEffect, useState } from 'react'
import { errorMessage } from '../../shared/format'
import { api } from '../../shared/ipc'
import type { Settings } from '../../shared/types'
import { FALLBACK_SETTINGS } from './defaults'

export function useSettings(desktop: boolean) {
  const [settings, setSettings] = useState<Settings | null>(null)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!desktop) {
      setSettings(FALLBACK_SETTINGS)
      return
    }

    let alive = true
    api
      .getSettings()
      .then((loaded) => {
        if (alive) setSettings(loaded)
      })
      .catch((caught) => {
        if (alive) setError(errorMessage(caught))
      })

    return () => {
      alive = false
    }
  }, [desktop])

  const save = useCallback(async (next: Settings) => {
    setSaving(true)
    setError(null)
    try {
      setSettings(await api.setSettings(next))
      return true
    } catch (caught) {
      setError(errorMessage(caught))
      return false
    } finally {
      setSaving(false)
    }
  }, [])

  const openDir = useCallback(async () => {
    try {
      await api.openDownloadDir()
    } catch (caught) {
      setError(errorMessage(caught))
    }
  }, [])

  const openEnginePage = useCallback(async (which: 'ytdlp' | 'ffmpeg') => {
    try {
      await api.openEnginePage(which)
    } catch (caught) {
      setError(errorMessage(caught))
    }
  }, [])

  return { settings, saving, error, save, openDir, openEnginePage }
}
