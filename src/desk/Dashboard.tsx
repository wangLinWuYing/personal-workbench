import { DayPlan } from './DayPlan'
import { Journey } from './Journey'
import { MemoryCard } from '../memory/Memory'
import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  AppWindow,
  ArrowDown,
  ArrowUp,
  ArrowUpRight,
  Check,
  ChevronRight,
  Columns2,
  FolderPlus,
  Image,
  Layers,
  Maximize2,
  Minus,
  Plus,
  RefreshCw,
  Settings2,
} from 'lucide-react'
import { useApps } from '../center/model'
import { Favorite, MiniServices } from '../center/Widgets'
import { Card, Icon } from '../ui'
import {
  ProjectMark,
  Resources,
  SavedPlans,
  Results,
} from '../projects/ProjectPage'
import {
  api,
  description,
  progress,
  when,
  type Actions,
  type Project,
} from '../projects/model'
import { Gallery, Modal } from './Assets'
import { useImage, useMedia, size } from './media'

const modes = { global: '全局', dev: '开发', design: '设计', office: '办公' }
const modules = {
  recent: '最近项目',
  memory: '工作记忆',
  apps: '常用应用',
  assets: '最近素材',
  services: '后台服务',
  resources: '关联资源',
  plans: '启动方案',
  results: '启动结果',
}
type Mode = keyof typeof modes
type Module = keyof typeof modules
type Tile = { kind: Module; wide: boolean }
type Layout = {
  mode: Mode
  version: number
  tiles: Tile[]
  custom: boolean
  pending: boolean
  added: Tile[]
  template: Tile[]
}
type Edit =
  | { type: 'read' }
  | { type: 'select'; mode: Mode }
  | ({ mode: Mode; version: number } & (
      | { type: 'save'; tiles: Tile[] }
      | { type: 'reset' }
      | { type: 'sync'; append: boolean }
    ))
