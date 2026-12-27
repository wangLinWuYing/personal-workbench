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

export function Quick({
  space,
  commands: { show, tell, refresh },
}: PanelProps) {
  const [query, setQuery] = useState('')
  const [selected, select] = useState(0)
  const [pending, setPending] = useState(false)
  const field = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const focus = () => field.current?.focus()
    focus()
    window.addEventListener('focus', focus)
    return () => window.removeEventListener('focus', focus)
  }, [])
  async function run(p: Summary, action?: Action) {
    if (action) {
      const message = await api.launch(p, action)
      if (message) {
        tell(message)
        return refresh()
      }
    } else await api.select(p, true)
    await current.close()
  }
  const projects = [...space.projects].sort(
    (l, r) =>
      Number(r.id === space.active) - Number(l.id === space.active) ||
      (r.at ?? 0) - (l.at ?? 0),
  )
  const [media, setMedia] = useState<
    { id: string; name: string; kind: string }[]
  >([])
  useEffect(() => {
    let live = true
    setMedia([])
    if (!query.trim()) return
    const timer = window.setTimeout(
      () =>
        invoke<typeof media>('media_search', { search: query })
          .then((items) => {
            if (live) setMedia(items)
          })
          .catch(() => {}),
      160,
    )
    return () => {
      live = false
      window.clearTimeout(timer)
    }
  }, [query])
  const { apps } = useApps()
  const results = [
    ...projects.map((p) => ({
      label: '继续 ' + p.name,
      description: p.busy ? progress(p) : description(p),
      action: () => run(p, { type: 'continue' }),
      icon: Play,
    })),
    ...projects.flatMap((p) =>
      p.plans.map((plan) => ({
        label: p.name + ' · ' + plan.name,
        description: plan.labels.join('、'),
        action: () => run(p, { type: 'plan', id: plan.id }),
        icon: Layers3,
      })),
    ),
    ...projects.map((p) => ({
      label: p.name,
      description: '项目详情',
      action: () => run(p),
      icon: FolderGit2,
    })),
    ...projects.flatMap((p) =>
      p.applications.map((name, index) => ({
        label: name,
        description: p.name + ' · 启动应用',
        action: () => run(p, { type: 'application', index }),
        icon: AppWindow,
      })),
    ),
    ...apps
      .filter((app) => app.favorite || query.trim())
      .map((app) => ({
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
      })),
    ...media.map((m) => ({
      label: m.name,
      description: '素材 · ' + m.kind,
      icon: Image,
      action: async () => {
        await invoke('media_show', { id: m.id })
        await current.close()
      },
    })),
    {
      label: '打开工作台',
      description: projects.length ? '主窗口' : '添加第一个项目',
      action: () => show('main'),
      icon: LayoutDashboard,
    },
  ].filter((r) =>
    query
      .trim()
      .toLowerCase()
      .split(/\s+/)
      .every((word) =>
        (r.label + ' ' + r.description).toLowerCase().includes(word),
      ),
  )
  const active = Math.min(selected, Math.max(0, results.length - 1))
  useEffect(() => {
    list.current?.children[active]?.scrollIntoView({ block: 'nearest' })
  }, [active, query])
  async function choose(i: number) {
    if (!results[i] || pending) return
    setPending(true)
    try {
      await results[i].action()
    } catch (e) {
      tell(String(e))
      void refresh()
    } finally {
      setPending(false)
    }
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
          aria-activedescendant={
            results.length ? 'option-' + active : undefined
          }
          placeholder="搜索项目、方案、应用或素材"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value)
            select(0)
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return
            if (e.key === 'Enter' && !e.repeat) {
              e.preventDefault()
              void choose(active)
            }
            if (
              (e.key === 'ArrowUp' || e.key === 'ArrowDown') &&
              results.length
            ) {
              e.preventDefault()
              select(
                (active + (e.key === 'ArrowUp' ? -1 : 1) + results.length) %
                  results.length,
              )
            }
          }}
        />
        <kbd>Esc</kbd>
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
            key={i}
            id={'option-' + i}
            role="option"
            aria-selected={i === active}
            disabled={pending}
            title={r.label + ' · ' + r.description}
            className={'hit ' + (i === active ? 'chosen' : '')}
            onClick={() => choose(i)}
          >
            <Icon icon={r.icon} />
            <span className="truncate">{r.label}</span>
            <small className="truncate">{r.description}</small>
            <ChevronRight size={15} />
          </button>
        ))}
        {!results.length && (
          <p className="hint">没有匹配项，试试项目名或方案名。</p>
        )}
      </div>
      <footer>
        <span>↑ ↓ 选择 · 回车打开 · Esc 关闭</span>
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
