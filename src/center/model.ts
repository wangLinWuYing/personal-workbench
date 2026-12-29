import { onResume } from '../resume'
import { useState, useEffect, useMemo } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import {
  Boxes,
  BrainCircuit,
  Database,
  PanelsTopLeft,
  Terminal,
  SlidersHorizontal,
} from 'lucide-react'
import { size } from '../desk/media'
export const kinds = {
  ai: ['本地 AI', BrainCircuit, 'purple'],
  dev: ['开发服务', Terminal, 'blue'],
  docker: ['Docker', Boxes, 'blue'],
  database: ['数据库', Database, 'mint'],
  resident: ['常驻应用', PanelsTopLeft, 'purple'],
  custom: ['自定义', SlidersHorizontal, 'mint'],
} as const
export type AppInfo = {
  id: string
  name: string
  running: boolean
  favorite: boolean
  bytes: number | null
  path: string
  custom: boolean
}
export type Item = {
  id: string
  revision: string
  name: string
  kind: keyof typeof kinds
  location: string
  cwd: string | null
  live: boolean
  available: boolean
  app: boolean
  cpu: number | null
  bytes: number | null
  canControl: boolean
  ports: number[]
  alerts: string[]
  grant: 'once' | 'always' | null
}
export type Overview = {
  at: number
  items: Item[]
  cpu: number | null
  capacity: number | null
  used: number | null
  pressure: boolean
  ports: boolean
  running: boolean
  docker: boolean
}
export type Point = [number, number | null, number | null]
export type Change =
  | { type: 'add'; path: string; custom: boolean }
  | { type: 'favorite'; id: string; on: boolean }
  | { type: 'removeCustom' | 'dismiss' | 'revoke'; id: string }
  | { type: 'grant'; id: string; revision: string; always: boolean }
  | {
      type: 'operate'
      id: string
      revision: string
      action: 'wake' | 'start' | 'stop'
    }
  | { type: 'refresh' }
export const percent = (v: number | null | undefined) =>
  v == null ? '不可用' : v.toFixed(1) + '%'
export const bytes = (v: number | null | undefined) =>
  v == null ? '不可用' : size(v)
export const status = (r: Item) =>
  !r.available ? '未知' : r.live ? '运行中' : '已停止'
export const ram = (v?: Overview) =>
  v?.capacity && v.used != null ? (100 * v.used) / v.capacity : null
export const appAction = <T = string>(
  id: string,
  type: 'icon' | 'open' | 'preview' | 'focus',
  window?: number,
) => invoke<T>('center_app', { id, action: { type, window } })
export const change = (change: Change) =>
  invoke<string>('center_change', { change })
// One subscription per query per webview. Drop the data with its last reader.
type ReadType = 'summary' | 'apps' | 'history' | 'permissions'
type Subscriber = (value: unknown, error: string) => void
function createRead(type: ReadType, id?: string) {
  const subscribers = new Set<Subscriber>()
  let value: unknown,
    error = '',
    version = 0
  async function read() {
    if (!subscribers.size) return
    const current = ++version
    try {
      const next = await invoke('center_read', { query: { type, id } })
      if (current !== version) return
      value = next
      error = ''
    } catch (e) {
      if (current !== version) return
      error = String(e)
    }
    for (const onData of subscribers) onData(value, error)
  }
  const visible = () => {
    if (!document.hidden) void read()
  }
  const stop = onResume(read)
  const sub = listen('center-changed', visible)
  void sub.then(read).catch((e) => {
    for (const onData of subscribers) onData(value, String(e))
  })
  document.addEventListener('visibilitychange', visible)
  return {
    subscribe(onData: Subscriber) {
      subscribers.add(onData)
      if (value !== undefined || error) onData(value, error)
      return () => {
        subscribers.delete(onData)
        if (subscribers.size) return
        stop()
        reads.delete(type + (id || ''))
        document.removeEventListener('visibilitychange', visible)
        void sub.then((stop) => stop()).catch(() => {})
      }
    },
  }
}
const reads = new Map<string, ReturnType<typeof createRead>>()
export function useRead<T>(type: ReadType, id?: string, enabled = true) {
  const [result, update] = useState<{ key: string; value?: T; error: string }>()
  const key = type + (id || '')
  useEffect(() => {
    if (!enabled) return
    const reader = reads.get(key) ?? createRead(type, id)
    reads.set(key, reader)
    return reader.subscribe((value, error) =>
      update({ key, value: value as T, error }),
    )
  }, [key, enabled])
  const current = enabled && result?.key === key ? result : undefined
  return { data: current?.value, error: current?.error ?? '' }
}
export function useApps(enabled = true) {
  const { data, error } = useRead<AppInfo[]>('apps', undefined, enabled)
  const apps = useMemo(
    () =>
      (data ?? [])
        .slice()
        .sort(
          (a, b) =>
            Number(b.favorite) - Number(a.favorite) ||
            Number(b.running) - Number(a.running) ||
            a.name.localeCompare(b.name, 'zh-CN'),
        ),
    [data],
  )
  return { apps, error }
}
