import { useState } from 'react'
import { errorMessage } from '../../shared/format'
import { api } from '../../shared/ipc'
import type { LicenseStatus } from '../../shared/types'
import { Alert, Button, Notice, TextInput } from '../../shared/ui'
import { PLANS } from './plans'

export function LicensePanel({
  status,
  error,
  busy,
  onActivate,
  onDeactivate,
  onValidate,
  onClose,
}: {
  status: LicenseStatus | null
  error: string | null
  busy: boolean
  onActivate: (key: string) => Promise<boolean>
  onDeactivate: () => Promise<boolean>
  onValidate: () => void
  onClose?: () => void
}) {
  const [key, setKey] = useState('')
  const [checkoutError, setCheckoutError] = useState<string | null>(null)
  const unlimited = status?.unlimited ?? false
  const activated = status?.activated ?? false
  const valid = status?.valid ?? false

  const activate = async () => {
    if (!key.trim() || busy) return
    if (await onActivate(key)) setKey('')
  }

  const openCheckout = async (url: string) => {
    setCheckoutError(null)
    try {
      await api.openCheckoutUrl(url)
    } catch (caught) {
      setCheckoutError(errorMessage(caught))
    }
  }

  return (
    <section
      className="flex flex-col gap-4 rounded-card border border-line-strong bg-panel p-4 shadow-card sm:p-5"
      aria-label="License and plans"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-base font-semibold">License &amp; plans</h2>
        {onClose ? (
          <Button variant="ghost" size="sm" onClick={onClose}>
            Close
          </Button>
        ) : null}
      </div>

      {!unlimited && activated ? (
        <div className="flex flex-col gap-2">
          <div className="text-sm">
            Plan: <strong>{status?.plan ?? 'AudioHarbor License'}</strong>
          </div>
          {valid ? (
            <Notice>
              License active{status?.grace ? ' (offline grace)' : ''}.
            </Notice>
          ) : (
            <Alert>
              {status?.message ?? 'This license is not valid.'}
            </Alert>
          )}
          {status?.message && valid ? <Notice>{status.message}</Notice> : null}
          <div className="flex flex-wrap gap-2">
            <Button
              variant="ghost"
              size="sm"
              onClick={onValidate}
              disabled={busy}
            >
              Verify license
            </Button>
            <Button
              variant="danger"
              size="sm"
              onClick={() => void onDeactivate()}
              disabled={busy}
            >
              Deactivate this device
            </Button>
          </div>
        </div>
      ) : null}

      {error ? <Alert>{error}</Alert> : null}
      {checkoutError ? <Alert>{checkoutError}</Alert> : null}

      {!unlimited ? (
        <>
          {!valid ? (
            <>
              <p className="text-[11px] text-muted">
                Prices are shown in your local currency at checkout.
              </p>
              <div className="grid gap-3 sm:grid-cols-2">
                {PLANS.map((plan) => (
                  <div
                    key={plan.id}
                    className="flex flex-col gap-2 rounded-lg border border-line bg-ink-soft p-3"
                  >
                    <div className="text-sm font-semibold">{plan.name}</div>
                    <div className="text-xs font-medium text-amber">
                      {plan.id === 'lifetime'
                        ? 'Lifetime access'
                        : `${plan.length} access`}{' '}
                      · one-time payment
                    </div>
                    <Button
                      variant="primary"
                      size="sm"
                      className="w-full"
                      disabled={busy || !plan.checkoutUrl}
                      title={
                        plan.checkoutUrl
                          ? undefined
                          : 'Live checkout link not configured yet'
                      }
                      onClick={() => void openCheckout(plan.checkoutUrl)}
                    >
                      {plan.checkoutUrl ? 'Buy' : 'Checkout link pending'}
                    </Button>
                  </div>
                ))}
              </div>
            </>
          ) : null}

          {!activated || !valid ? (
            <form
              className="flex flex-col gap-2"
              onSubmit={(event) => {
                event.preventDefault()
                void activate()
              }}
            >
              <label className="text-xs text-muted" htmlFor="license-key">
                License key from your purchase email
              </label>
              <div className="flex flex-col gap-2 sm:flex-row">
                <TextInput
                  id="license-key"
                  value={key}
                  onChange={(event) => setKey(event.target.value)}
                  placeholder="Paste license key"
                  autoComplete="off"
                  spellCheck={false}
                />
                <Button
                  type="submit"
                  variant="primary"
                  className="w-full sm:w-auto"
                  disabled={busy || !key.trim()}
                >
                  {busy ? 'Activating…' : 'Activate'}
                </Button>
              </div>
              <p className="text-[11px] text-faint">
                A license activates up to 2 devices. If activation is
                unreachable, the last verification is honoured for up to 1 hour.
              </p>
            </form>
          ) : null}
        </>
      ) : null}
    </section>
  )
}
