import { useCallback, useEffect, useState } from 'react'
import { errorMessage } from '../../shared/format'
import { api } from '../../shared/ipc'
import type { LicenseStatus } from '../../shared/types'

export function useLicense(desktop: boolean) {
  const [status, setStatus] = useState<LicenseStatus | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const refresh = useCallback(async () => {
    if (!desktop) return
    try {
      setStatus(await api.getLicenseStatus())
    } catch {
      /* status panel will stay hidden; downloads still report license errors */
    }
  }, [desktop])

  const validate = useCallback(async () => {
    if (!desktop) return
    try {
      setStatus(await api.validateLicense())
    } catch (caught) {
      setError(errorMessage(caught))
    }
  }, [desktop])

  useEffect(() => {
    if (!desktop) return
    let alive = true
    api
      .getLicenseStatus()
      .then((initial) => {
        if (!alive) return
        setStatus(initial)
        if (initial.activated && !initial.unlimited) {
          return api.validateLicense().then((verified) => {
            if (alive) setStatus(verified)
          })
        }
      })
      .catch(() => {
        /* the License panel is optional until the user opens it */
      })
    return () => {
      alive = false
    }
  }, [desktop])

  const activate = useCallback(
    async (licenseKey: string) => {
      setBusy(true)
      setError(null)
      try {
        const next = await api.activateLicense(licenseKey.trim())
        setStatus(next)
        return next.valid
      } catch (caught) {
        setError(errorMessage(caught))
        return false
      } finally {
        setBusy(false)
      }
    },
    [],
  )

  const deactivate = useCallback(async () => {
    setBusy(true)
    setError(null)
    try {
      setStatus(await api.deactivateLicense())
      return true
    } catch (caught) {
      setError(errorMessage(caught))
      return false
    } finally {
      setBusy(false)
    }
  }, [])

  return { status, error, busy, refresh, validate, activate, deactivate }
}
