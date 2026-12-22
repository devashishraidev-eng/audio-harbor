import { isTerminalStatus, type DownloadTask } from '../../shared/types'

export interface DownloadsState {
  byId: Record<string, DownloadTask>
  order: string[]
}

export type DownloadsAction =
  | { type: 'hydrate'; tasks: DownloadTask[] }
  | { type: 'upsert'; task: DownloadTask }

export const EMPTY_DOWNLOADS: DownloadsState = { byId: {}, order: [] }

export function downloadsReducer(
  state: DownloadsState,
  action: DownloadsAction,
): DownloadsState {
  switch (action.type) {
    case 'hydrate': {
      const byId: Record<string, DownloadTask> = {}
      for (const task of action.tasks) byId[task.id] = task
      return { byId, order: sortIds(byId, action.tasks.map((task) => task.id)) }
    }

    case 'upsert': {
      const previous = state.byId[action.task.id]
      // Keep object identity when nothing changed so memoized rows skip a render.
      if (previous === action.task) return state

      const byId = { ...state.byId, [action.task.id]: action.task }
      const mustResort =
        !previous ||
        isTerminalStatus(previous.status) !== isTerminalStatus(action.task.status)
      const order = mustResort
        ? sortIds(byId, previous ? state.order : [...state.order, action.task.id])
        : state.order

      return { byId, order }
    }
  }
}

function sortIds(
  byId: Record<string, DownloadTask>,
  ids: string[],
): string[] {
  return [...ids].sort((leftId, rightId) => {
    const left = byId[leftId]
    const right = byId[rightId]
    const leftDone = isTerminalStatus(left.status) ? 1 : 0
    const rightDone = isTerminalStatus(right.status) ? 1 : 0
    if (leftDone !== rightDone) return leftDone - rightDone
    return right.createdAt - left.createdAt
  })
}
