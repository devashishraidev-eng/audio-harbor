import { Button } from '../../shared/ui'
import { isTerminalStatus, type DownloadTask } from '../../shared/types'

export function TaskActions({
  task,
  onCancel,
  onReveal,
}: {
  task: DownloadTask
  onCancel: (id: string) => void
  onReveal: (path: string) => void
}) {
  return (
    <div className="flex w-full gap-2 sm:w-auto sm:flex-none">
      {task.status === 'completed' && task.path ? (
        <Button
          size="sm"
          className="flex-1 sm:flex-none"
          onClick={() => onReveal(task.path!)}
        >
          Open folder
        </Button>
      ) : null}
      {!isTerminalStatus(task.status) ? (
        <Button
          variant="danger"
          size="sm"
          className="flex-1 sm:flex-none"
          onClick={() => onCancel(task.id)}
        >
          Cancel
        </Button>
      ) : null}
    </div>
  )
}
