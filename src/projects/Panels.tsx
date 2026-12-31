import { onResume } from '../resume'
import { listen } from '@tauri-apps/api/event'
import { invoke } from '@tauri-apps/api/core'
import { Image, AppWindow } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import {
  ArrowUpRight,
  ChevronRight,
  FolderGit2,
  Layers3,
  LayoutDashboard,
  PanelTop,
  Play,
  Search,
} from 'lucide-react'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { useApps, appAction } from '../center/model'
import { Floating } from '../center/Widgets'
import { Icon, Dot } from '../ui'
import {
  api,
  description,
  progress,
  type Commands,
  type Summary,
  type Overview,
  type Action,
} from './model'

type PanelProps = { space: Overview; commands: Commands }
const current = getCurrentWindow()
const strip = <div className="strip" data-tauri-drag-region />

const scopes = ['全部', '项目', '方案', '应用', '素材'] as const
type Scope = (typeof scopes)[number]
type Hit = {
  key: string
  group: Scope
  label: string
  description: string
  icon: typeof Play
  action: () => Promise<void>
  project?: Summary
  match?: string
}
type MediaHit = { id: string; name: string; kind: string }

function rank(hits: Hit[], scope: Scope, text: string) {
  const query = text.toLowerCase()
  const words = query.split(/\s+/)
  return hits
    .flatMap((hit) => {
      if (scope !== '全部' && scope !== hit.group) return []
      const label = hit.label.toLowerCase()
      const name = hit.match?.toLowerCase() ?? label
      const haystack = label + ' ' + hit.description.toLowerCase()
      if (!words.every((word) => haystack.includes(word))) return []
      const score = !query
        ? 0
        : name === query
          ? 4
          : name.startsWith(query)
            ? 3
            : label.includes(query)
              ? 2
              : 1
      return [{ hit, score }]
    })
    .sort((a, b) => b.score - a.score)
    .map((x) => x.hit)
}
export function Quick({
  space,
  commands: { show, tell, refresh },
}: PanelProps) {
  const [query, setQuery] = useState('')
  const text = query.trim()
  const [scope, filter] = useState<Scope>('全部')
  const [selected, select] = useState('')
  const [pending, setPending] = useState(false)
  const field = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLDivElement>(null)
  const [reply, setReply] = useState<{
    text: string
    items: MediaHit[]
    error?: string
  }>()
  const searchMedia = !!text && (scope === '全部' || scope === '素材')
  function reset() {
    setQuery('')
    filter('全部')
    select('')
    setReply(undefined)
    tell('')
    if (list.current) list.current.scrollTop = 0
  }
  useEffect(() => {
    const focus = () => field.current?.focus()
    const stop = onResume(focus)
    const clear = listen('reset-panel', reset)
    focus()
    window.addEventListener('focus', focus)
    return () => {
      window.removeEventListener('focus', focus)
      stop()
      void clear.then((off) => off())
    }
  }, [])
  async function run(p: Summary, action?: Action, board = false) {
    // A cached panel may receive Return before the fresh snapshot. Only the
    // default current-project result depends on a still-current selection.
    const requireCurrent =
      !text &&
      !selected &&
      p.id === space.active &&
      (scope === '全部' || scope === '项目')
    if (action) {
      const message = await api.launch(p, action, requireCurrent)
      if (message) {
        tell(message)
        return refresh()
      }
    } else await api.select(p, !board, board, requireCurrent)
    await current.close()
  }
  const projects = [...space.projects].sort(
    (l, r) =>
      Number(r.id === space.active) - Number(l.id === space.active) ||
      (r.at ?? 0) - (l.at ?? 0),
  )
  useEffect(() => {
    if (!searchMedia) return
    let live = true
    const timer = window.setTimeout(() => {
      void invoke<MediaHit[]>('media_search', { search: text })
        .then((items) => {
          if (live) setReply({ text, items })
        })
        .catch(() => {
          if (live) setReply({ text, items: [], error: '素材搜索暂不可用' })
        })
    }, 120)
    return () => {
      live = false
      window.clearTimeout(timer)
    }
  }, [text, searchMedia])
  const { apps } = useApps(scope === '应用' || scope === '全部')
  const hits: Hit[] = []
  for (const p of projects)
    hits.push({
      key: 'resume:' + p.id,
      group: '项目',
      project: p,
      match: p.name,
      label: '继续 ' + p.name,
      description: p.busy ? progress(p) : description(p),
      icon: Play,
      action: () => run(p, { type: 'continue' }),
    })
  for (const p of projects)
    hits.push({
      key: 'ticket:' + p.id,
      group: '项目',
      project: p,
      match: '下一站 车票 ' + p.name,
      label: '下一站 · ' + p.name,
      description: '查看随票资料与待办',
      icon: FolderGit2,
      action: async () => {
        await invoke('select_project', {
          id: p.id,
          details: false,
          board: true,
          ticket: true,
        })
        await current.close()
      },
    })
  for (const p of projects)
    for (const plan of p.plans)
      hits.push({
        key: 'plan:' + p.id + ':' + plan.id,
        group: '方案',
        project: p,
        match: plan.name,
        label: p.name + ' · ' + plan.name,
        description: plan.labels.join('、'),
        icon: Layers3,
        action: () => run(p, { type: 'plan', id: plan.id }),
      })
  for (const p of projects)
    hits.push({
      key: 'details:' + p.id,
      group: '项目',
      project: p,
      label: p.name,
      description: '项目详情',
      icon: FolderGit2,
      action: () => run(p),
    })
  for (const p of projects)
    p.applications.forEach((name, index) =>
      hits.push({
        key: 'projectApp:' + p.id + ':' + index + ':' + name,
        group: '应用',
        project: p,
        label: name,
        description: p.name + ' · 启动应用',
        icon: AppWindow,
        action: () => run(p, { type: 'application', index }),
      }),
    )
  for (const app of apps)
    if (app.favorite || text || scope === '应用')
      hits.push({
        key: 'app:' + app.id,
        group: '应用',
        label: app.name,
        description: app.favorite
          ? '收藏应用'
          : app.running
            ? '切换应用'
            : '启动应用',
        icon: AppWindow,
        action: async () => {
          await appAction(app.id, 'open')
          await current.close()
        },
      })
  if (searchMedia && reply?.text === text)
    for (const m of reply.items)
      hits.push({
        key: 'asset:' + m.id,
        group: '素材',
        label: m.name,
        description: '素材 · ' + m.kind,
        icon: Image,
        action: async () => {
          await invoke('media_show', { id: m.id })
          await current.close()
        },
      })
  hits.push({
    key: 'main',
    group: '全部',
    label: '打开工作台',
    description: projects.length ? '主窗口' : '添加第一个项目',
    icon: LayoutDashboard,
    action: () => show('main'),
  })
  const results = rank(hits, scope, text)
  const active = Math.max(
    0,
    results.findIndex((x) => x.key === selected),
  )
  const currentHit = results[active]
  useEffect(() => {
    list.current?.children[active]?.scrollIntoView({ block: 'nearest' })
  }, [active, query, scope, currentHit?.key])
  async function choose(hit?: Hit, board = false) {
    if (!hit || pending) return
    setPending(true)
    try {
      if (board && hit.project) await run(hit.project, undefined, true)
      else await hit.action()
    } catch (e) {
      tell(String(e))
      void refresh()
    } finally {
      setPending(false)
    }
  }
  function changeScope(next: Scope) {
    filter(next)
    select('')
    field.current?.focus()
  }
  return (
    <div className="popup quick">
      {strip}
      <div className="search">
        <Search size={19} />
        <input
          ref={field}
          autoFocus
          aria-label="搜索项目、方案、应用或素材"
          role="combobox"
          aria-controls="results"
          aria-expanded={true}
          aria-activedescendant={currentHit ? 'option-' + active : undefined}
          placeholder="搜索项目、方案、应用或素材"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value)
            select('')
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing || e.keyCode === 229) return
            if (e.key === 'Tab') {
              e.preventDefault()
              changeScope(
                scopes[
                  (scopes.indexOf(scope) +
                    (e.shiftKey ? -1 : 1) +
                    scopes.length) %
                    scopes.length
                ],
              )
            }
            if (e.key === 'Enter' && !e.repeat) {
              e.preventDefault()
              void choose(currentHit, e.metaKey || e.ctrlKey)
            }
            if (
              (e.key === 'ArrowUp' || e.key === 'ArrowDown') &&
              results.length
            ) {
              e.preventDefault()
              select(
                results[
                  (active + (e.key === 'ArrowUp' ? -1 : 1) + results.length) %
                    results.length
                ].key,
              )
            }
          }}
        />
        <kbd>Esc</kbd>
      </div>
      <div className="quick-scopes" role="group" aria-label="搜索范围">
        {scopes.map((x) => (
          <button
            key={x}
            tabIndex={-1}
            aria-pressed={scope === x}
            onClick={() => changeScope(x)}
          >
            {x}
          </button>
        ))}
        <kbd>Tab 切换</kbd>
      </div>
      <div
        id="results"
        ref={list}
        className="hits"
        role="listbox"
        aria-label="搜索结果"
      >
        {results.map((r, i) => (
          <button
            key={r.key}
            tabIndex={-1}
            id={'option-' + i}
            role="option"
            aria-selected={i === active}
            disabled={pending}
            title={r.label + ' · ' + r.description}
            className={'hit ' + (i === active ? 'chosen' : '')}
            onMouseDown={(e) => e.preventDefault()}
            onClick={(e) => void choose(r, e.metaKey || e.ctrlKey)}
          >
            <Icon icon={r.icon} />
            <span className="truncate">{r.label}</span>
            <small className="truncate">{r.description}</small>
            <ChevronRight size={15} />
          </button>
        ))}
        {!results.length && (
          <p className="hint">
            {scope === '素材' && !text
              ? '输入素材文件名搜索'
              : searchMedia && reply?.text !== text
                ? '正在查找素材…'
                : (searchMedia && reply?.error) ||
                  '没有匹配项，试试其他关键词。'}
          </p>
        )}
      </div>
      <footer>
        <span>
          ↑ ↓ 选择 · 回车打开{currentHit?.project ? ' · ⌘↵ 只切换项目' : ''}
        </span>
        <span>{results.length} 项</span>
      </footer>
    </div>
  )
}

