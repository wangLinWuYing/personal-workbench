import { useState, useEffect } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Bookmark, X } from 'lucide-react'
import type { Project } from '../projects/model'
import type { Asset, By } from './media'
import './references.css'

type Ref = {
  id: string
  project: string
  detail: string
  ticket: boolean
  selected: boolean
}
export function Usage({
  item,
  projects,
}: {
  item: Asset
  projects: Project[]
}) {
  const [data, set] = useState<Ref[]>([])
  const [error, warn] = useState('')
  const [busy, lock] = useState(false)
  useEffect(() => {
    let active = true
    void invoke<Ref[]>('media_usage', { id: item.id })
      .then((rs) => {
        if (active) set(rs)
      })
      .catch((e) => {
        if (active) warn(String(e))
      })
    return () => {
      active = false
    }
  }, [item.id])
  async function toggle(r: Ref) {
    lock(true)
    try {
      set(
        await invoke<Ref[]>('media_usage', {
          id: item.id,
          mark: { project: r.project, note: r.id, selected: !r.selected },
        }),
      )
      warn('')
    } catch (e) {
      warn(String(e))
    } finally {
      lock(false)
    }
  }
  return (
    <section className="usage">
      <h2>用在哪里</h2>
      {projects
        .filter((p) => item.projects.includes(p.id))
        .map((p) => {
          const rows = data.filter((r) => r.project === p.id)
          const decisions = rows.filter((r) => !r.ticket)
          return (
            <article key={p.id}>
              <b>{p.name}</b>
              {rows
                .filter((r) => r.ticket || r.selected)
                .map((r) => (
                  <p key={r.id}>
                    <small>{r.ticket ? '车票' : '决定'}</small>
                    {r.detail}
                  </p>
                ))}
              {decisions.length > 0 ? (
                <details>
                  <summary>标记相关决定</summary>
                  {decisions.map((r) => (
                    <label key={r.id}>
                      <input
                        type="checkbox"
                        checked={r.selected}
                        disabled={busy}
                        onChange={() => toggle(r)}
                      />
                      {r.detail}
                    </label>
                  ))}
                </details>
              ) : (
                !rows.length && <small>尚无车票或决定</small>
              )}
            </article>
          )
        })}
      {error && <small role="alert">{error}</small>}
    </section>
  )
}
const filters = {
  all: '全部',
  week: '近七天修改',
  orphan: '未归入项目',
  offline: '待重连',
  shared: '跨项目共用',
}
export type Smart = keyof typeof filters
type Rules = {
  by: By
  project: string | null
  group: string | null
  search: string
  smart: Smart
}
type Saved = [string, Rules]
export function Views({
  rules,
  apply,
}: {
  rules: Rules
  apply: (rules: Rules) => void
}) {
  const [list, set] = useState<Saved[]>([])
  const [name, edit] = useState<string>()
  const [error, warn] = useState('')
  async function sync(name?: string, query?: Rules) {
    try {
      set(await invoke<Saved[]>('media_views', { name, query }))
      warn('')
      edit(undefined)
    } catch (e) {
      warn(String(e))
    }
  }
  useEffect(() => {
    void sync()
  }, [])
  return (
    <section className="media-views">
      <div>
        {(Object.keys(filters) as Smart[]).map((k) => (
          <button
            key={k}
            aria-pressed={rules.smart === k}
            onClick={() =>
              apply({
                ...rules,
                smart: k,
                project: k === 'orphan' ? null : rules.project,
                group: null,
              })
            }
          >
            {filters[k]}
          </button>
        ))}
        {name === undefined ? (
          <button onClick={() => edit('')}>
            <Bookmark size={13} />
            保存视图
          </button>
        ) : (
          <form
            onSubmit={(e) => {
              e.preventDefault()
              void sync(name, rules)
            }}
          >
            <input
              autoFocus
              aria-label="视图名"
              placeholder="视图名称"
              maxLength={36}
              value={name}
              onChange={(e) => edit(e.currentTarget.value)}
            />
            <button disabled={!name.trim()}>保存</button>
            <button type="button" onClick={() => edit(undefined)}>
              取消
            </button>
          </form>
        )}
      </div>
      {list.length > 0 && (
        <div>
          <small>收藏的视图</small>
          {list.map(([title, q]) => (
            <span key={title}>
              <button onClick={() => apply(q)}>{title}</button>
              <button
                aria-label={'移除视图 ' + title}
                onClick={() => void sync(title)}
              >
                <X size={12} />
              </button>
            </span>
          ))}
        </div>
      )}
      {error && <small role="alert">{error}</small>}
    </section>
  )
}
