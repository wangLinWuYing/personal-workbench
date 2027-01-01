import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  ArrowLeft,
  ArrowRight,
  ArrowUpToLine,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  CircleCheck,
  Inbox,
  Paperclip,
  Plus,
  Search,
  Sun,
  Timer,
  X,
} from 'lucide-react'
import { Modal } from './Assets'
import { useRecord } from '../memory/Memory'
import { useMemory, type Entry } from '../memory/model'
import { useLocalClock } from '../memory/Week'
import { Recap, composeRecap, type Line } from './Recap'
import { localDate, weekEnding } from '../memory/calendar'
import { ProjectMark } from '../projects/ProjectPage'
import type { Actions, Project } from '../projects/model'
import './day-plan.css'

type Props = {
  projects: Project[]
  active: Project
  scope: string | null
  a: Actions
}
type Item = {
  entry: Entry
  position: number | null
  planned: number | null
  completed: number | null
  pins: number
}
type Lane = { total: number; offset: number; items: Item[] }
type Plan = { inbox: Lane; today: Lane; finished: Lane }
const lanes = [
  ['inbox', '待安排', Inbox],
  ['today', '今天做', Sun],
  ['finished', '今天完成', CircleCheck],
] as const
type Move = 'inbox' | 'today' | 'first'
const empty = {
  inbox: '没有待安排的事项',
  today: '从待安排中选一件，或直接新建。',
  finished: '完成的待办会出现在这里。',
}
const preference = 'workbench.dayPlan.collapsed'
const initial = () => {
  try {
    return localStorage.getItem(preference) !== '1'
  } catch {
    return true
  }
}

export function DayPlan(props: Props) {
  const [expanded, show] = useState(initial)
  return (
    <section className="day-plan" aria-label="今日安排">
      <div className="day-toolbar">
        <button
          className="plan-fold"
          aria-expanded={expanded}
          onClick={() => {
            show(!expanded)
            try {
              localStorage.setItem(preference, expanded ? '1' : '0')
            } catch {
              /* keep in memory */
            }
          }}
        >
          今日安排 <ChevronDown size={15} />
        </button>
        {!expanded && <small>查看待办与今日进度</small>}
      </div>
      {expanded && <Planner {...props} />}
    </section>
  )
}