export function Widget({
  space,
  commands: { tell, refresh, show },
}: PanelProps) {
  const p =
    space.projects.find((p) => p.id === space.active) ?? space.projects[0]
  async function open(details: boolean) {
    if (!p) return show('main')
    try {
      if (details) await api.select(p, true)
      else {
        const message = await api.launch(p)
        if (message) tell(message)
        await refresh()
      }
    } catch (e) {
      tell(String(e))
      void refresh()
    }
  }
  return (
    <div className="popup widget workspace-widget">
      <Floating title="当前项目" tell={tell}>
        <div className="between" data-tauri-drag-region>
          <h2>当前项目</h2>
          <button className="link" onClick={() => open(true)}>
            {p ? '项目详情' : '打开工作台'}
            <ArrowUpRight size={14} />
          </button>
        </div>
        <div className="widget-project">
          <Icon icon={PanelTop} />
          <div className="grow">
            <b className="truncate" title={p?.name}>
              {p?.name || '尚未添加项目'}
            </b>
            <small className="truncate" title={p && description(p)}>
              {p ? '继续时 · ' + description(p) : '请在工作台选择主文件夹'}
            </small>
          </div>
        </div>
        <div className="widget-state">
          {p?.runTitle && (
            <small className="truncate" title={p.runTitle}>
              最近启动 · {p.runTitle}
            </small>
          )}
          {p && (
            <button className="link" onClick={() => open(true)}>
              <Dot on={!!p.total && p.done === p.total}>{progress(p)}</Dot>
              {!!p.at && <ChevronRight size={12} />}
            </button>
          )}
        </div>
        <button
          className="primary"
          disabled={p?.busy}
          onClick={() => open(false)}
        >
          <Play size={13} fill="currentColor" />
          {p?.busy ? '正在启动…' : p ? '继续工作' : '打开工作台'}
        </button>
      </Floating>
    </div>
  )
}
