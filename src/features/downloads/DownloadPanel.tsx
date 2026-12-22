import { memo } from 'react'
import { Panel } from '../../shared/ui'
import type { DownloadTask } from '../../shared/types'
import { TaskRow } from './TaskRow'

export const DownloadPanel = memo(function DownloadPanel({
  tasks,
  activeCount,
  onCancel,
  onReveal,
}: {
  tasks: DownloadTask[]
  activeCount: number
  onCancel: (id: string) => void
  onReveal: (path: string) => void
}) {
  if (tasks.length === 0) return null

  return (
    <Panel
      title="Downloads"
      aside={activeCount > 0 ? `${activeCount} active` : 'Idle'}
      ariaLabel="Downloads"
    >
      <ul className="list-none">
        {tasks.map((task) => (
          <TaskRow
            key={task.id}
            task={task}
            onCancel={onCancel}
            onReveal={onReveal}
          />
        ))}
      </ul>
    </Panel>
  )
})
