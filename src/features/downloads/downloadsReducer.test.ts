import { describe, expect, it } from 'vitest'
import type { DownloadTask, TaskStatus } from '../../shared/types'
import { EMPTY_DOWNLOADS, downloadsReducer } from './downloadsReducer'

function task(
  id: string,
  createdAt: number,
  status: TaskStatus = 'downloading',
): DownloadTask {
  return {
    id,
    url: `https://example.com/${id}`,
    title: id,
    kind: 'audio',
    status,
    percent: 0,
    speed: null,
    eta: null,
    downloadedBytes: null,
    totalBytes: null,
    path: null,
    error: null,
    createdAt,
  }
}

describe('downloadsReducer', () => {
  it('orders active downloads before finished ones', () => {
    const state = downloadsReducer(EMPTY_DOWNLOADS, {
      type: 'hydrate',
      tasks: [task('done', 1, 'completed'), task('live', 2)],
    })
    expect(state.order).toEqual(['live', 'done'])
  })

  it('preserves identity of untouched tasks on a progress tick', () => {
    const hydrated = downloadsReducer(EMPTY_DOWNLOADS, {
      type: 'hydrate',
      tasks: [task('a', 1), task('b', 2)],
    })
    const updated = { ...hydrated.byId.b, percent: 42 }
    const next = downloadsReducer(hydrated, { type: 'upsert', task: updated })

    expect(next.byId.b).toBe(updated)
    expect(next.byId.a).toBe(hydrated.byId.a)
    expect(next.order).toBe(hydrated.order)
  })

  it('re-sorts when a task finishes', () => {
    const hydrated = downloadsReducer(EMPTY_DOWNLOADS, {
      type: 'hydrate',
      tasks: [task('a', 1), task('b', 2, 'completed')],
    })
    expect(hydrated.order).toEqual(['a', 'b'])

    const next = downloadsReducer(hydrated, {
      type: 'upsert',
      task: { ...hydrated.byId.a, status: 'completed' },
    })
    expect(next.order).toEqual(['b', 'a'])
  })

  it('drops a no-op update instead of re-rendering', () => {
    const hydrated = downloadsReducer(EMPTY_DOWNLOADS, {
      type: 'hydrate',
      tasks: [task('a', 1)],
    })
    const next = downloadsReducer(hydrated, {
      type: 'upsert',
      task: hydrated.byId.a,
    })
    expect(next).toBe(hydrated)
  })
})
