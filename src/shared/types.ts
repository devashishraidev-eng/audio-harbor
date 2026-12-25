export type TaskStatus =
  | 'queued'
  | 'downloading'
  | 'extracting'
  | 'completed'
  | 'cancelled'
  | 'failed'

export type DownloadKind = 'audio' | 'video'

export interface VideoInfo {
  formatId: string
  label: string
  ext: string
  height?: number | null
  fps?: number | null
  filesize?: number | null
  hasAudio: boolean
  availableHeights: number[]
  subtitleLang?: string | null
}

export interface MediaInfo {
  url: string
  title: string
  uploader?: string | null
  durationSecs?: number | null
  thumbnail?: string | null
  extractor?: string | null
  webpageUrl: string
  formatId: string
  formatLabel: string
  ext: string
  acodec?: string | null
  abr?: number | null
  filesize?: number | null
  video?: VideoInfo | null
}

export interface DownloadTask {
  id: string
  url: string
  title: string
  kind: DownloadKind
  status: TaskStatus
  percent: number
  speed?: string | null
  eta?: string | null
  downloadedBytes?: number | null
  totalBytes?: number | null
  path?: string | null
  error?: string | null
  createdAt: number
}

export interface Settings {
  downloadDir: string
  concurrency: number
  filenameTemplate: string
  ffmpegPath?: string | null
  embedMetadata: boolean
  maxFileSizeMb: number
  maxDurationMinutes: number
}

export interface EngineStatus {
  ytdlpVersion?: string | null
  ffmpegVersion?: string | null
  ffmpegPath?: string | null
  ffprobePath?: string | null
  customFfmpeg: boolean
  ready: boolean
  problem?: string | null
}

export interface FreeUsage {
  used: number
  limit: number
  remaining: number
  unlimited: boolean
}

export interface LicenseStatus {
  unlimited: boolean
  activated: boolean
  valid: boolean
  plan?: string | null
  productId?: string | null
  lastValidatedAt?: number | null
  grace: boolean
  message?: string | null
}

export const isTerminalStatus = (status: TaskStatus): boolean =>
  status === 'completed' || status === 'cancelled' || status === 'failed'

export interface PlaylistEntry {
  url: string
  title: string
  uploader?: string | null
  durationSecs?: number | null
  extractor?: string | null
}

export interface PlaylistInfo {
  isPlaylist: boolean
  title?: string | null
  uploader?: string | null
  total: number
  truncated: boolean
  entries: PlaylistEntry[]
}
