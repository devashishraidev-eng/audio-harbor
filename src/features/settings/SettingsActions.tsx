import { Button } from '../../shared/ui'

export function SettingsActions({
  saving,
  onSave,
}: {
  saving: boolean
  onSave: () => void
}) {
  return (
    <div className="flex">
      <Button
        variant="primary"
        className="w-full sm:ml-auto sm:w-auto"
        onClick={onSave}
        disabled={saving}
      >
        {saving ? 'Saving…' : 'Save settings'}
      </Button>
    </div>
  )
}
