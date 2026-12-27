import { useState, useEffect } from 'react'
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
export function useRead<T>(
  type: 'summary' | 'apps' | 'history' | 'permissions',
  id?: string,
) {
  const [result, update] = useState<{ key: string; value: T }>()
  const [error, warn] = useState('')
  const key = type + (id || '')
  useEffect(() => {
    let live = true,
      sequence = 0
    const read = () => {
      const current = ++sequence
      void invoke<T>('center_read', { query: { type, id } })
        .then((value) => {
          if (live && sequence === current) {
            update({ key, value })
            warn('')
          }
        })
        .catch((e) => {
          if (live) warn(String(e))
        })
    }
    const sub = listen('center-changed', read)
    void sub.then(read)
    return () => {
      live = false
      void sub.then((off) => off())
    }
  }, [key])
  return { data: result?.key === key ? result.value : undefined, error }
}
export function useApps() {
  const { data, error } = useRead<AppInfo[]>('apps')
  const apps = (data || [])
    .slice()
    .sort(
      (a, b) =>
        Number(b.favorite) - Number(a.favorite) ||
        Number(b.running) - Number(a.running) ||
        a.name.localeCompare(b.name, 'zh-CN'),
    )
  return { apps, error }
}
