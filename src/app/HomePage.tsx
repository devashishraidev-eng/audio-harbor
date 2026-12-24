import { Suspense, useEffect, useRef, useState } from 'react'
import { BatchPanel } from '../features/batch'
import { DownloadPanel } from '../features/downloads'
import { LicensePanel } from '../features/license'
import { LibraryPanel } from '../features/library'
import { PasteForm, ProbeCard } from '../features/probe'
import { LazySettingsPanel } from '../features/settings'
import { FreeUsageNote } from '../features/usage'
import { Alert, Notice } from '../shared/ui'
import type { DownloadKind } from '../shared/types'
import { DownloaderModeSwitch } from './DownloaderModeSwitch'
import { HomeHeader } from './HomeHeader'
import { InputModeSwitch, type InputMode } from './InputModeSwitch'
import { useHomeController } from './useHomeController'

export function HomePage() {
  const controller = useHomeController()
  const inputRef = useRef<HTMLInputElement>(null)
  const [mode, setMode] = useState<DownloadKind>('audio')
  const [inputMode, setInputMode] = useState<InputMode>('single')
  const [licenseOpen, setLicenseOpen] = useState(false)
  const { probe, settings } = controller
  const showSettings = controller.usage?.unlimited ?? false
  const showLicense = Boolean(controller.usage) && !showSettings
  const exhausted =
    showLicense &&
    (controller.usage?.remaining ?? 1) <= 0 &&
    !(controller.license.status?.valid ?? false)
  const licenseVisible = showLicense && licenseOpen

  useEffect(() => {
    if (exhausted) setLicenseOpen(true)
  }, [exhausted])

  const redownload = (url: string) => {
    setInputMode('single')
    probe.load(url)
    window.setTimeout(() => inputRef.current?.focus(), 0)
  }

  return (
    <main className="mx-auto flex w-full max-w-[980px] flex-col gap-4 px-4 pt-6 pb-10 sm:gap-5 sm:px-6 sm:pt-9 sm:pb-16">
      <HomeHeader
        settingsOpen={controller.settingsOpen}
        showSettings={showSettings}
        licenseOpen={licenseVisible}
        showLicense={showLicense}
        onToggleSettings={controller.toggleSettings}
        onToggleLicense={() => setLicenseOpen((open) => !open)}
      />

      <DownloaderModeSwitch mode={mode} onChange={setMode} />
      <InputModeSwitch mode={inputMode} onChange={setInputMode} />

      {!controller.desktop ? (
        <Notice>
          This is the browser preview. Run{' '}
          <code className="rounded bg-amber-soft px-1 py-px text-amber">
            npm run desktop
          </code>{' '}
          to use the real yt-dlp + ffmpeg engine.
        </Notice>
      ) : null}

      {inputMode === 'single' ? (
        <PasteForm
          url={probe.url}
          onUrlChange={probe.setUrl}
          onSubmit={probe.submit}
          busy={probe.probing}
          inputRef={inputRef}
          placeholder={
            mode === 'video'
              ? 'Paste a YouTube, X/Twitter, or Instagram video link…'
              : 'Paste a video, track, or podcast link…'
          }
        />
      ) : null}

      {controller.desktop ? (
        <FreeUsageNote usage={controller.usage} />
      ) : null}

      {licenseVisible ? (
        <LicensePanel
          status={controller.license.status}
          error={controller.license.error}
          busy={controller.license.busy}
          onActivate={controller.license.activate}
          onDeactivate={controller.license.deactivate}
          onValidate={() => void controller.license.validate()}
          onClose={() => setLicenseOpen(false)}
        />
      ) : null}

      {controller.error ? <Alert>{controller.error}</Alert> : null}

      {inputMode === 'single' ? (
        <>
          {probe.probing ? (
            <div className="pl-0.5 text-[13px] text-muted">
              Reading media info…
            </div>
          ) : null}

          {probe.info ? (
            <ProbeCard
              info={probe.info}
              kind={mode}
              onDownload={controller.startDownload}
              busy={controller.starting}
            />
          ) : null}
        </>
      ) : (
        <BatchPanel
          kind={mode}
          desktop={controller.desktop}
          usage={controller.usage}
          licenseValid={Boolean(controller.license.status?.valid)}
          activeCount={controller.downloads.activeCount}
          onStartItem={controller.startQueuedDownload}
          onOpenLicense={() => setLicenseOpen(true)}
        />
      )}

      {showSettings && controller.settingsOpen && settings.settings ? (
        <Suspense fallback={null}>
          <LazySettingsPanel
            settings={settings.settings}
            engine={controller.engine}
            saving={settings.saving}
            onSave={controller.saveSettings}
            onClose={controller.closeSettings}
            onOpenDir={settings.openDir}
            onEnginePage={settings.openEnginePage}
            onEngineUpdated={controller.refreshEngine}
          />
        </Suspense>
      ) : null}

      <DownloadPanel
        tasks={controller.downloads.tasks}
        activeCount={controller.downloads.activeCount}
        onCancel={controller.downloads.cancel}
        onReveal={controller.reveal}
      />

      <LibraryPanel
        items={controller.library.items}
        onReveal={controller.reveal}
        onRedownload={redownload}
        onClear={controller.library.clear}
      />
    </main>
  )
}
