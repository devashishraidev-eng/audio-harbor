// Static class maps keep every Tailwind candidate discoverable at build time.
// Base holds only shape/state; variants hold color; sizes hold spacing/type/radius.

const base =
  'inline-flex min-h-11 cursor-pointer touch-manipulation select-none items-center justify-center gap-1.5 whitespace-nowrap border font-semibold transition-colors active:translate-y-px disabled:cursor-not-allowed disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-amber'

export const button = `${base} border-line-strong bg-panel-2 text-paper hover:bg-[#242936]`

export const buttonPrimary = `${base} border-amber bg-amber text-[#1b1206] hover:border-[#f0ae5c] hover:bg-[#f0ae5c]`

export const buttonGhost = `${base} border-line-strong bg-transparent text-paper hover:bg-[#242936]`

export const buttonDanger = `${base} border-coral/40 bg-coral/10 text-coral hover:bg-coral/15`

export const sizeMd = 'rounded-control px-4 py-2.5 text-sm'

export const sizeSm = 'rounded-md px-3 py-2 text-xs'

export const inputBase =
  'min-h-11 w-full min-w-0 flex-1 border border-line-strong text-paper outline-none transition placeholder:text-faint focus:border-amber focus:ring-4 focus:ring-amber-soft'

export const inputMd = 'rounded-lg bg-ink-soft px-3 py-2 text-sm'

export const inputLg = 'rounded-card bg-panel px-4 py-3.5 text-[15px]'
