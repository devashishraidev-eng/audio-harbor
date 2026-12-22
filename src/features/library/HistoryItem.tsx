import { memo } from 'react'
import { Button } from '../../shared/ui'
import type { DownloadTask } from '../../shared/types'
import { HistoryMeta } from './HistoryMeta'

export const HistoryItem = memo(function HistoryItem({
  item,
  onReveal,
  onRedownload,
}: {
  item: DownloadTask
  onReveal: (path: string) => void
  onRedownload: (url: string) => void
}) {
  return (
    <li className="flex flex-col gap-3 border-b border-line/60 px-4 py-3 last:border-0 sm:flex-row sm:items-center">
      <div className="w-full min-w-0 sm:flex-1">
        <div className="truncate text-sm" title={item.title}>
          {item.title || item.url}
        </div>
        <HistoryMeta item={item} />
      </div>
      <div className="flex w-full gap-2 sm:w-auto sm:flex-none">
        {item.path ? (
          <Button
            size="sm"
            className="flex-1 sm:flex-none"
            onClick={() => onReveal(item.path!)}
          >
            Show
          </Button>
        ) : null}
        <Button
          variant="ghost"
          size="sm"
          className="flex-1 sm:flex-none"
          onClick={() => onRedownload(item.url)}
        >
          Again
        </Button>
      </div>
    </li>
  )
})
