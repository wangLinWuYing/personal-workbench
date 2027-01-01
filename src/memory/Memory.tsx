import { send, type Impact } from '../reports/model'
import { useEffect, useRef, useState, Fragment } from 'react'
import {
  ArrowUpRight,
  ChevronRight,
  ChevronLeft,
  FileText,
  GitCommitHorizontal,
  NotebookPen,
  Rocket,
  RefreshCw,
  Search,
  History,
  Radio,
} from 'lucide-react'
import { Week, useLocalClock } from './Week'
import { localDate } from './calendar'
import { Card } from '../ui'
import { type Actions, type Project, when } from '../projects/model'
import {
  check,
  edit,
  kinds,
  projectName,
  sources,
  useTimeline,
  useMemoryCard,
  type Entry,
  type Checkpoint,
} from './model'
import { Composer, Detail, ProjectSelect, stamp } from './Notes'

type Props = { a: Actions; projects: Project[]; scope: string | null }
const icons = {
  file: FileText,
  git: GitCommitHorizontal,
  action: Rocket,
  note: NotebookPen,
}
export function useRecord({ projects, a }: Props) {
  const [row, open] = useState<Entry>()
  const [toggle, setToggle] = useState(false)
  const [checking, setChecking] = useState(false)
  async function change(x: Entry) {
    if (checking) return
    setChecking(true)
    try {
      const affected = await send<Impact[]>('impact', { id: x.id })
      if (affected.length) {
        setToggle(true)
        open(x)
      } else {
        await edit({ type: 'toggle', id: x.id, revision: x.revision })
      }
    } catch (e) {
      a.tell(String(e))
    } finally {
      setChecking(false)
    }
  }
  const checkbox = (x: Entry) => (
    <input
      aria-label={x.done ? '恢复待办' : '完成待办'}
      type="checkbox"
      checked={x.done}
      disabled={checking}
      onChange={() => void change(x)}
    />
  )
  const dialog = row && (
    <Detail
      projects={projects}
      row={row}
      toggle={toggle}
      close={() => {
        open(undefined)
        setToggle(false)
      }}
    />
  )
  return { open, checkbox, dialog }
}

export function MemoryCard({ a, projects, scope }: Props) {
  const [tasks, choose] = useState(false)
  const { view, error } = useMemoryCard(scope, tasks)
  const next = !tasks && scope && view?.pending ? view.items[0] : null
  const { open, checkbox, dialog } = useRecord({ projects, a, scope })
  return (
    <Card
      title={
        tasks ? '未完成待办' + (view ? ' · ' + view.pending : '') : '工作记忆'
      }
      extra={
        <div className="memo-line memory-switch">
          <button
            className="todo-tab"
            onClick={() => choose(!tasks)}
            title={tasks ? '切回最近记录' : '仅看未完成待办'}
          >
            {tasks ? '最近记录' : '待办'}
            {!tasks && <b>{view?.pending ?? '–'}</b>}
          </button>
          <button className="link" onClick={() => a.memory(scope, tasks)}>
            {tasks ? '全部待办' : '时间线'}
            <ChevronRight size={13} />
          </button>
        </div>
      }
    >
      <div className="memory-list">
        {view?.items.length ? (
          view.items.map((x) => (
            <div key={x.id} className="memory-entry">
              {(tasks || next === x) && checkbox(x)}
              <button className="grow" onClick={() => open(x)}>
                <span className="grow">
                  <b className="truncate" title={x.detail}>
                    {tasks || next === x ? (
                      x.detail
                    ) : (
                      <>
                        {scope ? '' : projectName(x, projects) + ' · '}
                        {x.done ? '已完成' : x.title}
                      </>
                    )}
                  </b>
                  <small className="truncate">
                    {next === x
                      ? '接着做 · 最近一条未完成待办'
                      : tasks
                        ? scope
                          ? '待办'
                          : projectName(x, projects)
                        : sources[x.source] + ' · ' + x.detail}
                  </small>
                </span>
                <small>{when(x.observed)}</small>
              </button>
            </div>
          ))
        ) : (
          <p>
            {error ??
              (!view
                ? '正在读取…'
                : tasks
                  ? '当前没有未完成的待办。'
                  : '项目文件变化、启动结果和手动笔记会出现在这里。')}
          </p>
        )}
      </div>
      {dialog}
    </Card>
  )
}

