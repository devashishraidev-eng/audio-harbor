import { lazy } from 'react'

export const LazySettingsPanel = lazy(() =>
  import('./SettingsPanel').then((module) => ({
    default: module.SettingsPanel,
  })),
)