const modeList = Object.keys(modes) as Mode[]
const moduleList = Object.keys(modules) as Module[]
// Only the main window can edit layouts. Invalidate all followers after a write.
const layouts = new Map<string | null, Layout>()
const loading = new Map<string | null, Promise<Layout>>()
export function prepareLayout(project: string | null) {
  const cached = layouts.get(project)
  if (cached) return Promise.resolve(cached)
  const existing = loading.get(project)
  if (existing) return existing
  const promise = request(project, 'global', { type: 'read' })
    .then((value) => {
      if (loading.get(project) === promise) {
        if (layouts.size >= 16) layouts.delete(layouts.keys().next().value!)
        layouts.set(project, value)
      }
      return value
    })
    .finally(() => {
      if (loading.get(project) === promise) loading.delete(project)
    })
  loading.set(project, promise)
  return promise
}
async function request(project: string | null, template: Mode, edit: Edit) {
  const result = await invoke<Layout>('desk_layout', {
    project,
    template,
    edit,
  })
  if (edit.type !== 'read') {
    layouts.clear()
    loading.clear()
    if (project || template === 'global') layouts.set(project, result)
  }
  return result
}
function rows(tiles: Tile[]) {
  const result: Tile[][] = []
  for (const tile of tiles) {
    const prev = result[result.length - 1]
    if (!tile.wide && prev?.length === 1 && !prev[0].wide) prev.push(tile)
    else result.push([tile])
  }
  return result
}
type EditorProps = {
  project: string | null
  layout: Layout
  close: () => void
  saved: (layout: Layout) => void
}
function Customize({ project, layout, close, saved }: EditorProps) {
  const [base, setBase] = useState(layout)
  const [items, set] = useState(layout.tiles)
  const [error, warn] = useState('')
  const [pending, busy] = useState(false)
  const [reset, ask] = useState(false)
  const dirty = JSON.stringify(items) !== JSON.stringify(base.tiles)
  async function load(mode: Mode) {
    busy(true)
    warn('')
    ask(false)
    try {
      const next = await request(null, mode, { type: 'read' })
      setBase(next)
      set(next.tiles)
    } catch (e) {
      warn(String(e))
    } finally {
      busy(false)
    }
  }
  async function save(restore = false) {
    busy(true)
    warn('')
    try {
      const { mode, version } = base
      const next = await request(
        project,
        mode,
        restore
          ? { type: 'reset', mode, version }
          : { type: 'save', mode, version, tiles: items },
      )
      saved(next)
    } catch (e) {
      warn(String(e))
    } finally {
      busy(false)
    }
  }
  function move(i: number, d: number) {
    const next = items.slice()
    next.splice(i + d, 0, ...next.splice(i, 1))
    set(next)
  }
  return (
    <Modal
      title={project ? '自定义项目首页' : '编辑布局与模板'}
      close={close}
      style="layout-dialog"
    >
      <div className="sheet-body">
        {!project && (
          <div className="segmented">
            {modeList.map((m) => (
              <button
                key={m}
                disabled={pending || dirty}
                aria-pressed={base.mode === m}
                onClick={() => load(m)}
              >
                {modes[m]}
                {m === 'global' ? '首页' : '模板'}
              </button>
            ))}
          </div>
        )}
        <p className="hint">
          {project
            ? '仅调整本项目的「' + modes[base.mode] + '」布局。'
            : '跟随此布局的项目会自动更新，自定义项目只收到提示。'}
          单独一张卡会铺满该行。
        </p>
        <div className="layout-preview">
          {rows(items).map((row) => (
            <div key={row[0].kind} className="desk-row">
              {row.map((t) => {
                const i = items.indexOf(t)
                return (
                  <div key={t.kind} className="layout-tile">
                    <b>{modules[t.kind]}</b>
                    <div className="inline">
                      <button
                        className="square"
                        aria-label={'前移' + modules[t.kind]}
                        title="前移"
                        disabled={i === 0}
                        onClick={() => move(i, -1)}
                      >
                        <ArrowUp size={15} />
                      </button>
                      <button
                        className="square"
                        aria-label={'后移' + modules[t.kind]}
                        title="后移"
                        disabled={i === items.length - 1}
                        onClick={() => move(i, 1)}
                      >
                        <ArrowDown size={15} />
                      </button>
                      <button
                        title={t.wide ? '切换为半宽' : '切换为整行'}
                        onClick={() =>
                          set(
                            items.map((x) =>
                              x === t ? { ...t, wide: !x.wide } : x,
                            ),
                          )
                        }
                      >
                        {t.wide ? (
                          <Maximize2 size={13} />
                        ) : (
                          <Columns2 size={13} />
                        )}
                        {t.wide ? '整行' : '半宽'}
                      </button>
                      <button
                        disabled={items.length === 1}
                        className="square"
                        aria-label={'隐藏' + modules[t.kind]}
                        title="隐藏"
                        onClick={() => set(items.filter((x) => x !== t))}
                      >
                        <Minus size={15} />
                      </button>
                    </div>
                  </div>
                )
              })}
            </div>
          ))}
        </div>
        <div className="unused">
          {moduleList
            .filter((k) => !items.some((i) => i.kind === k))
            .map((k) => (
              <button
                key={k}
                onClick={() => set([...items, { kind: k, wide: false }])}
              >
                <Plus size={13} />
                {modules[k]}
              </button>
            ))}
        </div>
        {error && (
          <p className="danger" role="alert">
            {error}
          </p>
        )}
      </div>
      <div className="sheet-actions">
        {reset ? (
          <>
            <span className="grow">
              {project
                ? '放弃当前项目的这套调整，重新跟随布局？'
                : '恢复内置顺序与宽度？跟随的项目也会更新。'}
            </span>
            <button onClick={() => ask(false)}>返回</button>
            <button
              disabled={pending}
              className="primary"
              onClick={() => save(true)}
            >
              确认还原
            </button>
          </>
        ) : (
          <>
            <button className="link" onClick={() => ask(true)}>
              <RefreshCw size={13} />
              {project ? '恢复跟随' : '恢复默认'}
            </button>
            <div className="grow" />
            <button onClick={close}>取消</button>
            <button
              className="primary"
              disabled={pending || !dirty}
              onClick={() => save()}
            >
              <Check size={14} />
              保存布局
            </button>
          </>
        )}
      </div>
    </Modal>
  )
}
function Application({
  p,
  a,
  index,
}: {
  p: Project
  a: Actions
  index: number
}) {
  const name = p.applications[index]
  const image = useImage(['app', p.id, p.revision, index].join('-'), () =>
    invoke<string>('app_icon', { project: p.id, index }),
  )
  return (
    <button
      className="launcher"
      disabled={p.busy}
      onClick={() => a.launch(p, { type: 'application', index })}
      title={name + ' · ' + p.name}
    >
      {image ? <img src={image} alt="" /> : <Icon icon={AppWindow} />}
      <span className="truncate">
        {name === 'Visual Studio Code' ? 'VS Code' : name}
      </span>
    </button>
  )
}

