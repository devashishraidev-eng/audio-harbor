import type { RefObject } from 'react'
import { Button, TextInput } from '../../shared/ui'

export function PasteForm({
  url,
  onUrlChange,
  onSubmit,
  busy,
  inputRef,
  placeholder = 'Paste a video, track, or podcast link…',
}: {
  url: string
  onUrlChange: (value: string) => void
  onSubmit: () => void
  busy: boolean
  inputRef: RefObject<HTMLInputElement | null>
  placeholder?: string
}) {
  return (
    <form
      className="mt-1 flex flex-col gap-2.5 sm:flex-row"
      onSubmit={(event) => {
        event.preventDefault()
        onSubmit()
      }}
    >
      <label className="sr-only" htmlFor="link">
        Media link
      </label>
      <TextInput
        id="link"
        ref={inputRef}
        size="lg"
        placeholder={placeholder}
        value={url}
        onChange={(event) => onUrlChange(event.target.value)}
        autoFocus
        spellCheck={false}
        inputMode="url"
      />
      <Button
        type="submit"
        variant="primary"
        className="w-full sm:w-auto"
        disabled={busy}
      >
        {busy ? 'Reading…' : 'Fetch info'}
      </Button>
    </form>
  )
}
