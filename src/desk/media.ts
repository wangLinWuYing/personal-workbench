import { useState, useEffect } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export type Asset = {
  id: string
  source: string
  path: string
  name: string
  kind: string
  bytes: number
  modified: number
  offline: boolean
  projects: string[]
}
export type Source = {
  id: string
  path: string
  count: number
  checked: number | null
  problem: string | null
}
export type Stats = { count: number; bytes: number; offline: number }
export type Group = Stats & { key: string; name: string }
export type View = {
  sources: Source[]
  groups: Group[]
  totals: Stats
  items: Asset[]
  matches: number
  busy: boolean
}
export type By = 'location' | 'project' | 'kind'
type Query = {
  project: string | null
  by?: By
  search?: string
  offset?: number
  group?: string | null
  limit?: number
}
export type Change =
  | { type: 'scan' | 'cancel' }
  | { type: 'link'; project: string; ids: string[]; link: boolean }
  | { type: 'remove'; id: string }
  | { type: 'add'; path: string }
export const change = (change: Change) =>
  invoke<void>('media_change', { change })
export const file = (
  id: string,
  action: 'thumb' | 'preview' | 'open' | 'reveal',
) => invoke<string>('media_file', { id, action })
export function size(n: number) {
  let u = 0
  while (n >= 1024 && u < 4) {
    n /= 1024
    u++
  }
  return (
    Number(n.toFixed(n < 10 ? 2 : 1)) + ' ' + ['B', 'KB', 'MB', 'GB', 'TB'][u]
  )
}
export function useMediaEvents(
  active: boolean,
  tell: (message: string) => void,
) {
  const [tick, refresh] = useState(0)
  useEffect(() => {
    if (!active) return
    const update = () => refresh((n) => n + 1)
    const listenChange = listen('media-changed', update)
    const scan = () =>
      change({ type: 'scan' }).catch((e) => {
        if (!String(e).includes('正在更新')) tell(String(e))
      })
    void scan()
    const timer = window.setInterval(() => {
      if (!document.hidden) void scan()
    }, 60000)
    return () => {
      window.clearInterval(timer)
      void listenChange.then((stop) => stop())
    }
  }, [active])
  return tick
}
export function useMedia(query: Query, tick: number) {
  const key = JSON.stringify(query)
  const [data, setData] = useState<{ key: string; view: View }>()
  const [error, setError] = useState('')
  useEffect(() => {
    let live = true
    const timer = window.setTimeout(
      () => {
        void invoke<View>('media_view', { query: JSON.parse(key) })
          .then((view) => {
            if (live) {
              setData({ key, view })
              setError('')
            }
          })
          .catch((e) => {
            if (live) setError(String(e))
          })
      },
      query.search ? 150 : 0,
    )
    return () => {
      live = false
      window.clearTimeout(timer)
    }
  }, [key, tick])
  return { view: data?.key === key ? data.view : null, error }
}
const cache = new Map<string, string>()
let running = 0
const queue: Array<() => void> = []
function pump() {
  while (running < 4 && queue.length) queue.shift()?.()
}
export function useImage(key: string, load: () => Promise<string>) {
  const [value, set] = useState({ key: '', image: '' })
  useEffect(() => {
    if (!key || cache.has(key)) return
    let active = true
    queue.push(() => {
      if (!active) return
      running++
      void load()
        .then((image) => {
          if (!active) return
          if (cache.size >= 72) cache.delete(cache.keys().next().value!)
          cache.set(key, image)
          set({ key, image })
        })
        .catch(() => {})
        .finally(() => {
          running--
          pump()
        })
    })
    pump()
    return () => {
      active = false
    }
  }, [key])
  return cache.get(key) ?? (value.key === key ? value.image : '')
}
