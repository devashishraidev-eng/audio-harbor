import { memo } from 'react'
import { ProgressBar } from '../../shared/ui'
import { isTerminalStatus, type DownloadTask } from '../../shared/types'
import { TaskActions } from './TaskActions'
import { TaskMeta } from './TaskMeta'

export const TaskRow = memo(function TaskRow({
  task,
  onCancel,
  onReveal,
}: {
  task: DownloadTask
  onCancel: (id: string) => void
  onReveal: (path: string) => void
}) {
  return (
    <li className="flex flex-col gap-3 border-b border-line/60 px-4 py-3 last:border-0 sm:flex-row sm:items-center">
      <div className="w-full min-w-0 sm:flex-1">
        <div className="truncate text-sm" title={task.title}>
          {task.title || task.url}
        </div>
        <TaskMeta task={task} />
        {!isTerminalStatus(task.status) ? (
          <ProgressBar
            percent={task.percent}
            label={`Downloading ${task.title}`}
          />
        ) : null}
      </div>
      <TaskActions task={task} onCancel={onCancel} onReveal={onReveal} />
    </li>
  )
})
