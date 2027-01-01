import { presented } from './resume'
import { createRoot } from 'react-dom/client'
import { lazy, Suspense, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  AppWindow,
  ArrowLeftRight,
  NotebookTabs,
  Database,
  FolderPlus,
  History,
  Images,
  LayoutDashboard,
  PanelTop,
  Plus,
  Search,
  Sparkles,
  SquareTerminal,
  Upload,
} from 'lucide-react'
import { Lab, Sample } from './Labs'
import { Dot } from './ui'
import { ProjectPage, ProjectMark } from './projects/ProjectPage'
import { Quick, Widget } from './projects/Panels'
import {
  api,
  type Actions,
  type TicketRequest,
  type EditorRequest,
  type Files,
  type Overview,
  type Page,
  type Picked,
  type Project,
  type Snapshot,
  type Summary,
  type WindowTarget,
} from './projects/model'
import mark from './mark.svg'
import './style.css'
import './projects/project.css'
import { Dashboard, prepareLayout } from './desk/Dashboard'
import { Library, Preview } from './desk/Assets'
import { useMediaEvents, change } from './desk/media'
import './desk/desk.css'
import { ServiceWidget, AlertCount } from './center/Widgets'
import './center/center.css'
import { DraftProvider, QuickNote } from './memory/Notes'
import { Focus } from './memory/Focus'
import { MemoryPage } from './memory/Memory'
import './memory/memory.css'
import './reports/reports.css'
import './desk/journey.css'
import './desk/ink.css'

const Editor = lazy(() =>
  import('./projects/Editor').then((m) => ({ default: m.Editor })),
)
const Center = lazy(() =>
  import('./center/Center').then((m) => ({ default: m.Center })),
)
const Reports = lazy(() =>
  import('./reports/Reports').then((m) => ({ default: m.Reports })),
)

const current = getCurrentWindow()
const label = current.label
const utilityPages = [
  ['windows', '窗口与权限', AppWindow],
  ['logs', '活动记录', History],
  ['reports', '汇总与交接', Sparkles],
] as const

type SuiteRoute =
  | { kind: 'home' }
  | { kind: 'folio' }
  | { kind: 'project'; id: string }
  | { kind: 'ticket'; id: string }

const darkSystem = window.matchMedia('(prefers-color-scheme: dark)')
function syncInk() {
  const theme = document.documentElement.dataset.theme
  document.documentElement.toggleAttribute('data-ink', theme === 'dark' || (!theme && darkSystem.matches))
}
darkSystem.addEventListener('change', syncInk)
function applyThemeDom(mode: string) {
  if (mode === 'light' || mode === 'dark') {
    document.documentElement.dataset.theme = mode
  } else {
    delete document.documentElement.dataset.theme
  }
  syncInk()
  try {
    localStorage.setItem('su.theme', mode === 'light' || mode === 'dark' ? mode : 'system')
  } catch {}
}

try {
  applyThemeDom(localStorage.getItem('su.theme') ?? 'system')
} catch {}

