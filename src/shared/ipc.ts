import { Channel, invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type {
  DownloadKind,
  DownloadTask,
  EngineStatus,
  FreeUsage,
  LicenseStatus,
  MediaInfo,
  PlaylistInfo,
  Settings,
} from './types'

export const isTauri = (): boolean =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export const api = {
  engineStatus: () => invoke<EngineStatus>('get_engine_status'),
  updateYtdlp: () => invoke<EngineStatus>('update_ytdlp'),
  getSettings: () => invoke<Settings>('get_settings'),
  setSettings: (settings: Settings) =>
    invoke<Settings>('set_settings', { settings }),
  getFreeUsage: () => invoke<FreeUsage>('get_free_usage'),
  chooseDownloadDir: () => invoke<string | null>('choose_download_dir'),
  getLicenseStatus: () => invoke<LicenseStatus>('get_license_status'),
  activateLicense: (licenseKey: string) =>
    invoke<LicenseStatus>('activate_license', { licenseKey }),
  validateLicense: () => invoke<LicenseStatus>('validate_license'),
  deactivateLicense: () => invoke<LicenseStatus>('deactivate_license'),
  openCheckoutUrl: (url: string) =>
    invoke<void>('open_checkout_url', { url }),
  openSourceUrl: (url: string) =>
    invoke<void>('open_source_url', { url }),
  probe: (url: string) => invoke<MediaInfo>('probe_url', { url }),
  probePlaylist: (url: string) => invoke<PlaylistInfo>('probe_playlist', { url }),
  startDownload: (
    url: string,
    kind: DownloadKind,
    formatId: string | undefined,
    quality: number | null,
    subtitleLang: string | null,
    outputDir: string,
    title: string | undefined,
    durationSecs: number | null,
    onEvent: Channel<DownloadTask>,
  ) =>
    invoke<DownloadTask>('start_download', {
      url,
      kind,
      formatId: formatId ?? null,
      quality,
      subtitleLang,
      outputDir,
      title: title ?? null,
      durationSecs,
      onEvent,
    }),
  cancelDownload: (id: string) => invoke<void>('cancel_download', { id }),
  listTasks: () => invoke<DownloadTask[]>('list_tasks'),
  listHistory: () => invoke<DownloadTask[]>('list_history'),
  clearHistory: () => invoke<void>('clear_history'),
  revealPath: (path: string) => invoke<void>('reveal_path', { path }),
  openDownloadDir: () => invoke<void>('open_download_dir'),
  openEnginePage: (which: 'ytdlp' | 'ffmpeg') =>
    invoke<void>('open_engine_page', { which }),
}

/**
 * Terminal-only event. High-frequency progress travels over a Channel, which
 * Tauri documents as the fast path for streaming download progress.
 */
export function onDownloadFinished(
  callback: (task: DownloadTask) => void,
): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<DownloadTask>('download://finished', (event) =>
    callback(event.payload),
  )
}
