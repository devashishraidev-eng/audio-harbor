import { Button } from '../shared/ui'

export type InputMode = 'single' | 'batch'

export function InputModeSwitch({
  mode,
  onChange,
}: {
  mode: InputMode
  onChange: (mode: InputMode) => void
}) {
  return (
    <div
      className="grid grid-cols-2 gap-2"
      role="group"
      aria-label="Link input mode"
    >
      <Button
        variant={mode === 'single' ? 'primary' : 'ghost'}
        className="w-full"
        aria-pressed={mode === 'single'}
        onClick={() => onChange('single')}
      >
        Single link
      </Button>
      <Button
        variant={mode === 'batch' ? 'primary' : 'ghost'}
        className="w-full"
        aria-pressed={mode === 'batch'}
        onClick={() => onChange('batch')}
      >
        Batch download
      </Button>
    </div>
  )
}
