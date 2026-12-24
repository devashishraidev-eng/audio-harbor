import { useCallback, useState } from 'react'
import { useDownloads } from '../features/downloads'
import { useEngineStatus } from '../features/engine'
import { useLibrary } from '../features/library'
import { useLicense } from '../features/license'
import { defaultVideoQuality, useProbe } from '../features/probe'
import { useSettings } from '../features/settings'
import { useFreeUsage } from '../features/usage'
import { useReveal } from '../shared/hooks/useReveal'
import { errorMessage } from '../shared/format'
import { api, isTauri } from '../shared/ipc'
import type { DownloadKind, MediaInfo, Settings } from '../shared/types'

export function useHomeController() {
  const desktop = isTauri()
  const library = useLibrary(desktop)
  const downloads = useDownloads(desktop, library.refresh)
  const probe = useProbe(desktop)
  const settings = useSettings(desktop)
  const engine = useEngineStatus(desktop)
  const usage = useFreeUsage(desktop)
  const license = useLicense(desktop)
  const reveal = useReveal()

  const [settingsOpen, setSettingsOpen] = useState(false)
  const [starting, setStarting] = useState(false)
  const [actionError, setActionError] = useState<string | null>(null)

  const { info, clear } = probe
  const startDownload = useCallback(
    async (kind: DownloadKind, quality: number | null) => {
      if (!info) return
      if (kind === 'video' && !info.video) return
      setStarting(true)
      setActionError(null)
      try {
        const outputDir = await api.chooseDownloadDir()
        if (!outputDir) return

        const task = await downloads.start(
          info.url,
          kind,
          kind === 'audio' ? info.formatId : undefined,
          kind === 'video' ? quality : null,
          kind === 'video' ? (info.video?.subtitleLang ?? null) : null,
          outputDir,
          info.title,
          info.durationSecs ?? null,
        )
        if (task) clear()
      } catch (caught) {
        setActionError(errorMessage(caught))
      } finally {
        setStarting(false)
      }
    },
    [info, clear, downloads.start],
  )

  const startQueuedDownload = useCallback(
    async (info: MediaInfo, kind: DownloadKind, outputDir: string) => {
      const quality =
        kind === 'video' && info.video
          ? defaultVideoQuality(info.video)
          : null
      return downloads.start(
        info.url,
        kind,
        kind === 'audio' ? info.formatId : undefined,
        kind === 'video' ? quality : null,
        kind === 'video' ? (info.video?.subtitleLang ?? null) : null,
        outputDir,
        info.title,
        info.durationSecs ?? null,
      )
    },
    [downloads.start],
  )

  const saveSettings = useCallback(
    async (next: Settings) => {
      if (await settings.save(next)) setSettingsOpen(false)
    },
    [settings.save],
  )

  const toggleSettings = useCallback(
    () => setSettingsOpen((open) => !open),
    [],
  )
  const closeSettings = useCallback(() => setSettingsOpen(false), [])

  const error =
    actionError ??
    probe.error ??
    engine.error ??
    library.error ??
    license.error ??
    reveal.error ??
    settings.error

  return {
    desktop,
    engine: engine.engine,
    refreshEngine: engine.refresh,
    library,
    downloads,
    probe,
    settings,
    usage: usage.usage,
    license,
    reveal: reveal.reveal,
    starting,
    settingsOpen,
    toggleSettings,
    closeSettings,
    startDownload,
    startQueuedDownload,
    saveSettings,
    error,
  }
}