function Monitoring({
  states,
  projects,
}: {
  states: Checkpoint[]
  projects: Project[]
}) {
  return (
    <Card title="自动记录" style="memo-monitor" extra={<Radio size={16} />}>
      <div>
        {states.map((x) => (
          <div className="memo-status" key={x.project}>
            <div className="memo-line">
              <b className="truncate grow">
                {projects.find((p) => p.id === x.project)?.name}
              </b>
              <small
                className={x.issue ? 'problem' : x.watching ? 'watching' : ''}
              >
                {x.issue
                  ? '读取异常'
                  : x.watching
                    ? '监听中'
                    : x.checked
                      ? '定时补查'
                      : '准备中'}
              </small>
            </div>
            {x.checked && (
              <small title={stamp(x.checked)}>
                上次检查 · {when(x.checked)}
              </small>
            )}
            {x.issue && <p className="problem">{x.issue}</p>}
          </div>
        ))}
      </div>
      <p>
        自动记录保留 90 天，手动笔记长期保留。仅检查项目主目录，记录文件信息与
        Git 提交摘要，不读取文件正文。
      </p>
    </Card>
  )
}
function dayStart(days: number) {
  const d = new Date()
  d.setDate(d.getDate() - days + 1)
  return d.setHours(0, 0, 0, 0) / 1000
}
function day(t: number) {
  const d = new Date(t * 1000)
  const label = d.toLocaleDateString('zh-CN', {
    year: 'numeric',
    month: 'long',
    day: 'numeric',
    weekday: 'short',
  })
  return t >= dayStart(1)
    ? '今天 · ' + label
    : t >= dayStart(2)
      ? '昨天 · ' + label
      : label
}
const size = 30
const ranges = [
  [0, '全部'],
  [1, '今天'],
  [7, '近 7 天'],
  [30, '近 30 天'],
  [-1, '指定日期'],
] as const
export function MemoryPage({
  a,
  projects,
  scope,
  setScope,
  active,
  pendingOnly,
  initialDate,
}: Props & {
  initialDate?: string
  pendingOnly: boolean
  setScope: (p: string | null) => void
  active?: string
}) {
  const { open, checkbox, dialog } = useRecord({ projects, a, scope })
  const now = useLocalClock()
  const [days, range] = useState(initialDate ? -1 : 0)
  const [date, pickDate] = useState(() => initialDate ?? localDate(now))
  const start = new Date(date + 'T00:00:00')
  const end = new Date(
    start.getFullYear(),
    start.getMonth(),
    start.getDate() + 1,
  )
  const [filter, choose] = useState(pendingOnly ? 'pending' : '')
  const [text, type] = useState('')
  const [search, find] = useState('')
  const [busy, checking] = useState(false)
  const [offset, page] = useState(0)
  const top = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const t = setTimeout(() => {
      find(text)
      page(0)
    }, 200)
    return () => clearTimeout(t)
  }, [text])
  const { view, error } = useTimeline({
    project: scope,
    limit: size,
    offset,
    kind: filter in kinds ? filter : null,
    todoDone:
      filter === 'pending' ? false : filter === 'done' ? true : undefined,
    source: filter === 'catchup' ? filter : null,
    search,
    from:
      days === -1 ? start.getTime() / 1000 : days ? dayStart(days) : undefined,
    until: days === -1 ? end.getTime() / 1000 : undefined,
  })
  useEffect(() => {
    if (view && offset > 0 && offset >= view.total)
      page(Math.max(0, offset - size))
  }, [view, offset])
  function go(n: number) {
    page(n)
    top.current?.scrollIntoView({ block: 'start' })
  }
  function reset() {
    type('')
    find('')
    range(0)
    choose('')
    go(0)
  }
  async function refresh() {
    checking(true)
    try {
      const { added, failed } = await check(scope)
      a.tell(
        '补查新增 ' +
          added +
          ' 条记录' +
          (failed ? '，' + failed + ' 个项目读取异常' : ''),
      )
    } catch (e) {
      a.tell(String(e))
    } finally {
      checking(false)
    }
  }
  return (
    <>
      <div className="memo-line memo-bar" ref={top}>
        <ProjectSelect
          projects={projects}
          all
          value={scope ?? ''}
          select={(id) => {
            setScope(id || null)
            page(0)
          }}
        />
        <div className="segmented">
          {ranges.map(([n, title]) => (
            <button
              key={n}
              aria-pressed={days === n}
              onClick={() => {
                range(n)
                page(0)
              }}
            >
              {title}
            </button>
          ))}
        </div>
        <span className="grow" />
        <button className="link" onClick={() => a.reports(scope)}>
          汇总
        </button>
        <button disabled={busy || !projects.length} onClick={refresh}>
          <RefreshCw size={14} />
          {busy ? '补查中…' : scope ? '补查项目' : '全部补查'}
        </button>
      </div>
      {days === -1 && (
        <Week
          now={now}
          scope={scope}
          selected={date}
          choose={(key) => {
            pickDate(key)
            page(0)
          }}
        />
      )}
      <div className="memo-grid">
        <Card
          title="时间线"
          style="memo-feed"
          extra={<small>按发现时间 · {view?.total ?? '…'} 条</small>}
        >
          <div className="memo-line memo-tools">
            <label className="grow">
              <Search size={15} />
              <input
                type="search"
                value={text}
                maxLength={200}
                onChange={(e) => type(e.target.value)}
                placeholder="搜索记录"
                aria-label="搜索记录"
              />
            </label>
            <select
              aria-label="筛选记录"
              value={filter}
              onChange={(e) => {
                choose(e.target.value)
                page(0)
              }}
            >
              <option value="">全部类型</option>
              <option value="pending">未完成待办</option>
              <option value="done">已完成待办</option>
              {Object.entries(kinds).map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
              <option value="catchup">仅看补查</option>
            </select>
          </div>
          {days === -1 && (
            <label className="memo-line memo-day">
              发现日期
              <input
                type="date"
                min="1970-01-01"
                value={date}
                onChange={(e) => {
                  if (e.target.value && e.target.validity.valid) {
                    pickDate(e.target.value)
                    page(0)
                  }
                }}
              />
            </label>
          )}
          {error ? (
            <div className="inline-error">{error}</div>
          ) : !view ? (
            <p className="hint">正在读取…</p>
          ) : !view.items.length ? (
            <div className="memo-empty">
              <History size={28} />
              {filter || days || search ? (
                <>
                  <b>没有匹配的记录</b>
                  <button onClick={reset}>清除筛选</button>
                </>
              ) : projects.length ? (
                <>
                  <b>等待第一条记录</b>
                  <p>
                    首次检查只建立文件清单。试着修改项目文件，或写下今天的进展。
                  </p>
                </>
              ) : (
                <>
                  <b>从一个项目开始</b>
                  <p>添加项目后，工作台会在本机记录文件变化和启动结果。</p>
                </>
              )}
            </div>
          ) : (
            view.items.map((x, i) => {
              const project =
                !x.archived && projects.find((p) => p.id === x.project)
              const Icon = icons[x.kind]
              const todo = x.kind === 'note' && x.title === '待办'
              const date = day(x.observed)
              return (
                <Fragment key={x.id}>
                  {(!i || date !== day(view.items[i - 1].observed)) && (
                    <div className="memo-date">{date}</div>
                  )}
                  <div className={'memo-item ' + x.kind}>
                    {todo ? (
                      checkbox(x)
                    ) : (
                      <span>
                        <Icon size={16} />
                      </span>
                    )}
                    <button className="grow" onClick={() => open(x)}>
                      <span className="memo-line">
                        <b className="truncate">
                          {x.done ? '已完成' : x.title}
                        </b>
                        <small className={'memo-origin ' + x.source}>
                          {sources[x.source]}
                        </small>
                        <small className="truncate grow">
                          {scope ? '' : projectName(x, projects)}
                        </small>
                        <time title={'发现于 ' + stamp(x.observed)}>
                          {new Date(x.observed * 1000).toLocaleTimeString(
                            'zh-CN',
                            {
                              hour12: false,
                              hour: '2-digit',
                              minute: '2-digit',
                            },
                          )}
                        </time>
                      </span>
                      <span
                        className={
                          'truncate memo-text' + (x.done ? ' done' : '')
                        }
                      >
                        {x.detail}
                      </span>
                    </button>
                    {project && (
                      <button
                        className="return-project"
                        title={'回到项目 · ' + project.name + '（不启动应用）'}
                        aria-label={'回到项目 · ' + project.name}
                        onClick={() => a.board(project)}
                      >
                        <ArrowUpRight size={15} />
                      </button>
                    )}
                  </div>
                </Fragment>
              )
            })
          )}
          {view && view.total > size && (
            <div className="memo-line memo-pager">
              <button
                aria-label="上一页"
                disabled={offset === 0}
                onClick={() => go(offset - size)}
              >
                <ChevronLeft size={15} />
              </button>
              <small>
                {offset / size + 1} / {Math.ceil(view.total / size)}
              </small>
              <button
                aria-label="下一页"
                disabled={offset + size >= view.total}
                onClick={() => go(offset + size)}
              >
                <ChevronRight size={15} />
              </button>
            </div>
          )}
        </Card>
        <div className="memo-side">
          {projects.length ? (
            <>
              <Composer
                projects={projects}
                active={active}
                scope={scope}
                saved={(title) => {
                  reset()
                  if (filter === 'pending' && title === '待办')
                    choose('pending')
                  a.tell('已保存到本机')
                }}
              />
              {view && <Monitoring states={view.states} projects={projects} />}
            </>
          ) : (
            <Card title="快速笔记" style="memo-start">
              <p>选择主文件夹，开始记录项目的决定、验证结果和待办。</p>
              <button
                className="primary"
                onClick={() => a.edit({ tab: 'info' })}
              >
                添加项目
              </button>
            </Card>
          )}
        </div>
      </div>
      {dialog}
    </>
  )
}
