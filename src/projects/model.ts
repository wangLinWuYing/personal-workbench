import { invoke } from '@tauri-apps/api/core'
import {
  AppWindow,
  FileText,
  Folder,
  FolderGit2,
  Globe2,
  PanelsTopLeft,
} from 'lucide-react'

export type Kind = 'root' | 'project' | 'folder' | 'file' | 'app' | 'web'
export type Target = { kind: Kind; path: string; app: string | null }
export type Picked = {
  kind: 'folder' | 'file' | 'app'
  name: string
  path: string
}
export type Files = { items: Picked[]; errors: string[] }
export type Resource = { name: string; target: Target }
export type Plan = { id: string; name: string; targets: Target[] }
export type Config = {
  name: string
  root: string
  resources: Resource[]
  plans: Plan[]
  mode: 'follow' | 'fixed'
  pinned: string | null
  next: Target | null
}
export type Status =
  | 'queued'
  | 'opening'
  | 'opened'
  | 'reused'
  | 'unknown'
  | 'failed'
  | 'cancelled'
export type Item = {
  target: Target
  status: Status
  message: string
  canConfirm: boolean
}
export type Run = {
  id: string
  title: string
  started: number
  source: string
  items: Item[]
  cancelRequested: boolean
}
export type Summary = {
  id: string
  revision: number
  name: string
  title: string
  labels: string[]
  plans: { id: string; name: string; labels: string[] }[]
  busy: boolean
  done: number
  total: number
  failed: number
  unknown: number
  at: number | null
  applications: string[]
  runTitle: string | null
}
export type Project = Summary & {
  details: {
    config: Config
    last: { target: Target; at: number } | null
    run: Run | null
  }
}
export type Overview<T extends Summary = Summary> = {
  focus?: {
    token: string
    project: string
    task: string
    remaining: number
    since: number | null
  }
  active: string | null
  previous?: string | null
  projects: T[]
}
export type Action =
  | { type: 'continue' | 'reveal' }
  | { type: 'plan'; id: string }
  | { type: 'temporary'; target: Target }
  | { type: 'resource' | 'application'; index: number }
  | { type: 'cancel'; run: string }
  | { type: 'retry' | 'manual' | 'confirm'; run: string; index: number }

export type WindowTarget = 'quick' | 'sample' | 'project' | 'service' | 'main'
export type Snapshot = {
  notice?: string | null
  shortcut: boolean
  capture: boolean | null
  inspect: boolean
  windows: string[]
  history: { source: string; message: string; at: number }[]
  workspace: Overview | null
}
export type Page =
  | 'board'
  | 'library'
  | 'memory'
  | 'reports'
  | 'home'
  | 'project'
  | 'windows'
  | 'service'
  | 'privacy'
  | 'logs'
export type EditTab = 'info' | 'plans' | 'resources' | 'method'
export type EditorRequest = {
  project?: Project
  tab: EditTab
  picks?: Picked[]
  planId?: string
}
export type Commands = {
  tell: (message: string) => void
  show: (target: WindowTarget) => Promise<void>
  refresh: () => Promise<void>
}
export type TicketRequest = { project: string; note?: string }
export type Actions = Commands & {
  openTicket: (p: Project, note: string) => Promise<void>
  navigate: (page: Page) => void
  reports: (project: string | null) => void
  memory: (project: string | null, pending?: boolean, date?: string) => void
  library: (project: string | null) => void
  board: (p: Summary) => Promise<void>
  switchTo: (p: Summary) => Promise<void>
  edit: (request: EditorRequest) => void
  launch: (p: Summary, a?: Action) => Promise<void>
  save: (p: Project, c: Config) => Promise<void>
}
export const api = {
  choose: (kind: Exclude<Kind, 'web'>) =>
    invoke<Picked | null>('choose_location', { kind }),
  save: (p: Project | undefined, config: Config, forget = false) =>
    invoke<string>('save_project', {
      id: p?.id ?? null,
      revision: p?.revision ?? 0,
      config,
      forget,
    }),
  remove: (p: Project) =>
    invoke<void>('remove_project', { id: p.id, revision: p.revision }),
  select: (
    p: Summary,
    details: boolean,
    board = false,
    requireCurrent = false,
  ) =>
    invoke<string | null>('select_project', {
      id: p.id,
      details,
      board,
      requireCurrent,
    }),
  launch: (
    p: Summary,
    action: Action = { type: 'continue' },
    requireCurrent = false,
  ) =>
    invoke<string | null>('launch_project', {
      id: p.id,
      revision: p.revision,
      action,
      requireCurrent,
    }),
}
export const root = (): Target => ({ kind: 'root', path: '', app: null })
export const emptyConfig = (): Config => ({
  name: '',
  root: '',
  resources: [],
  plans: [],
  mode: 'follow',
  pinned: null,
  next: null,
})
export const kindNames = {
  root: '主目录',
  project: '工程',
  folder: '文件夹',
  file: '文件',
  web: '网页',
  app: '应用',
}
export const icons = {
  root: FolderGit2,
  project: PanelsTopLeft,
  folder: Folder,
  file: FileText,
  web: Globe2,
  app: AppWindow,
}
export const tones = {
  root: 'purple',
  project: 'purple',
  folder: 'blue',
  file: 'amber',
  web: 'mint',
  app: 'rose',
}
export const origins: Record<string, string> = {
  main: '工作台',
  quick: '快捷面板',
  project: '项目浮窗',
  service: '服务浮窗',
  sample: '样例窗口',
}
export const leaf = (path: string) =>
  path
    .split(/[/\\]/)
    .pop()
    ?.replace(/\.app$/i, '') || path
export function nameOf(t: Target): string {
  if (t.kind === 'root') return '主文件夹'
  if (t.kind === 'web') {
    try {
      return new URL(t.path).host
    } catch {
      return t.path
    }
  }
  return leaf(t.path)
}
export const appName = (t: Target) =>
  t.app
    ? leaf(t.app)
    : t.kind === 'root' || t.kind === 'folder'
      ? '访达'
      : t.kind === 'web'
        ? '默认浏览器'
        : '系统默认'
export const titleOf = (t: Target) =>
  t.kind === 'app' ? nameOf(t) : nameOf(t) + ' · ' + appName(t)
export const description = (p: Summary) => p.title + ' · ' + p.labels.join('、')
export function when(at: number) {
  const d = new Date(at * 1000)
  return d.toLocaleString('zh-CN', {
    month: 'numeric',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  })
}
export function progress(p: Summary) {
  if (!p.at) return '尚未启动'
  if (p.busy) return '正在启动 ' + p.done + ' / ' + p.total
  const parts = []
  if (p.done) parts.push(p.done + ' 项完成')
  if (p.unknown) parts.push(p.unknown + ' 项待确认')
  if (p.failed) parts.push(p.failed + ' 项未完成')
  return parts.join(' · ')
}
export function pickedTarget(p: Picked): Target {
  return { kind: p.kind, path: p.path, app: null }
}
export function addResource(c: Config, t: Target, customName?: string) {
  if (c.root === t.path || c.resources.some((r) => r.target.path === t.path))
    return c
  return {
    ...c,
    resources: [
      ...c.resources,
      { name: customName?.trim() || nameOf(t), target: t },
    ],
  }
}