function Planner({ projects, active, scope, a }: Props) {
  const now = useLocalClock()
  const { edges } = weekEnding(now)
  const from = edges[72],
    until = edges[84]
  const [filter, choose] = useState('')
  const project = scope ?? projects.find((p) => p.id === filter)?.id ?? null
  const [text, type] = useState('')
  const [search, find] = useState('')
  const [searching, showSearch] = useState(false)
  const [offsets, page] = useState([0, 0, 0])
  const [mobile, switchLane] = useState<keyof Plan>('today')
  const [recap, setRecap] = useState<{ initial: string; scope: string }>()
  const [create, compose] = useState(false)
  const [owner, pick] = useState(active.id)
  const [task, write] = useState('')
  const [busy, lock] = useState(false)
  const [message, say] = useState('')
  const [failure, fail] = useState('')
  const [revision, refresh] = useState(0)
  const input = useRef<HTMLInputElement>(null)
  const form = useRef<HTMLTextAreaElement>(null)
  const { view, error } = useMemory<Plan>(
    'day_plan',
    { query: { project, from, until, offsets, search } },
    100,
    revision,
  )
  const { open, checkbox, dialog } = useRecord({ projects, a, scope: project })
  useEffect(() => {
    if (text.trim() === search) return
    const timer = window.setTimeout(() => {
      find(text.trim())
      page([0, 0, 0])
    }, 170)
    return () => window.clearTimeout(timer)
  }, [text, search])
  useEffect(() => {
    if (searching) input.current?.focus()
  }, [searching])
  useEffect(() => {
    if (create) form.current?.focus()
  }, [create])
  const visible = project ? projects.find((p) => p.id === project) : active
  const reset = () => {
    page([0, 0, 0])
    fail('')
    say('')
  }
  async function arrange(change: object, destination: Move, added = false) {
    if (busy) return
    lock(true)
    fail('')
    say('')
    try {
      await invoke('arrange', { change })
      if (added) {
        compose(false)
        write('')
        type('')
        find('')
        showSearch(false)
      }
      switchLane(destination === 'inbox' ? 'inbox' : 'today')
      // The backend clamps offsets to the last page, even after clearing a filter.
      const next = destination === 'today' ? Number.MAX_SAFE_INTEGER : 0
      page([0, next, 0])
      say(
        destination === 'first'
          ? '已排到最前'
          : destination === 'today'
            ? '已加入今天'
            : '已移回待安排',
      )
    } catch (e) {
      fail(String(e))
    } finally {
      refresh((n) => n + 1)
      lock(false)
    }
  }
  function move(item: Item, destination: Move) {
    const { id, revision, project } = item.entry
    return arrange(
      {
        type: 'move',
        project,
        note: id,
        revision,
        position: item.position,
        destination,
      },
      destination,
    )
  }
  async function start(item: Item) {
    if (busy) return
    lock(true)
    say('')
    fail('')
    try {
      await invoke('focus_session', {
        request: {
          type: 'fromTodo',
          project: item.entry.project,
          note: item.entry.id,
          revision: item.entry.revision,
        },
      })
      await a.refresh()
      say('已开始专注 25 分钟')
    } catch (e) {
      fail(String(e))
    } finally {
      lock(false)
    }
  }
  async function finish() {
    if (busy) return
    lock(true)
    fail('')
    try {
      const lines = await invoke<Line[]>('day_recap', {
        query: { project, from, until, offsets, search },
      })
      if (!lines.length) throw Error('暂无可整理的内容，请刷新安排')
      setRecap({
        initial: composeRecap(lines, localDate(now)),
        scope:
          (project ? (visible?.name ?? '所选项目') : '全部项目') +
          (search ? ' · 搜索「' + search + '」' : ''),
      })
    } catch (e) {
      fail(String(e))
    } finally {
      lock(false)
    }
  }
  function add() {
    if (!task.trim() || busy || !owner) return
    void arrange({ type: 'add', project: owner, detail: task }, 'today', true)
  }
  const finished = view?.finished.total ?? 0
  const total = finished + (view?.today.total ?? 0)
  return (
    <>
      <div className="plan-tools">
        {view && total > 0 && !search && (
          <div
            className="plan-progress"
            title="今日完成数 / 今日完成与剩余安排之和"
          >
            <progress max={total} value={finished} aria-label="今日进度" />
            <small>
              {finished} / {total}
            </small>
          </div>
        )}
        <div className="grow" />
        {searching && (
          <input
            type="search"
            aria-label="搜索安排"
            ref={input}
            value={text}
            maxLength={100}
            placeholder="搜索待办"
            onChange={(e) => type(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape' && !e.nativeEvent.isComposing) {
                type('')
                showSearch(false)
              }
            }}
          />
        )}
        <button
          title={searching ? '收起搜索' : '搜索待办'}
          aria-label={searching ? '收起搜索' : '搜索待办'}
          onClick={() => {
            type('')
            showSearch(!searching)
          }}
        >
          {searching ? <X size={15} /> : <Search size={15} />}
        </button>
        {!scope && (
          <select
            aria-label="安排范围"
            value={project ?? ''}
            onChange={(e) => {
              choose(e.target.value)
              reset()
            }}
          >
            <option value="">全部项目</option>
            {projects.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        )}
        <button
          className="plan-recap"
          title="整理今日完成与待续事项"
          onClick={finish}
          disabled={!total || busy || text.trim() !== search}
        >
          收工小结
        </button>
        <button
          className="plan-add"
          disabled={busy}
          onClick={() => {
            pick(visible?.id ?? active.id)
            fail('')
            compose(true)
          }}
        >
          <Plus size={15} />
          添加待办
        </button>
      </div>
      {error && (
        <div className="plan-status" role="alert">
          {error} <button onClick={() => refresh((n) => n + 1)}>重试</button>
        </div>
      )}
      {!create && failure && (
        <div className="plan-status" role="alert">
          {failure}
        </div>
      )}
      <span className="plan-feedback" role="status">
        {message}
      </span>
      {!view && !error && <div className="plan-wait">正在读取安排…</div>}
      {view && (
        <>
          <div className="plan-tabs">
            {lanes.map(([key, title]) => (
              <button
                key={key}
                aria-pressed={mobile === key}
                onClick={() => switchLane(key)}
              >
                {title} {view[key].total}
              </button>
            ))}
          </div>
          <div className="plan-columns">
            {lanes.map(([key, title, Icon], index) => {
              const lane = view[key]
              const turn = (d: number) =>
                page((prev) =>
                  prev.map((v, i) => (i === index ? lane.offset + d : v)),
                )
              return (
                <section
                  key={key}
                  className={'plan-lane ' + key}
                  data-visible={mobile === key}
                  aria-label={title}
                >
                  <div className="lane-head">
                    <Icon size={15} />
                    <b>{title}</b>
                    <small>{lane.total}</small>
                    {lane.total > 12 && (
                      <div className="lane-pages">
                        <button
                          disabled={!lane.offset}
                          aria-label={title + '上一页'}
                          onClick={() => turn(-12)}
                        >
                          <ChevronLeft size={14} />
                        </button>
                        <span>
                          {1 + lane.offset / 12}/{Math.ceil(lane.total / 12)}
                        </span>
                        <button
                          disabled={lane.offset + 12 >= lane.total}
                          aria-label={title + '下一页'}
                          onClick={() => turn(12)}
                        >
                          <ChevronRight size={14} />
                        </button>
                      </div>
                    )}
                  </div>
                  <div className="lane-body" key={lane.offset}>
                    {!lane.total && (
                      <div className="plan-blank">
                        {search ? '没有匹配的待办' : empty[key]}
                      </div>
                    )}
                    {lane.items.map((item, i) => {
                      const e = item.entry
                      const p = projects.find((x) => x.id === e.project)
                      if (!p) return null
                      const carried =
                        item.planned != null && item.planned < from
                      return (
                        <article key={e.id} className="plan-item">
                          <div className="plan-line">
                            {checkbox(e)}
                            <button
                              className="plan-text"
                              title={e.detail}
                              onClick={() => open(e)}
                            >
                              {e.detail}
                            </button>
                            {key === 'inbox' && (
                              <button
                                title="安排到今天"
                                aria-label={'安排到今天 · ' + e.detail}
                                disabled={busy}
                                onClick={() => move(item, 'today')}
                              >
                                <ArrowRight size={16} />
                              </button>
                            )}
                            {key === 'today' && (
                              <>
                                {i + lane.offset > 0 && (
                                  <button
                                    title="排到最前"
                                    disabled={busy}
                                    onClick={() => move(item, 'first')}
                                  >
                                    <ArrowUpToLine size={15} />
                                  </button>
                                )}
                                <button
                                  title="移回待安排"
                                  disabled={busy}
                                  onClick={() => move(item, 'inbox')}
                                >
                                  <ArrowLeft size={15} />
                                </button>
                              </>
                            )}
                          </div>
                          <div className="plan-source">
                            <button
                              className="plan-owner"
                              title={'进入 ' + p.name}
                              onClick={() => a.board(p)}
                            >
                              <ProjectMark p={p} />
                              <span className="truncate">{p.name}</span>
                            </button>
                            {key === 'today' && carried && <small>接续</small>}
                            {item.pins > 0 && !e.done && (
                              <button
                                title="打开这张车票"
                                onClick={() => a.openTicket(p, e.id)}
                              >
                                <Paperclip size={13} />
                                {item.pins}
                              </button>
                            )}
                            {key === 'today' && (
                              <button
                                className="plan-focus"
                                title="以此待办开始 25 分钟专注"
                                disabled={busy}
                                onClick={() => start(item)}
                              >
                                <Timer size={13} />
                                专注
                              </button>
                            )}
                            {item.completed && (
                              <small>
                                {new Date(
                                  item.completed * 1000,
                                ).toLocaleTimeString('zh-CN', {
                                  hour: '2-digit',
                                  minute: '2-digit',
                                  hour12: false,
                                })}
                              </small>
                            )}
                          </div>
                        </article>
                      )
                    })}
                  </div>
                </section>
              )
            })}
          </div>
        </>
      )}
      {dialog}
      {recap && <Recap {...recap} close={() => setRecap(undefined)} />}
      {create && (
        <Modal
          title="添加到今天"
          style="plan-compose"
          close={() => {
            if (!busy) {
              compose(false)
              write('')
              fail('')
            }
          }}
        >
          <div className="sheet-body">
            <label>
              所属项目
              <select
                value={owner}
                disabled={busy || !!project}
                onChange={(e) => pick(e.target.value)}
              >
                {projects.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
            </label>
            <textarea
              aria-label="待办内容"
              ref={form}
              value={task}
              maxLength={12000}
              disabled={busy}
              placeholder="写下要完成的一件事"
              onChange={(e) => write(e.target.value)}
              onKeyDown={(e) => {
                if (
                  (e.metaKey || e.ctrlKey) &&
                  e.key === 'Enter' &&
                  !e.nativeEvent.isComposing &&
                  !e.repeat
                ) {
                  e.preventDefault()
                  add()
                }
              }}
            />
            {failure && (
              <small role="alert" className="danger">
                {failure}
              </small>
            )}
          </div>
          <div className="sheet-actions">
            <small className="grow">同步到项目待办 · ⌘ / Ctrl + Enter</small>
            <button
              disabled={
                busy || !task.trim() || !projects.some((p) => p.id === owner)
              }
              className="primary"
              onClick={add}
            >
              <Check size={15} />
              加入今天
            </button>
          </div>
        </Modal>
      )}
    </>
  )
}
