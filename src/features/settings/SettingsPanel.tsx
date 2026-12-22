import { useState } from 'react'
import { Button } from '../../shared/ui'
import type { EngineStatus, Settings } from '../../shared/types'
import { EngineInfo } from './EngineInfo'
import { SettingsActions } from './SettingsActions'
import { SettingsFields } from './SettingsFields'

export function SettingsPanel({
  settings,
  engine,
  saving,
  onSave,
  onClose,
  onOpenDir,
  onEnginePage,
  onEngineUpdated,
}: {
  settings: Settings
  engine: EngineStatus | null
  saving: boolean
  onSave: (next: Settings) => void
  onClose: () => void
  onOpenDir: () => void
  onEnginePage: (which: 'ytdlp' | 'ffmpeg') => void
  onEngineUpdated: () => void | Promise<void>
}) {
  const [draft, setDraft] = useState<Settings>(settings)
  const update = (patch: Partial<Settings>) =>
    setDraft((current) => ({ ...current, ...patch }))

  return (
    <section
      className="flex flex-col gap-4 rounded-card border border-line-strong bg-panel p-4 shadow-card sm:p-5"
      aria-label="Settings"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-base font-semibold">Settings</h2>
        <Button variant="ghost" size="sm" onClick={onClose}>
          Close
        </Button>
      </div>

      <SettingsFields draft={draft} onChange={update} onOpenDir={onOpenDir} />
      <EngineInfo
        engine={engine}
        onEnginePage={onEnginePage}
        onEngineUpdated={onEngineUpdated}
      />
      <SettingsActions saving={saving} onSave={() => onSave(draft)} />
    </section>
  )
}
