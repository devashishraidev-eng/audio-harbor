import { Button } from '../shared/ui'
import { Brand } from './Brand'

export function HomeHeader({
  settingsOpen,
  showSettings,
  licenseOpen,
  showLicense,
  onToggleSettings,
  onToggleLicense,
}: {
  settingsOpen: boolean
  showSettings: boolean
  licenseOpen: boolean
  showLicense: boolean
  onToggleSettings: () => void
  onToggleLicense: () => void
}) {
  return (
    <header className="flex items-center justify-between gap-3">
      <Brand />
      <div className="flex shrink-0 items-center gap-2">
        {showLicense ? (
          <Button
            variant="ghost"
            className="shrink-0"
            onClick={onToggleLicense}
            aria-expanded={licenseOpen}
          >
            {licenseOpen ? 'Close' : 'License'}
          </Button>
        ) : null}
        {showSettings ? (
          <Button
            variant="ghost"
            className="shrink-0"
            onClick={onToggleSettings}
            aria-expanded={settingsOpen}
          >
            Settings
          </Button>
        ) : null}
      </div>
    </header>
  )
}