type Props = {
  ticket?: import('../projects/model').TicketRequest
  handled: () => void
  folioTick?: number
  p?: Project
  projects: Project[]
  a: Actions
  scoped: boolean
  show: (id: string) => void
  tick: number
}
export function Dashboard({
  p,
  projects,
  a,
  scoped,
  show,
  tick,
  ticket,
  handled,
  folioTick,
}: Props) {
  const project = scoped && p ? p.id : null
  const [layout, setLayout] = useState(() => layouts.get(project))
  const [edit, customize] = useState(false)
  const [error, warn] = useState('')
  const [pending, busy] = useState(false)
  const { view, error: mediaError } = useMedia(
    { project, recent: true },
    tick,
    !!layout?.tiles.some((t) => t.kind === 'assets'),
  )
  useEffect(() => {
    let live = true
    prepareLayout(project)
      .then((value) => {
        if (live) setLayout(value)
      })
      .catch((e) => {
        if (live) warn(String(e))
      })
    return () => {
      live = false
    }
  }, [project])
  async function update(change: Edit) {
    busy(true)
    try {
      setLayout(await request(project, 'global', change))
    } catch (e) {
      a.tell(String(e))
    } finally {
      busy(false)
    }
  }
  async function choose() {
    try {
      const item = await api.choose('folder')
      if (item) a.edit({ tab: 'info', picks: [item] })
    } catch (e) {
      a.tell(String(e))
    }
  }
  const sorted = projects.slice().sort((l, r) => (r.at ?? 0) - (l.at ?? 0))
  const scopedProjects = project && p ? [p] : sorted
  const installed = useApps(
    !project && !!layout?.tiles.some((tile) => tile.kind === 'apps'),
  )
  const favorites = project ? [] : installed.apps.filter((x) => x.favorite)
  const used = new Set<string>(favorites.map((x) => x.name))
  const apps = scopedProjects
    .flatMap((item) =>
      item.applications.map((name, index) => ({ name, index, item })),
    )
    .filter((app) => {
      if (used.has(app.name)) return false
      used.add(app.name)
      return true
    })
  const create = () => a.edit({ tab: 'info' })
  function render(t: Tile, fullWidth: boolean) {
    const title = modules[t.kind]
    switch (t.kind) {
      case 'recent':
        return (
          <Card
            title={title}
            extra={
              <button className="link" onClick={create}>
                <Plus size={13} />
                添加项目
              </button>
            }
          >
            {sorted.slice(0, 3).map((item) => (
              <div className="compact-project" key={item.id}>
                <button
                  className="resource-button"
                  onClick={() => a.board(item)}
                >
                  <ProjectMark p={item} />
                  <div className="grow">
                    <b className="truncate">{item.name}</b>
                    <small className="truncate" title={description(item)}>
                      {description(item)}
                    </small>
                  </div>
                </button>
                <small
                  className={
                    'recent-time' +
                    (item.failed || item.unknown ? ' needs-review' : '')
                  }
                  title={progress(item)}
                >
                  {item.failed
                    ? '未完成'
                    : item.unknown
                      ? '待确认'
                      : item.at
                        ? when(item.at)
                        : '未启动'}
                </small>
                <button
                  className="link"
                  disabled={item.busy}
                  onClick={() => a.launch(item)}
                >
                  {item.busy ? '启动中' : '继续'}
                  <ArrowUpRight size={13} />
                </button>
              </div>
            ))}
            {!p && (
              <button className="empty-note" onClick={choose}>
                <FolderPlus size={17} />
                选择第一个项目
              </button>
            )}
          </Card>
        )
      case 'apps':
        return (
          <Card
            title={project ? '项目应用' : title}
            style={apps.length || favorites.length ? 'has-launchers' : ''}
            extra={
              <button
                className="link"
                onClick={() =>
                  project && p
                    ? a.edit({ project: p, tab: 'resources' })
                    : a.navigate('service')
                }
              >
                {project ? '管理应用' : '应用中心'}
                <ChevronRight size={13} />
              </button>
            }
          >
            {apps.length || favorites.length ? (
              <div className="launch-strip">
                {favorites.map((app) => (
                  <Favorite key={app.id} app={app} a={a} />
                ))}
                {apps.map(({ name, item, index }) => (
                  <Application key={name} a={a} p={item} index={index} />
                ))}
              </div>
            ) : p ? (
              <button
                className="empty-note"
                onClick={() => a.edit({ project: p, tab: 'resources' })}
              >
                <AppWindow size={17} />
                关联应用或添加启动方案
              </button>
            ) : (
              <div className="empty-note">
                <AppWindow size={17} />
                在应用中心收藏软件，或为项目关联应用
              </div>
            )}
          </Card>
        )
      case 'memory':
        return <MemoryCard projects={projects} scope={project} a={a} />
      case 'assets':
        return (
          <Card
            title={title}
            extra={
              <button className="link" onClick={() => a.library(project)}>
                {view?.totals.count
                  ? view.totals.count + ' 项 · ' + size(view.totals.bytes)
                  : '素材库'}
                <ChevronRight size={13} />
              </button>
            }
          >
            {view?.items.length ? (
              <Gallery
                compact
                items={view.items.slice(0, fullWidth ? 6 : 3)}
                show={show}
              />
            ) : (
              <button className="empty-note" onClick={() => a.library(project)}>
                <Image size={16} />
                {mediaError || (project ? '从素材库关联文件' : '添加素材目录')}
              </button>
            )}
          </Card>
        )
      case 'services':
        return <MiniServices a={a} />
      default:
        if (!p)
          return (
            <Card title={title}>
              <button className="empty-note" onClick={create}>
                先添加一个项目
              </button>
            </Card>
          )
        if (t.kind === 'resources') return <Resources p={p} a={a} />
        if (t.kind === 'plans') return <SavedPlans p={p} a={a} />
        return <Results p={p} a={a} />
    }
  }
  if (!layout) return <p className="hint">{error || '正在读取首页布局…'}</p>
  const { mode, version } = layout
  return (
    <>
      <Journey
        projects={projects}
        ticket={ticket}
        handled={handled}
        folioTick={folioTick}
        p={p}
        a={a}
        choose={choose}
        scope={project}
        showWeek={layout.tiles.some((t) => t.kind === 'memory')}
      />
      {p && <DayPlan active={p} projects={projects} scope={project} a={a} />}
      <div className="desk-scope">
        {project ? (
          <>
            <button className="link" onClick={() => a.navigate('home')}>
              <Layers size={14} />
              全部项目
            </button>
            <div className="segmented">
              {modeList.map((m) => (
                <button
                  key={m}
                  disabled={pending}
                  aria-pressed={mode === m}
                  onClick={() => update({ type: 'select', mode: m })}
                >
                  {m === 'global' ? '跟随全局' : modes[m]}
                </button>
              ))}
            </div>
            {layout.custom && <small>已自定义</small>}
          </>
        ) : (
          <>
            <b>全部项目</b>
            <div className="scope-projects">
              {sorted.map((x) => (
                <button
                  key={x.id}
                  aria-current={x.id === p?.id}
                  onClick={() => a.board(x)}
                >
                  <ProjectMark p={x} />
                  <span className="truncate">{x.name}</span>
                </button>
              ))}
            </div>
          </>
        )}
        <button className="edit-desk" onClick={() => customize(true)}>
          <Settings2 size={14} />
          编辑布局
        </button>
      </div>
      {layout.pending && (
        <div className="layout-update">
          <div className="grow">
            <b>{modes[mode]}布局有更新</b>
            <small>
              {layout.added.length
                ? '新增 ' +
                  layout.added.map((t) => modules[t.kind]).join('、') +
                  '。现有卡片不会移动。'
                : '已保留当前调整，可在编辑布局中恢复跟随。'}
            </small>
          </div>
          <button
            className="link"
            disabled={pending}
            onClick={() =>
              update({ type: 'sync', mode, version, append: false })
            }
          >
            保留当前布局
          </button>
          {layout.added.length > 0 && (
            <button
              disabled={pending}
              onClick={() =>
                update({ type: 'sync', mode, version, append: true })
              }
            >
              添加新模块
            </button>
          )}
        </div>
      )}
      {p?.details.run &&
        !layout.tiles.some((t) => t.kind === 'results') &&
        (p.busy || !!p.failed || !!p.unknown) && (
          <button className="run-hint" onClick={() => a.switchTo(p)}>
            <span className="truncate">
              {p.runTitle} · {progress(p)}
            </span>
            查看启动结果
            <ChevronRight size={13} />
          </button>
        )}
      <div className="desk-grid">
        {rows(layout.tiles).map((row) => (
          <div key={row[0].kind} className="desk-row">
            {row.map((t) => (
              <div className={'desk-cell ' + t.kind} key={t.kind}>
                {render(t, row.length === 1)}
              </div>
            ))}
          </div>
        ))}
      </div>
      {edit && (
        <Customize
          project={project}
          layout={layout}
          close={() => customize(false)}
          saved={(next) => {
            if (project || next.mode === 'global') setLayout(next)
            customize(false)
            a.tell('已保存' + modes[next.mode] + '布局')
          }}
        />
      )}
    </>
  )
}
