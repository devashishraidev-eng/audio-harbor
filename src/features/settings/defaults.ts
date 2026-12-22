import type { Settings } from '../../shared/types'

export const FALLBACK_SETTINGS: Settings = {
  downloadDir: '',
  concurrency: 2,
  filenameTemplate: '%(title)s [%(id)s].%(ext)s',
  ffmpegPath: null,
  embedMetadata: true,
  maxFileSizeMb: 16384,
  maxDurationMinutes: 360,
}
