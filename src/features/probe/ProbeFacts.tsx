import { formatBytes, formatDuration } from '../../shared/format'
import { Chip } from '../../shared/ui'
import type { DownloadKind, MediaInfo } from '../../shared/types'

export function ProbeFacts({
  info,
  kind,
}: {
  info: MediaInfo
  kind: DownloadKind
}) {
  const video = kind === 'video' ? info.video : null

  return (
    <>
      <div className="text-[11px] uppercase tracking-[0.06em] text-muted sm:text-xs">
        {info.extractor ?? 'source'}
        {info.uploader ? ` · ${info.uploader}` : ''}
        {info.durationSecs ? ` · ${formatDuration(info.durationSecs)}` : ''}
      </div>

      <h2 className="text-lg leading-snug font-semibold tracking-tight sm:text-[19px]">
        {info.title}
      </h2>

      <div className="flex flex-wrap gap-1.5">
        {video ? (
          <>
            <Chip tone="accent">
              Video · {video.height ? `${video.height}p` : 'best'}
            </Chip>
            {video.fps ? <Chip>{video.fps.toFixed(0)} fps</Chip> : null}
            <Chip>{video.ext.toUpperCase()}</Chip>
            <Chip>≈ {formatBytes(video.filesize)}</Chip>
            {video.subtitleLang ? (
              <Chip>Subtitles · {video.subtitleLang}</Chip>
            ) : null}
          </>
        ) : (
          <>
            <Chip tone="accent">MP3 · 320 kbps</Chip>
            <Chip>stereo · 44.1 kHz</Chip>
            <Chip>≈ {formatBytes(info.filesize)}</Chip>
            {info.ext ? (
              <Chip>
                source: {info.ext.toUpperCase()}
                {info.abr ? ` · ${Math.round(info.abr)} kbps` : ''}
              </Chip>
            ) : null}
          </>
        )}
      </div>

      {video ? (
        <>
          <p className="text-[12px] text-muted sm:text-[12.5px]">
            Downloads bestvideo + bestaudio and merges them without
            re-encoding.
          </p>
          <p className="text-[11px] text-faint">{video.label}</p>
        </>
      ) : (
        <p className="text-[12px] text-muted sm:text-[12.5px]">
          Converts the best source stream with ffmpeg to MP3 320 kbps, stereo,
          44.1 kHz.
        </p>
      )}
    </>
  )
}
