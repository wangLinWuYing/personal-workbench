import { onResume } from '../resume'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useEffect, useState } from 'react'
import { origins, type Project } from '../projects/model'

export const kinds = {
  file: '文件变化',
  git: 'Git 提交',
  action: '工作台操作',
  note: '手动笔记',
}
export const sources: Record<string, string> = {
  ...origins,
  live: '后台',
  catchup: '补查',
  manual: '手动',
}
export type Entry = {
  id: string
  project: string | null
  archived: string | null
  kind: keyof typeof kinds
  source: string
  title: string
  detail: string
  observed: number
  occurred: number | null
  since: number | null
  edited: number | null
  revision: number
  done: boolean
}
export type Checkpoint = {
  project: string
  checked: number | null
  issue: string | null
  watching: boolean
}
type View = {
  pending: number
  total: number
  items: Entry[]
  states: Checkpoint[]
}
type Query = {
  todoDone?: boolean
  project: string | null
  limit: number
  offset?: number
  kind?: string | null
  source?: string | null
  search?: string
  from?: number
  until?: number
}
type Edit =
  | {
      type: 'note'
      ticket?: boolean
      project: string
      title: string
      detail: string
    }
  | (Pick<Entry, 'id' | 'revision'> &
      (
        | { type: 'update'; title: string; detail: string }
        | { type: 'delete' | 'toggle' }
      ))
export const edit = (
  edit: Edit,
  sync?: { seen: string[]; selected: string[] },
) => invoke<void>('memory_edit', { edit, sync })
export const check = (project: string | null) =>
  invoke<{ added: number; failed: number }>('memory_check', { project })
export function projectName(row: Entry, projects: Project[]) {
  return row.archived
    ? row.archived + ' · 已归档'
    : (projects.find((x) => x.id === row.project)?.name ?? '原项目')
}

export function useTimeline(query: Query) {
  return useMemory<View>('memory_view', { query })
}
export function useMemoryCard(project: string | null, tasks: boolean) {
  return useMemory<Pick<View, 'items' | 'pending'>>('memory_card', {
    project,
    tasks,
  })
}
export function useWeek(project: string | null, edges: number[]) {
  return useMemory<number[]>('memory_week', { project, edges }, 650)
}
export function useMemory<T>(
  command: string,
  args: object,
  delay = 60,
  revision = 0,
): { view?: T; error?: string } {
  const key = JSON.stringify(args)
  const [result, setResult] = useState<{
    key: string
    view?: T
    error?: string
  }>()
  useEffect(() => {
    let version = 0
    let alive = true
    async function refresh() {
      if (!alive) return
      const ticket = ++version
      try {
        const view = await invoke<T>(command, JSON.parse(key))
        if (alive && ticket === version) setResult({ key, view })
      } catch (e) {
        if (alive && ticket === version) setResult({ key, error: String(e) })
      }
    }
    let queued: number | undefined
    const changed = () => {
      if (queued !== undefined || document.hidden) return
      queued = window.setTimeout(() => {
        queued = undefined
        if (!document.hidden) void refresh()
      }, delay)
    }
    const stop = onResume(refresh)
    document.addEventListener('visibilitychange', changed)
    const listeners = ['memory-changed', 'workbench-updated'].map((event) =>
      listen(event, changed),
    )
    void Promise.all(listeners)
      .then(refresh)
      .catch((e) => {
        if (alive) setResult({ key, error: String(e) })
      })
    return () => {
      alive = false
      stop()
      window.clearTimeout(queued)
      document.removeEventListener('visibilitychange', changed)
      for (const l of listeners) void l.then((stop) => stop()).catch(() => {})
    }
  }, [command, key, delay, revision])
  return result?.key === key ? result : {}
}
