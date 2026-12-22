import { useState } from 'react'
import { errorMessage } from '../../shared/format'
import { api } from '../../shared/ipc'
import { Button } from '../../shared/ui'
import type { DownloadKind, MediaInfo } from '../../shared/types'

export function ProbeActions({
  info,
  kind,
  quality,
  onDownload,
  busy,
}: {
  info: MediaInfo
  kind: DownloadKind
  quality: number | null
  onDownload: () => void
  busy: boolean
}) {
  const unavailable = kind === 'video' && !info.video
  const [openError, setOpenError] = useState<string | null>(null)

  const openSource = () => {
    setOpenError(null)
    void api.openSourceUrl(info.webpageUrl).catch((caught) => {
      setOpenError(errorMessage(caught))
    })
  }

  return (
    <div className="mt-1 flex flex-col gap-2 sm:flex-row sm:flex-wrap">
      <Button
        variant="primary"
        className="w-full sm:w-auto"
        onClick={onDownload}
        disabled={busy || unavailable}
      >
        {busy
          ? 'Starting…'
          : kind === 'video'
            ? `Download ${quality ? `${quality}p` : 'best'}`
            : 'Download audio'}
      </Button>
      {info.webpageUrl ? (
        <Button
          className="w-full sm:w-auto"
          onClick={openSource}
        >
          Open source page
        </Button>
      ) : null}
      {openError ? (
        <p className="w-full text-[11px] text-danger" role="alert">
          {openError}
        </p>
      ) : null}
      <p className="w-full text-[11px] text-faint">
        You will choose where to save next.
      </p>
    </div>
  )
}
