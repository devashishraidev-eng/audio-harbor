import { Button } from '../../shared/ui'
import type { VideoInfo } from '../../shared/types'

const TIERS = [2160, 1440, 1080, 720] as const

export function defaultVideoQuality(video: VideoInfo): number | null {
  return TIERS.find((tier) => video.availableHeights.includes(tier)) ?? null
}

export function VideoQualityPicker({
  video,
  quality,
  onChange,
}: {
  video: VideoInfo
  quality: number | null
  onChange: (quality: number | null) => void
}) {
  const heights = new Set(video.availableHeights)
  const hasTier = TIERS.some((tier) => heights.has(tier))

  return (
    <div className="flex flex-col gap-2">
      <div
        className="flex flex-wrap gap-2"
        role="group"
        aria-label="Video quality"
      >
        {TIERS.map((tier) => {
          const available = heights.has(tier)
          return (
            <Button
              key={tier}
              variant={quality === tier ? 'primary' : 'ghost'}
              size="sm"
              className="flex-1 basis-[calc(50%-0.25rem)] sm:flex-none sm:basis-auto"
              aria-pressed={quality === tier}
              disabled={!available}
              title={available ? undefined : `${tier}p is not available`}
              onClick={() => onChange(tier)}
            >
              {tier}p
            </Button>
          )
        })}
        {!hasTier ? (
          <Button
            variant={quality === null ? 'primary' : 'ghost'}
            size="sm"
            className="flex-1 sm:flex-none"
            aria-pressed={quality === null}
            onClick={() => onChange(null)}
          >
            Best
          </Button>
        ) : null}
      </div>
      <p className="text-[11px] text-faint">
        {video.subtitleLang
          ? `Subtitles · ${video.subtitleLang} will be saved when available.`
          : 'This source does not offer subtitles.'}
      </p>
    </div>
  )
}
