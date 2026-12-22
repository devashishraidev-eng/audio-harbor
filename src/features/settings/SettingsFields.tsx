import { Button, Field, InlineField, TextInput, Toggle } from '../../shared/ui'
import type { Settings } from '../../shared/types'

export function SettingsFields({
  draft,
  onChange,
  onOpenDir,
}: {
  draft: Settings
  onChange: (patch: Partial<Settings>) => void
  onOpenDir: () => void
}) {
  return (
    <>
      <Field label="Download folder">
        <div className="flex flex-col gap-2 sm:flex-row">
          <TextInput
            value={draft.downloadDir}
            onChange={(event) => onChange({ downloadDir: event.target.value })}
            spellCheck={false}
          />
          <Button
            size="sm"
            className="w-full sm:w-auto"
            onClick={onOpenDir}
          >
            Open
          </Button>
        </div>
      </Field>

      <Field
        label="Filename template"
        hint="Use yt-dlp fields, for example %(title)s [%(id)s].%(ext)s"
      >
        <TextInput
          value={draft.filenameTemplate}
          onChange={(event) =>
            onChange({ filenameTemplate: event.target.value })
          }
          spellCheck={false}
        />
      </Field>

      <InlineField label="Concurrent downloads">
        <div className="w-full sm:w-[90px]">
          <TextInput
            type="number"
            min={1}
            max={4}
            value={draft.concurrency}
            onChange={(event) =>
              onChange({ concurrency: Number(event.target.value) || 1 })
            }
          />
        </div>
      </InlineField>

      <InlineField label="Max file size (MB)">
        <div className="w-full sm:w-[110px]">
          <TextInput
            type="number"
            min={1}
            max={65536}
            value={draft.maxFileSizeMb}
            onChange={(event) =>
              onChange({ maxFileSizeMb: Number(event.target.value) || 1 })
            }
          />
        </div>
      </InlineField>

      <InlineField label="Max duration (minutes)">
        <div className="w-full sm:w-[110px]">
          <TextInput
            type="number"
            min={1}
            max={1440}
            value={draft.maxDurationMinutes}
            onChange={(event) =>
              onChange({ maxDurationMinutes: Number(event.target.value) || 1 })
            }
          />
        </div>
      </InlineField>

      <Toggle
        checked={draft.embedMetadata}
        onChange={(value) => onChange({ embedMetadata: value })}
      >
        Embed title metadata
      </Toggle>
    </>
  )
}
