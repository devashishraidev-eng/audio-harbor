import { useState } from 'react'
import { errorMessage } from '../../shared/format'
import { api } from '../../shared/ipc'
import { Button } from '../../shared/ui'
import type { EngineStatus } from '../../shared/types'

export function EngineInfo({
  engine,
  onEnginePage,
  onEngineUpdated,
}: {
  engine: EngineStatus | null
  onEnginePage: (which: 'ytdlp' | 'ffmpeg') => void
  onEngineUpdated: () => void | Promise<void>
}) {
  const [updating, setUpdating] = useState(false)
  const [updateMessage, setUpdateMessage] = useState<string | null>(null)

  const updateYtdlp = async () => {
    setUpdating(true)
    setUpdateMessage(null)
    try {
      const status = await api.updateYtdlp()
      setUpdateMessage(
        `yt-dlp updated and verified${status.ytdlpVersion ? ` (${status.ytdlpVersion})` : ''}.`,
      )
      await onEngineUpdated()
    } catch (caught) {
      setUpdateMessage(errorMessage(caught))
    } finally {
      setUpdating(false)
    }
  }

  return (
    <div className="flex flex-col gap-3 rounded-lg border border-dashed border-line-strong bg-ink-soft p-3 text-[12.5px] text-muted sm:flex-row sm:items-start sm:justify-between">
      <div className="min-w-0">
        <strong className="text-xs uppercase tracking-[0.05em] text-paper">
          Engines
        </strong>
        <div className="mt-1">yt-dlp: {engine?.ytdlpVersion ?? 'not found'}</div>
        <div className="mt-0.5">
          ffmpeg (bundled): {engine?.ffmpegVersion ?? 'not found'}
        </div>
        <div
          className="mt-0.5 truncate text-[11px] text-faint"
          title={engine?.ffmpegPath ?? ''}
        >
          {engine?.ffmpegPath ?? ''}
        </div>
        {engine?.customFfmpeg ? (
          <div className="mt-1 text-[11px] text-warning" role="status">
            Custom ffmpeg path in use. AudioHarbor cannot verify its integrity.
          </div>
        ) : null}
        {updateMessage ? (
          <div className="mt-1 text-[11px] text-paper" role="status">
            {updateMessage}
          </div>
        ) : null}
      </div>
      <div className="flex w-full flex-col gap-2 sm:w-auto sm:flex-none">
        <Button
          variant="ghost"
          size="sm"
          className="w-full"
          onClick={() => void updateYtdlp()}
          disabled={updating}
        >
          {updating ? 'Updating yt-dlp…' : 'Update yt-dlp (verified)'}
        </Button>
        <Button
          variant="ghost"
          size="sm"
          className="w-full"
          onClick={() => onEnginePage('ytdlp')}
        >
          Open yt-dlp releases
        </Button>
        <p className="text-[10.5px] leading-snug text-faint">
          Downloads the latest yt-dlp, checks its published SHA-256, and keeps
          the bundled copy as fallback. ffmpeg updates still ship with
          AudioHarbor releases.
        </p>
      </div>
    </div>
  )
}
