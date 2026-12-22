import { Button } from '../shared/ui'
import type { DownloadKind } from '../shared/types'

export function DownloaderModeSwitch({
  mode,
  onChange,
}: {
  mode: DownloadKind
  onChange: (mode: DownloadKind) => void
}) {
  return (
    <div
      className="grid grid-cols-2 gap-2"
      role="group"
      aria-label="Downloader mode"
    >
      <Button
        variant={mode === 'audio' ? 'primary' : 'ghost'}
        className="w-full"
        aria-pressed={mode === 'audio'}
        onClick={() => onChange('audio')}
      >
        Audio downloader
      </Button>
      <Button
        variant={mode === 'video' ? 'primary' : 'ghost'}
        className="w-full"
        aria-pressed={mode === 'video'}
        onClick={() => onChange('video')}
      >
        Video downloader
      </Button>
    </div>
  )
}
