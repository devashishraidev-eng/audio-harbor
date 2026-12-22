import { memo } from 'react'
import { Button, EmptyState, Panel } from '../../shared/ui'
import type { DownloadTask } from '../../shared/types'
import { HistoryItem } from './HistoryItem'

export const LibraryPanel = memo(function LibraryPanel({
  items,
  onReveal,
  onRedownload,
  onClear,
}: {
  items: DownloadTask[]
  onReveal: (path: string) => void
  onRedownload: (url: string) => void
  onClear: () => void
}) {
  return (
    <Panel title="Library" ariaLabel="History">
      {items.length === 0 ? (
        <EmptyState mark="♪">
          Nothing here yet. Paste a link above to keep your first track.
        </EmptyState>
      ) : (
        <>
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-line px-4 py-2.5 text-[12.5px] text-muted">
            <span>{items.length} saved</span>
            <Button variant="ghost" size="sm" onClick={onClear}>
              Clear history
            </Button>
          </div>
          <ul className="list-none">
            {items.map((item) => (
              <HistoryItem
                key={item.id}
                item={item}
                onReveal={onReveal}
                onRedownload={onRedownload}
              />
            ))}
          </ul>
        </>
      )}
    </Panel>
  )
})
