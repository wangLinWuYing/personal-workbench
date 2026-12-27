import { invoke } from '@tauri-apps/api/core'
export const send = <T = void>(type: string, args: object = {}) =>
  invoke<T>('reports', { command: { type, ...args } })
export const providers = {
  local: '本机摘录',
  deepseek: 'DeepSeek',
  codex: 'Codex CLI',
}
export const fields: Record<string, string> = {
  action: '工作台操作',
  file: '文件清单',
  git: 'Git 提交',
  note: '工作笔记',
  document: '文档片段',
  code: '代码与差异',
  chat: '对话片段',
  image: '图片与设计稿',
}
export const basic = Object.keys(fields).slice(0, 4)
export const sensitive = Object.keys(fields).slice(4)
export type Service = keyof typeof providers
export type Grant = {
  project: string
  service: Service
  model: string
  localOnly: boolean
  fields: string[]
}
export type Period = { kind: string; from: number; until: number }
export type Fact = {
  kind: string
  title: string
  detail: string
  observed: number
  occurred?: number
  done: boolean
}
export type Input = {
  project: string
  service: Service
  model: string
  facts: Fact[]
  total: number
  ticket: string
}
export type Selection = {
  project: string
  extras: { kind: string; body: string }[]
}
export type RecordPart = {
  project: string
  name: string
  service: Service | null
  model: string
  body: string
  issue: string
  refs: { status: string }[]
  supplemental: boolean
}
export type Report = {
  id: string
  period: Period
  created: number
  parts: RecordPart[]
}
export type Impact = { id: string; created: number; title: string }
export type Catalog = {
  grants: Grant[]
  reports: (Impact & { count: number; pending: number })[]
}
export const label = (g: Pick<Grant, 'service' | 'model'>) =>
  providers[g.service] + (g.model ? ' · ' + g.model : '')
export function date(d: Date) {
  return [
    d.getFullYear(),
    String(d.getMonth() + 1).padStart(2, '0'),
    String(d.getDate()).padStart(2, '0'),
  ].join('-')
}
export function span(period: Period) {
  const a = date(new Date(period.from * 1000)),
    b = date(new Date(period.until * 1000 - 1))
  return a === b ? a : a + ' 至 ' + b
}
export const presets = ['项目摘要', '日报', '周报', '月报', '交接文档']
export function preset(kind: string) {
  const end = new Date(),
    start = new Date()
  if (kind === '月报') start.setDate(1)
  else if (kind === '周报')
    start.setDate(start.getDate() - ((start.getDay() + 6) % 7))
  else if (kind !== '日报')
    start.setDate(start.getDate() - (kind === '交接文档' ? 29 : 6))
  return { kind, start: date(start), end: date(end) }
}
export function periodOf(form: ReturnType<typeof preset>) {
  const { kind, start, end } = form
  const from = new Date(start + 'T00:00:00'),
    until = new Date(end + 'T00:00:00')
  until.setDate(until.getDate() + 1)
  return { kind, from: from.getTime() / 1000, until: until.getTime() / 1000 }
}
