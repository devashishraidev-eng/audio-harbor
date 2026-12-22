import { basename, formatBytes, formatDate } from '../../shared/format'
import type { DownloadTask } from '../../shared/types'

export function HistoryMeta({ item }: { item: DownloadTask }) {
  return (
    <div className="mt-0.5 flex flex-wrap gap-2.5 text-xs text-muted">
      <span>{item.kind === 'video' ? 'Video' : 'Audio'}</span>
      <span>{formatDate(item.createdAt)}</span>
      {item.totalBytes ? <span>{formatBytes(item.totalBytes)}</span> : null}
      {item.path ? (
        <span
          className="w-full min-w-0 truncate text-faint sm:w-auto sm:max-w-[340px]"
          title={item.path}
        >
          {basename(item.path)}
        </span>
      ) : null}
      {item.status === 'failed' ? (
        <span className="text-coral">{item.error ?? 'Failed'}</span>
      ) : null}
      {item.status === 'cancelled' ? <span>Cancelled</span> : null}
    </div>
  )
}
