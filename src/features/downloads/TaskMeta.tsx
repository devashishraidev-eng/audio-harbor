import { basename, formatBytes } from '../../shared/format'
import type { DownloadTask } from '../../shared/types'

export function TaskMeta({ task }: { task: DownloadTask }) {
  return (
    <div className="mt-0.5 flex flex-wrap gap-2.5 text-xs text-muted">
      {content(task)}
    </div>
  )
}

function content(task: DownloadTask) {
  switch (task.status) {
    case 'queued':
      return 'Queued'
    case 'downloading':
      return (
        <>
          <span>{task.percent.toFixed(0)}%</span>
          {task.speed ? <span>{task.speed}</span> : null}
          {task.eta ? <span>ETA {task.eta}</span> : null}
          {task.totalBytes ? <span>{formatBytes(task.totalBytes)}</span> : null}
        </>
      )
    case 'extracting':
      return task.kind === 'video'
        ? 'Merging video with ffmpeg…'
        : 'Converting audio with ffmpeg…'
    case 'completed':
      return (
        <>
          <span className="text-mint">Saved</span>
          {task.totalBytes ? <span>{formatBytes(task.totalBytes)}</span> : null}
          {task.path ? (
            <span
              className="w-full min-w-0 truncate text-faint sm:w-auto sm:max-w-[340px]"
              title={task.path}
            >
              {basename(task.path)}
            </span>
          ) : null}
        </>
      )
    case 'cancelled':
      return 'Cancelled'
    case 'failed':
      return <span className="text-coral">{task.error ?? 'Failed'}</span>
    default:
      return null
  }
}
