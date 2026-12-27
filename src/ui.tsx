import type { ReactNode } from 'react'
import { CircleAlert, Clock3, History, type LucideIcon } from 'lucide-react'
import { origins, type Snapshot } from './projects/model'
export function Icon({
  icon: I,
  tone = 'purple',
}: {
  icon: LucideIcon
  tone?: string
}) {
  return (
    <span className={'icon ' + tone}>
      <I size={18} />
    </span>
  )
}
export function Dot({ on, children }: { on: boolean; children: ReactNode }) {
  return (
    <span className={'status ' + (on ? 'on' : '')}>
      <i />
      {children}
    </span>
  )
}
export function Row({
  icon,
  title,
  desc,
  extra,
  tone,
}: {
  icon: LucideIcon
  title: string
  desc?: string
  extra: ReactNode
  tone?: string
}) {
  return (
    <div className="row">
      <Icon icon={icon} tone={tone} />
      <div className="grow">
        <b>{title}</b>
        {desc && <small>{desc}</small>}
      </div>
      {extra}
    </div>
  )
}
export function Card({
  title,
  extra,
  children,
  style = '',
}: {
  title: string
  extra?: ReactNode
  children: ReactNode
  style?: string
}) {
  return (
    <section className={'card ' + style}>
      <div className="between">
        <h2>{title}</h2>
        {extra}
      </div>
      {children}
    </section>
  )
}
export function Info({ children }: { children: ReactNode }) {
  return (
    <div className="info">
      <CircleAlert size={16} />
      <span>{children}</span>
    </div>
  )
}
export function Logs({
  data,
  compact = false,
}: {
  data: Snapshot
  compact?: boolean
}) {
  const events = data.history.slice(0, compact ? 3 : 40)
  return (
    <div className="logs">
      {events.length ? (
        events.map((e, i) => (
          <div key={i}>
            <Clock3 size={14} />
            <time>
              {new Date(e.at * 1000).toLocaleTimeString('zh-CN', {
                hour12: false,
              })}
            </time>
            <span>{e.message}</span>
            <small>{origins[e.source]}</small>
          </div>
        ))
      ) : (
        <div className="empty">
          <History size={17} />
          还没有记录，试试「继续工作」
        </div>
      )}
    </div>
  )
}
