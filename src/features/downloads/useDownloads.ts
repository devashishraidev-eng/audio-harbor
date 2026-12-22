import { useCallback, useEffect, useMemo, useReducer } from 'react'
import { Channel } from '@tauri-apps/api/core'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { errorMessage } from '../../shared/format'
import { api, onDownloadFinished } from '../../shared/ipc'
import { isTerminalStatus, type DownloadKind, type DownloadTask } from '../../shared/types'
import {
  EMPTY_DOWNLOADS,
  downloadsReducer,
} from './downloadsReducer'

export function useDownloads(desktop: boolean, onTerminal: () => void) {
  const [state, dispatch] = useReducer(downloadsReducer, EMPTY_DOWNLOADS)

  useEffect(() => {
    if (!desktop) return
    let alive = true
    let unlisten: UnlistenFn | undefined

    api
      .listTasks()
      .then((tasks) => {
        if (alive) dispatch({ type: 'hydrate', tasks })
      })
      .catch(() => {
        /* the first action will surface errors */
      })

    // Low-frequency terminal event: refreshes history and survives channel loss.
    onDownloadFinished((task) => {
      dispatch({ type: 'upsert', task })
      onTerminal()
    }).then((stop) => {
      if (alive) unlisten = stop
      else stop()
    })

    return () => {
      alive = false
      unlisten?.()
    }
  }, [desktop, onTerminal])

  const start = useCallback(
    async (
      url: string,
      kind: DownloadKind,
      formatId: string | undefined,
      quality: number | null,
      subtitleLang: string | null,
      outputDir: string,
      title: string | undefined,
      durationSecs: number | null,
    ) => {
      if (!desktop) return null

      // High-frequency progress goes over a channel, not the event system.
      const onEvent = new Channel<DownloadTask>()
      onEvent.onmessage = (task) => dispatch({ type: 'upsert', task })

      try {
        const task = await api.startDownload(
          url,
          kind,
          formatId,
          quality,
          subtitleLang,
          outputDir,
          title,
          durationSecs,
          onEvent,
        )
        dispatch({ type: 'upsert', task })
        return task
      } catch (caught) {
        dispatch({
          type: 'upsert',
          task: failedTask(url, kind, title, errorMessage(caught)),
        })
        return null
      }
    },
    [desktop],
  )

  const cancel = useCallback(
    async (id: string) => {
      try {
        await api.cancelDownload(id)
      } catch {
        /* the terminal event reports the outcome */
      }
    },
    [],
  )

  const tasks = useMemo(
    () => state.order.map((id) => state.byId[id]),
    [state],
  )

  return {
    tasks,
    activeCount: tasks.filter((task) => !isTerminalStatus(task.status)).length,
    start,
    cancel,
  }
}

let fallbackId = 0

function failedTask(
  url: string,
  kind: DownloadKind,
  title: string | undefined,
  message: string,
): DownloadTask {
  fallbackId += 1
  return {
    id: `local-${Date.now()}-${fallbackId}`,
    url,
    title: title || url,
    kind,
    status: 'failed',
    percent: 0,
    speed: null,
    eta: null,
    downloadedBytes: null,
    totalBytes: null,
    path: null,
    error: message,
    createdAt: Date.now(),
  }
}
