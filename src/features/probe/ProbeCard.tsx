import { memo, useEffect, useState } from 'react'
import type { DownloadKind, MediaInfo } from '../../shared/types'
import { Notice } from '../../shared/ui'
import { ProbeActions } from './ProbeActions'
import { ProbeFacts } from './ProbeFacts'
import { ProbeThumb } from './ProbeThumb'
import {
  VideoQualityPicker,
  defaultVideoQuality,
} from './VideoQualityPicker'

export const ProbeCard = memo(function ProbeCard({
  info,
  kind,
  onDownload,
  busy,
}: {
  info: MediaInfo
  kind: DownloadKind
  onDownload: (kind: DownloadKind, quality: number | null) => void
  busy: boolean
}) {
  const [quality, setQuality] = useState<number | null>(
    info.video ? defaultVideoQuality(info.video) : null,
  )

  useEffect(() => {
    setQuality(info.video ? defaultVideoQuality(info.video) : null)
  }, [info.url, info.video])

  return (
    <section
      className="flex flex-col gap-4 rounded-card border border-line bg-linear-to-b from-panel to-ink-soft p-4 shadow-card sm:gap-5 sm:p-5 md:flex-row"
      aria-label="Media details"
    >
      <ProbeThumb thumbnail={info.thumbnail} title={info.title} />
      <div className="flex min-w-0 flex-col gap-3">
        <ProbeFacts info={info} kind={kind} />

        {kind === 'video' ? (
          info.video ? (
            <VideoQualityPicker
              video={info.video}
              quality={quality}
              onChange={setQuality}
            />
          ) : (
            <Notice>This link has no video stream.</Notice>
          )
        ) : null}

        <ProbeActions
          info={info}
          kind={kind}
          quality={quality}
          onDownload={() => onDownload(kind, quality)}
          busy={busy}
        />
      </div>
    </section>
  )
})