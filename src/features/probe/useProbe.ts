import { useCallback, useRef, useState } from 'react'
import { errorMessage } from '../../shared/format'
import { api } from '../../shared/ipc'
import type { MediaInfo, PlaylistInfo } from '../../shared/types'

export function useProbe(desktop: boolean) {
  const [url, setUrl] = useState('')
  const [info, setInfo] = useState<MediaInfo | null>(null)
  const [playlist, setPlaylist] = useState<PlaylistInfo | null>(null)
  const [probing, setProbing] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const inFlight = useRef(false)

  const probeUrl = useCallback(
    async (value: string) => {
      if (inFlight.current) return

      const trimmed = value.trim()
      if (!trimmed) {
        setError('Paste a link first.')
        return
      }
      if (!desktop) {
        setError('Open the desktop app to read and download links.')
        return
      }

      inFlight.current = true
      setError(null)
      setInfo(null)
      setPlaylist(null)
      setProbing(true)
      try {
        let playlistInfo: PlaylistInfo | null = null
        try {
          playlistInfo = await api.probePlaylist(trimmed)
        } catch {
          playlistInfo = null
        }
        if (playlistInfo?.isPlaylist) {
          if (playlistInfo.entries.length === 0) {
            setError('This playlist has no downloadable entries.')
          } else {
            setPlaylist(playlistInfo)
          }
        } else {
          setInfo(await api.probe(trimmed))
        }
      } catch (caught) {
        setError(errorMessage(caught))
      } finally {
        inFlight.current = false
        setProbing(false)
      }
    },
    [desktop],
  )

  const submit = useCallback(() => {
    void probeUrl(url)
  }, [probeUrl, url])

  const load = useCallback(
    (value: string) => {
      setUrl(value)
      void probeUrl(value)
    },
    [probeUrl],
  )

  const clear = useCallback(() => {
    setInfo(null)
    setPlaylist(null)
  }, [])

  return {
    url,
    setUrl,
    info,
    playlist,
    probing,
    error,
    submit,
    load,
    clear,
  }
}