function App() {
  const [data, setData] = useState<Snapshot>()
  const [page, setPage] = useState<Page>('home')
  const [devMode, setDevMode] = useState<boolean>(() => {
    try {
      return localStorage.getItem('su.devMode') === '1'
    } catch {
      return false
    }
  })
  const [ticket, requestTicket] = useState<TicketRequest>()
  const [folioTick, setFolioTick] = useState(0)
  const [memoryDate, setMemoryDate] = useState<string>()
  const [pendingOnly, setPendingOnly] = useState(false)
  const [scope, setScope] = useState<string | null>(null)
  const [preview, setPreview] = useState<string | null>(null)
  const {
    tick: mediaTick,
    paused,
    toggle,
  } = useMediaEvents(label === 'main', tell)
  const [toast, setToast] = useState('')
  const [editor, setEditor] = useState<EditorRequest | null>(null)
  const [drag, setDrag] = useState(false)
  const [fatal, setFatal] = useState('')
  const dropEditor = useRef<((picks: Picked[]) => void) | null>(null)
  const latestDrop = useRef<(batch: Files) => void>(() => {})
  const version = useRef(0)
  const refreshing = useRef(false)
  const selection = useRef(0)
  const selectByNumber = useRef<(digit: number) => void>(() => {})
  const currentPage = useRef(page)
  currentPage.current = page
  const notified = useRef(false)
  const timer = useRef<number>(undefined)
  useEffect(() => {
    const sync = () => {
      try {
        setDevMode(localStorage.getItem('su.devMode') === '1')
      } catch {}
    }
    window.addEventListener('su-dev-mode', sync)
    return () => window.removeEventListener('su-dev-mode', sync)
  }, [])
  function tell(message: string) {
    window.clearTimeout(timer.current)
    setToast(message)
    timer.current = window.setTimeout(() => setToast(''), 3400)
  }
  async function refresh() {
    const ticket = ++version.current
    refreshing.current = true
    try {
      const next = await invoke<Snapshot>('snapshot', {
        lean: !['logs', 'windows', 'service'].includes(currentPage.current),
      })
      if (ticket === version.current) {
        if (next.notice && !notified.current) {
          notified.current = true
          tell(next.notice)
        }
        setData(next)
        setFatal('')
      }
    } catch (e) {
      if (ticket === version.current) {
        setFatal(String(e))
        tell(String(e))
      }
    } finally {
      if (ticket === version.current) refreshing.current = false
    }
  }
  function navigate(page: Page) {
    selection.current++
    currentPage.current = page
    setPage(page)
    setToast('')
    if (['windows', 'service', 'logs'].includes(page)) void refresh()
  }
  async function show(target: WindowTarget) {
    try {
      await invoke<string>('show_target', { target })
      if (label === 'quick') await current.close()
    } catch (e) {
      tell(String(e))
    }
  }
  useEffect(() => {
    if (label === 'main') void prepareLayout(null).catch(() => {})
    let started = false
    let dirty = false
    const change = () => {
      dirty = document.hidden
      if (!dirty) void refresh()
    }
    const applySuiteRoute = async (route: SuiteRoute) => {
      if (route.kind === 'home') {
        navigate('home')
        void refresh()
        return
      }
      if (route.kind === 'folio') {
        if (document.querySelector('dialog[open]')) {
          tell('请先关闭当前对话框')
          return
        }
        navigate('home')
        await refresh()
        setFolioTick((n) => n + 1)
        return
      }
      if (route.kind === 'project') {
        void prepareLayout(route.id).catch(() => {})
        navigate('board')
        void refresh()
        return
      }
      if (route.kind === 'ticket') {
        if (document.querySelector('dialog[open]')) {
          tell('请先关闭当前对话框')
          return
        }
        await refresh()
        requestTicket({ project: route.id })
        navigate('board')
      }
    }
    const listeners = [
      listen('workbench-updated', change),
      listen<string>('suite-appearance-changed', (e) => {
        applyThemeDom(e.payload)
        window.dispatchEvent(new CustomEvent('su-theme-changed', { detail: e.payload }))
      }),
    ]
    if (label === 'quick' || label === 'project')
      listeners.push(listen('selection-changed', change))
    if (label === 'main')
      listeners.push(
        listen<SuiteRoute>('suite-route', (e) => void applySuiteRoute(e.payload)),
        listen<boolean>('workbench-drag', (e) => setDrag(e.payload)),
        listen<Files>('workbench-files', (e) => latestDrop.current(e.payload)),
        listen<string>('show-media', (e) => {
          setScope(null)
          navigate('library')
          setPreview(e.payload)
        }),
        listen('show-center', () => navigate('service')),
        listen<string>('show-project', () => {
          navigate('project')
          void refresh()
        }),
        listen<string>('show-ticket', async (e) => {
          if (document.querySelector('dialog[open]')) {
            tell('请先关闭当前对话框')
            return
          }
          await refresh()
          requestTicket({ project: e.payload })
          navigate('board')
        }),
        listen<string>('show-board', (e) => {
          void prepareLayout(e.payload).catch(() => {})
          navigate('board')
          void refresh()
        }),
        listen<string>('launch-error', (e) => tell(e.payload)),
      )
    const focus = () => {
      dirty = false
      if (started) void refresh()
    }
    listeners.push(
      listen('workbench-resumed', () => {
        presented()
        if (dirty) focus()
      }),
    )
    const visible = () => {
      if (dirty && !document.hidden) change()
    }
    function keys(e: KeyboardEvent) {
      if (e.isComposing || e.defaultPrevented || e.keyCode === 229) return
      if (
        label === 'main' &&
        (e.metaKey || e.ctrlKey) &&
        !e.altKey &&
        !e.shiftKey &&
        /^Digit[0-9]$/.test(e.code) &&
        !document.querySelector('dialog[open]')
      ) {
        e.preventDefault()
        if (!e.repeat) selectByNumber.current(Number(e.code.slice(-1)))
        return
      }
      if (
        e.code === 'KeyK' &&
        !e.shiftKey &&
        ((e.ctrlKey && e.altKey) ||
          (e.metaKey && !e.altKey) ||
          (label === 'main' && e.ctrlKey))
      ) {
        e.preventDefault()
        if (label === 'quick') document.querySelector('input')?.focus()
        else if (!e.repeat) void show('quick')
      }
      if (e.key === 'Escape' && label !== 'main') void current.close()
    }
    window.addEventListener('keydown', keys)
    window.addEventListener('focus', focus)
    document.addEventListener('visibilitychange', visible)
    // The listener registrations have been sent. Overlap their acknowledgments
    // with the first snapshot and the layout read.
    void refresh().then(() => {
      started = true
    })
    void Promise.all(listeners)
      .then(() => {
        if (label === 'main') {
          void invoke<SuiteRoute | null>('consume_suite_route')
            .then((route) => {
              if (route) void applySuiteRoute(route)
            })
            .catch(() => {})
        }
      })
      .catch((e) => tell(String(e)))
    return () => {
      for (const listener of listeners) void listener.then((stop) => stop())
      window.removeEventListener('keydown', keys)
      window.removeEventListener('focus', focus)
      document.removeEventListener('visibilitychange', visible)
      window.clearTimeout(timer.current)
    }
  }, [])
  useEffect(() => {
    if (label === 'main' && (page === 'project' || page === 'board'))
      document
        .querySelector('.projects-nav .active')
        ?.scrollIntoView({ block: 'nearest' })
  }, [page, data?.workspace?.active])
  if (!data)
    return (
      <div className="loading">
        {fatal ? (
          <>
            <p>{fatal}</p>
            <button onClick={refresh}>重新加载</button>
          </>
        ) : (
          '正在读取本机状态…'
        )}
      </div>
    )
  const notification = toast && (
    <div role="status" className="toast">
      {toast}
    </div>
  )
  const commands = { tell, show, refresh }
  if (label === 'sample')
    return <Sample show={show} notification={notification} />
  if (label === 'service')
    return (
      <>
        <ServiceWidget tell={tell} />
        {notification}
      </>
    )
  if (!data.workspace)
    return <div className="loading">当前窗口无权访问项目</div>
  if (label === 'quick')
    return (
      <>
        <Quick space={data.workspace} commands={commands} />
        {notification}
      </>
    )
  if (label === 'project')
    return (
      <>
        <Widget space={data.workspace} commands={commands} />
        {notification}
      </>
    )
  // Rust only sends full project records to the main window.
  const space = data.workspace as Overview<Project>
  const p =
    space.projects.find((item) => item.id === space.active) ?? space.projects[0]
  async function switchProject(item: Summary, target: 'board' | 'project', note?: string) {
    const ticket = ++selection.current
    if (target === 'board') void prepareLayout(item.id).catch(() => {})
    try {
      const previous = await api.select(item, false)
      if (ticket !== selection.current) {
        void refresh()
        return
      }
      // Selection changes only the active and previous IDs. Never apply an older snapshot over it.
      version.current++
      setData((prev) =>
        prev?.workspace
          ? {
              ...prev,
              workspace: { ...prev.workspace, active: item.id, previous },
            }
          : prev,
      )
      if (note) requestTicket({ project: item.id, note })
      currentPage.current = target
      setPage(target)
      setToast('')
      // A concurrent launch or edit may have changed more than the active ID.
      if (refreshing.current) void refresh()
    } catch (e) {
      if (ticket === selection.current) {
        tell(String(e))
        void refresh()
      }
    }
  }
  const previous = space.projects.find((item) => item.id === space.previous)
  selectByNumber.current = (digit) => {
    const project = digit === 0 ? previous : space.projects[digit - 1]
    if (project) void switchProject(project, 'board')
    else if (!digit) tell('还没有可返回的项目')
  }
  const actions: Actions = {
    ...commands,
    navigate,
    edit: (request) => {
      if (request.project?.busy) return tell('项目正在启动，请稍后再编辑')
      setEditor(request)
    },
    reports(project) {
      setScope(project)
      navigate('reports')
    },
    memory(project, pending = false, date) {
      setMemoryDate(date)
      setPendingOnly(pending)
      setScope(project)
      navigate('memory')
    },
    library(project) {
      setScope(project)
      navigate('library')
    },
    openTicket: (item, note) => switchProject(item, 'board', note),
    board: (item) => switchProject(item, 'board'),
    switchTo: (item) => switchProject(item, 'project'),
    async save(item, config) {
      try {
        await api.save(item, config)
        await refresh()
        tell('已更新继续工作方式')
      } catch (e) {
        tell(String(e))
        void refresh()
      }
    },
    async launch(item, action = { type: 'continue' }) {
      try {
        const message = await api.launch(item, action)
        if (message) tell(message)
        await refresh()
      } catch (e) {
        tell(String(e))
        void refresh()
      }
    },
  }
  latestDrop.current = ({ items, errors }) => {
    setDrag(false)
    if (errors.length) tell(errors[0])
    if (!items.length || document.querySelector('.note-dialog[open]')) return
    if (editor) {
      dropEditor.current?.(items)
      return
    }
    if (page === 'library') {
      const folders = items.filter((x) => x.kind === 'folder')
      if (!folders.length) return tell('请拖入素材所在的文件夹')
      void (async () => {
        for (const folder of folders) {
          try {
            await change({ type: 'add', path: folder.path })
          } catch (e) {
            tell(String(e))
          }
        }
      })()
      return
    }
    if ((page === 'project' || page === 'board') && p) {
      actions.edit({ project: p, tab: 'resources', picks: items })
      return
    }
    if (items.some((i) => i.kind === 'folder'))
      actions.edit({ tab: 'info', picks: items })
    else if (p) actions.edit({ tab: 'resources', project: p, picks: items })
    else tell('请先选择项目的主文件夹')
  }
  function closeEditor() {
    setEditor(null)
    dropEditor.current = null
    setDrag(false)
  }
  async function saved(id: string | null) {
    closeEditor()
    await refresh()
    setPage(id ? 'project' : 'home')
    tell(id ? '项目已保存' : '项目已移除，源文件已保留')
  }
  const title =
    page === 'home'
      ? '工作台'
      : page === 'memory'
        ? '工作记忆'
        : page === 'service'
          ? '应用中心'
          : page === 'library'
            ? '素材库'
            : page === 'board'
              ? (p?.name ?? '项目首页')
              : page === 'project'
                ? '项目详情'
                : utilityPages.find((v) => v[0] === page)?.[1]
  const projectWidget = data.windows.includes('project')
  const adding = () => actions.edit({ tab: 'info' })
  const shell = (
    <div className={'shell ' + (drag ? 'dragging' : '')}>
      <aside>
        <div data-tauri-drag-region className="side-drag" />
        <div className="brand" data-tauri-drag-region>
          <img src={mark} alt="" />
          个人工作台
        </div>
        <nav>
          <button
            className={page === 'home' ? 'active' : ''}
            onClick={() => navigate('home')}
          >
            <LayoutDashboard size={17} />
            工作台
          </button>
          {devMode && (
            <button
              className={page === 'service' ? 'active' : ''}
              onClick={() => navigate('service')}
            >
              <SquareTerminal size={17} />
              应用中心 <AlertCount />
            </button>
          )}
          <button
            className={page === 'library' ? 'active' : ''}
            onClick={() => actions.library(null)}
          >
            <Images size={17} />
            素材库
          </button>
          <button
            className={page === 'memory' ? 'active' : ''}
            onClick={() => actions.memory(null)}
          >
            <NotebookTabs size={17} />
            工作记忆
          </button>
        </nav>
        <div className="group-heading">
          <span>项目 · {space.projects.length}</span>
          {previous && (
            <button
              className="square previous-project"
              aria-label={'返回上一个项目 · ' + previous.name}
              title={'返回 ' + previous.name + ' · ⌘0'}
              onClick={() => actions.board(previous)}
            >
              <ArrowLeftRight size={14} />
              <kbd>⌘0</kbd>
            </button>
          )}
          <button
            className="square"
            aria-label="添加项目"
            title="添加项目"
            onClick={adding}
          >
            <Plus size={16} />
          </button>
        </div>
        <nav className="projects-nav">
          {space.projects.map((item, index) => (
            <button
              key={item.id}
              className={
                (page === 'project' || page === 'board') && item.id === p?.id
                  ? 'active'
                  : ''
              }
              title={
                item.name +
                ' · ' +
                item.details.config.root +
                (index < 9 ? ' · ⌘' + (index + 1) : '')
              }
              onClick={() => actions.board(item)}
            >
              <ProjectMark p={item} />
              <span className="truncate">{item.name}</span>
              {item.busy ? (
                <i className="pulse" />
              ) : (
                index < 9 && <kbd className="switch-key">⌘{index + 1}</kbd>
              )}
            </button>
          ))}
          <button className="add-project" onClick={adding}>
            <FolderPlus size={16} />
            新建项目
          </button>
        </nav>
        <div className="group-heading tools-heading">工作台工具</div>
        <nav className="tools-nav">
          {utilityPages.map(([id, name, I]) => (
            <button
              key={id}
              className={page === id ? 'active' : ''}
              onClick={() =>
                id === 'reports' ? actions.reports(null) : navigate(id)
              }
            >
              <I size={16} />
              {name}
            </button>
          ))}
        </nav>
        <div className="side-tail">
          <span>
            <Database size={14} />
            本机存储
          </span>
          <small>日用版 · 0.17.0</small>
        </div>
      </aside>
      <main>
        <header data-tauri-drag-region>
          <h1 className="truncate" title={title}>
            {title}
          </h1>
          <div className="buttons">
            {p && <Focus space={space} active={p} a={actions} />}
            {p && (
              <QuickNote
                projects={space.projects}
                active={
                  (['memory', 'library', 'reports'].includes(page) && scope) ||
                  p.id
                }
                tell={tell}
              />
            )}
            <button className="widget-button" onClick={() => show('project')}>
              <PanelTop size={15} />
              {projectWidget ? '显示浮窗' : '项目浮窗'}
            </button>
            <button className="shortcut" onClick={() => show('quick')}>
              <Search size={15} />
              快捷面板{data.shortcut && <kbd>⌃ ⌥ K</kbd>}
            </button>
          </div>
        </header>
        <div
          className="content"
          key={page + (page === 'project' || page === 'board' ? p?.id : '')}
        >
          {page === 'service' ? (
            <Suspense fallback={<p className="hint">正在载入应用中心…</p>}>
              <Center data={data} a={actions} projects={space.projects} />
            </Suspense>
          ) : page === 'reports' ? (
            <Suspense fallback={<p className="hint">正在载入报告…</p>}>
              <Reports a={actions} projects={space.projects} scope={scope} />
            </Suspense>
          ) : page === 'memory' ? (
            <MemoryPage
              key={pendingOnly ? 'pending' : (memoryDate ?? 'timeline')}
              initialDate={memoryDate}
              pendingOnly={pendingOnly}
              a={actions}
              projects={space.projects}
              scope={space.projects.some((x) => x.id === scope) ? scope : null}
              setScope={setScope}
              active={p?.id}
            />
          ) : page === 'library' ? (
            <Library
              paused={paused}
              toggleScan={toggle}
              projects={space.projects}
              scope={space.projects.some((x) => x.id === scope) ? scope : null}
              setScope={setScope}
              a={actions}
              show={setPreview}
              tick={mediaTick}
            />
          ) : page === 'home' ||
            page === 'board' ||
            (page === 'project' && !p) ? (
            <Dashboard
              ticket={ticket}
              handled={() => requestTicket(undefined)}
              folioTick={folioTick}
              p={p}
              projects={space.projects}
              a={actions}
              scoped={page === 'board'}
              show={setPreview}
              tick={mediaTick}
            />
          ) : page === 'project' ? (
            <ProjectPage p={p} a={actions} />
          ) : (
            <Lab data={data} commands={commands} page={page} />
          )}
        </div>
        <footer>
          <Dot on={!fatal}>{fatal ? '本机数据读取失败' : '本机运行'}</Dot>
          <span>
            {page === 'home'
              ? '拖入文件夹即可添加项目'
              : page === 'library'
                ? '拖入文件夹以添加素材目录'
                : page === 'board' || page === 'project'
                  ? '拖入窗口即可关联资源'
                  : page === 'privacy'
                    ? '仅使用独立样例数据'
                    : '素序工作台 · 0.17.0'}
          </span>
        </footer>
      </main>
      {preview && (
        <Preview
          key={preview}
          id={preview}
          close={() => setPreview(null)}
          projects={space.projects}
          tick={mediaTick}
          a={actions}
        />
      )}
      {editor && (
        <Suspense fallback={null}>
          <Editor
            request={editor}
            close={closeEditor}
            saved={saved}
            onDrop={(fn) => {
              dropEditor.current = fn
            }}
          />
        </Suspense>
      )}
      {drag && !editor && (
        <div className="drop-cover">
          <Upload size={30} />
          {page === 'library'
            ? '松开以收录素材目录'
            : page === 'board' || page === 'project'
              ? '松开以关联资源'
              : '松开以添加项目或关联资源'}
        </div>
      )}
      {notification}
    </div>
  )
  return <DraftProvider projects={space.projects}>{shell}</DraftProvider>
}
createRoot(document.getElementById('root')!).render(<App />)
