import mark from './mark.svg'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  Activity,
  AppWindow,
  ArrowUpRight,
  Check,
  ChevronRight,
  CircleAlert,
  CircleCheck,
  Clock3,
  Command,
  Database,
  Eye,
  FileText,
  FolderOpen,
  History,
  Layers3,
  LayoutDashboard,
  LockKeyhole,
  Monitor,
  PanelTop,
  Play,
  Power,
  RefreshCw,
  Search,
  ShieldCheck,
  Sparkles,
  SquareTerminal,
  Unplug,
  type LucideIcon,
} from 'lucide-react'
import './style.css'

const current = getCurrentWindow()
const label = current.label
type Snapshot = {
  shortcut: boolean
  capture: boolean | null
  windows: string[]
  history: { source: string; message: string; at: number }[]
  service: { generation: number; port: number | null; granted: boolean }
}
type Target = 'quick' | 'sample' | 'project' | 'service' | 'main'
const origins: Record<string, string> = {
  main: '工作台',
  quick: '快捷面板',
  project: '项目浮窗',
  service: '服务浮窗',
  sample: '样例窗口',
}
const pages = [
  ['工作台', LayoutDashboard],
  ['窗口与权限', AppWindow],
  ['后台服务', SquareTerminal],
  ['AI 资料预览', Sparkles],
  ['活动记录', History],
] as const
function Icon({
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
function Dot({ on, children }: { on: boolean; children: ReactNode }) {
  return (
    <span className={'status ' + (on ? 'on' : '')}>
      <i />
      {children}
    </span>
  )
}
function Row({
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
function Card({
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
function Info({ children }: { children: ReactNode }) {
  return (
    <div className="info">
      <CircleAlert size={16} />
      <span>{children}</span>
    </div>
  )
}
function Logs({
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

const fields = {
  Activity: '工作台操作',
  Files: '文件变更清单',
  Git: 'Git 提交说明',
  Note: '手动笔记',
  Source: '源代码片段',
}
type Field = keyof typeof fields
const defaults: Field[] = ['Activity', 'Files', 'Git', 'Note']
function Privacy() {
  const [project, setProject] = useState('ClipStack')
  const [provider, setProvider] = useState('Local')
  const [selected, setSelected] = useState<Field[]>(defaults)
  const [payload, setPayload] = useState<{ field: Field; value: string }[]>([])
  const [message, setMessage] = useState('')
  const version = useRef(0)
  function reset(next = defaults) {
    version.current++
    setSelected(next)
    setPayload([])
    setMessage('')
  }
  async function preview() {
    const v = ++version.current
    try {
      const r = await invoke<{ items: typeof payload }>('preview_input', {
        project,
        provider,
        consent: { project, provider, fields: selected },
      })
      if (v === version.current) {
        setPayload(r.items)
        setMessage('')
      }
    } catch (e) {
      if (v === version.current) {
        setPayload([])
        setMessage(String(e))
      }
    }
  }
  return (
    <>
      <Info>
        仅使用内置的两组样例。勾选范围只对当前预览生效，不访问真实项目或调用模型。
      </Info>
      <div className="columns">
        <Card
          title="选择资料"
          extra={<ShieldCheck size={18} color="#6864cf" />}
        >
          <label className="selector">
            样例项目
            <select
              value={project}
              onChange={(e) => {
                setProject(e.target.value)
                reset()
              }}
            >
              <option>ClipStack</option>
              <option value="Brand">品牌设计</option>
            </select>
          </label>
          <label className="selector">
            目标服务
            <select
              value={provider}
              onChange={(e) => {
                setProvider(e.target.value)
                reset()
              }}
            >
              <option value="Local">本机模型 · 模拟</option>
              <option value="Cloud">云端模型 · 模拟</option>
            </select>
          </label>
          {(Object.keys(fields) as Field[]).map((key) => (
            <label className="option" key={key}>
              <input
                type="checkbox"
                checked={selected.includes(key)}
                onChange={(e) =>
                  reset(
                    e.target.checked
                      ? [...selected, key]
                      : selected.filter((f) => f !== key),
                  )
                }
              />
              {fields[key]}
              {key === 'Source' && <em>敏感资料</em>}
            </label>
          ))}
          <button
            className="primary stretch"
            disabled={!selected.length}
            onClick={preview}
          >
            <Eye size={16} />
            生成输入预览
          </button>
        </Card>
        <Card title="模型将收到的内容" extra={<Dot on={false}>未发送</Dot>}>
          {!payload.length ? (
            <p className="hint">
              {message ||
                '点击左侧按钮查看筛选结果。没有内容的类别会自动略过。'}
            </p>
          ) : (
            payload.map((item) => (
              <Row
                key={item.field}
                icon={FileText}
                title={fields[item.field]}
                desc={item.value}
                extra={<Check size={16} />}
              />
            ))
          )}
        </Card>
      </div>
    </>
  )
}

function App() {
  const [data, setData] = useState<Snapshot>()
  const [page, setPage] = useState(0)
  const [toast, setToast] = useState('')
  const [query, setQuery] = useState('')
  const [confirm, setConfirm] = useState(false)
  const version = useRef(0)
  const timer = useRef<number>(undefined)
  const input = useRef<HTMLInputElement>(null)
  function tell(msg: string) {
    clearTimeout(timer.current)
    setToast(msg)
    timer.current = window.setTimeout(() => setToast(''), 3300)
  }
  async function refresh() {
    const v = ++version.current
    try {
      const next = await invoke<Snapshot>('snapshot')
      if (v === version.current) setData(next)
    } catch (e) {
      tell(String(e))
    }
  }
  useEffect(() => {
    const update = listen('workbench-updated', refresh)
    void update.then(refresh)
    const focus = () => {
      void refresh()
      input.current?.focus()
    }
    window.addEventListener('focus', focus)
    void refresh()
    return () => {
      void update.then((fn) => fn())
      window.removeEventListener('focus', focus)
    }
  }, [])
  async function show(target: Target) {
    try {
      const msg = await invoke<string>('show_target', { target })
      if (label === 'quick') await current.close()
      else tell(msg)
    } catch (e) {
      tell(String(e))
    }
  }
  function navigate(i: number) {
    setPage(i)
    setConfirm(false)
    setToast('')
    void refresh()
  }
  useEffect(() => {
    function keys(e: KeyboardEvent) {
      if (e.isComposing) return
      // On macOS Option can change e.key even for the same physical key.
      const shortcut =
        e.code === 'KeyK' &&
        !e.shiftKey &&
        ((e.ctrlKey && e.altKey) ||
          (e.metaKey && !e.altKey) ||
          (label === 'main' && e.ctrlKey))
      if (shortcut) {
        e.preventDefault()
        if (label === 'quick') input.current?.focus()
        else if (!e.repeat) void show('quick')
      }
      if (e.key === 'Escape' && label !== 'main') void current.close()
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [])
  async function service(action: string) {
    try {
      tell(
        await invoke<string>('service_action', {
          action,
          generation: data?.service.generation,
        }),
      )
    } catch (e) {
      tell(String(e))
      void refresh()
    }
  }
  const notification = toast && (
    <div role="status" className="toast">
      {toast}
    </div>
  )
  if (!data)
    return <div className="loading">{toast || '正在读取本机状态…'}</div>
  const { port, granted } = data.service
  const sample = data.windows.includes('sample')
  const launch = (
    <button className="primary" onClick={() => show('sample')}>
      <Play fill="currentColor" size={13} />
      {sample ? '切回项目' : '继续工作'}
    </button>
  )
  const quick = (
    <button className="shortcut" onClick={() => show('quick')}>
      <Search size={15} />
      快捷面板{data.shortcut && <kbd>⌃ ⌥ K</kbd>}
    </button>
  )
  const more = (i: number) => (
    <button className="link" onClick={() => navigate(i)}>
      查看详情
      <ChevronRight size={14} />
    </button>
  )
  const strip = <div className="strip" data-tauri-drag-region />
  if (label === 'quick') {
    const actions = (
      [
        ['sample', '继续 ClipStack', '样例工程', Layers3],
        ['main', '打开工作台', '主窗口', LayoutDashboard],
      ] as const
    ).filter(([, n, d]) => (n + d).toLowerCase().includes(query.toLowerCase()))
    return (
      <div className="popup">
        {strip}
        <div className="search">
          <Search size={20} />
          <input
            ref={input}
            autoFocus
            placeholder="搜索项目或操作"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (
                e.key === 'Enter' &&
                !e.nativeEvent.isComposing &&
                !e.repeat &&
                actions.length
              )
                void show(actions[0][0])
            }}
          />
        </div>
        {actions.map(([target, n, d, I]) => (
          <button key={n} className="hit" onClick={() => show(target)}>
            <Icon icon={I} />
            {n}
            <small>{d}</small>
            <ChevronRight size={16} />
          </button>
        ))}
        {!actions.length && <p className="hint">没有匹配项</p>}
        <footer>回车打开首项 · Esc 关闭</footer>
        {notification}
      </div>
    )
  }
  if (label === 'sample')
    return (
      <div className="popup sample">
        {strip}
        <div className="banner">
          <div className="project-title">
            <img src={mark} alt="" />
            <div>
              <h1>ClipStack</h1>
              <small>窗口复用测试 · 样例工程</small>
            </div>
          </div>
        </div>
        <Row
          icon={CircleCheck}
          tone="mint"
          title="样例窗口已打开"
          desc="再次从工作台或快捷面板继续，应回到此窗口。"
          extra={<Dot on>已就绪</Dot>}
        />
        <textarea
          aria-label="临时测试便笺"
          placeholder="在这里写几字，再切回窗口验证内容是否保留。关闭后清空。"
        />
        <button className="link" onClick={() => show('main')}>
          返回工作台 <ArrowUpRight size={15} />
        </button>
        {notification}
      </div>
    )
  if (label === 'project' || label === 'service')
    return (
      <div className="popup widget">
        {strip}
        <h2>{label === 'project' ? '当前项目' : '后台服务'}</h2>
        {label === 'project' ? (
          <>
            <Row
              icon={Layers3}
              title="ClipStack"
              desc="样例工程"
              extra={<Dot on={sample}>{sample ? '已打开' : '未打开'}</Dot>}
            />
            {launch}
          </>
        ) : (
          <>
            <Row
              icon={SquareTerminal}
              title="本机样例服务"
              desc={port ? '127.0.0.1:' + port : '仅限本机'}
              extra={<Dot on={!!port}>{port ? '运行中' : '未启动'}</Dot>}
            />
            <button onClick={() => show('main')}>
              打开工作台
              <ArrowUpRight size={15} />
            </button>
          </>
        )}
        {notification}
      </div>
    )

  const serviceControls = port ? (
    <div className="buttons">
      {granted ? (
        <>
          <button onClick={() => service('revoke')}>撤销授权</button>
          <button className="danger" onClick={() => service('stop')}>
            停止服务
          </button>
        </>
      ) : (
        <button onClick={() => service('grant')}>授权接管</button>
      )}
    </div>
  ) : (
    <button onClick={() => service('start')}>
      <Power size={14} />
      启动样例
    </button>
  )
  const floating = (target: 'project' | 'service') => (
    <button className="link" onClick={() => show(target)}>
      {data.windows.includes(target) ? '显示浮窗' : '打开浮窗'}
      <ArrowUpRight size={14} />
    </button>
  )
  const entries = (
    <>
      <Row
        icon={Command}
        title="快捷面板"
        desc={data.shortcut ? '全局快捷键 ⌃ ⌥ K' : '全局快捷键不可用'}
        extra={
          <button className="link" onClick={() => show('quick')}>
            打开面板
            <ArrowUpRight size={14} />
          </button>
        }
      />
      <Row
        icon={PanelTop}
        title="当前项目"
        desc="从独立浮窗继续工作"
        tone="blue"
        extra={floating('project')}
      />
      <Row
        icon={Activity}
        title="后台服务"
        desc="同步查看服务状态"
        tone="mint"
        extra={floating('service')}
      />
    </>
  )
  const summary = (
    <>
      <div className="banner">
        <div className="project-title">
          <img src={mark} alt="" />
          <div>
            <h1>ClipStack</h1>
            <small>样例工程 · 独立窗口</small>
          </div>
        </div>
        <div className="hero-actions">
          {launch}
          <span>
            {sample ? '已打开，再次启动将复用' : '不读取本地项目文件'}
          </span>
        </div>
      </div>
      <div className="columns">
        <Card title="快速入口" extra={more(1)}>
          {entries}
        </Card>
        <Card
          title="本机状态"
          extra={
            <button
              className="link"
              onClick={() => {
                void refresh()
                tell('已刷新本机状态')
              }}
            >
              <RefreshCw size={14} />
              刷新
            </button>
          }
        >
          <Row
            icon={Monitor}
            tone="blue"
            title="窗口预览权限"
            desc="仅检查授权状态"
            extra={
              <Dot on={!!data.capture}>
                {data.capture === null
                  ? '未检测'
                  : data.capture
                    ? '已允许'
                    : '未授权'}
              </Dot>
            }
          />
          <Row
            icon={SquareTerminal}
            tone="mint"
            title="样例服务"
            desc={port ? '127.0.0.1:' + port : '本机回环端口'}
            extra={
              <button className="link" onClick={() => navigate(2)}>
                {port ? '运行中' : '未启动'}
                <ChevronRight size={14} />
              </button>
            }
          />
          <Row
            icon={Sparkles}
            title="AI 资料隔离"
            desc="使用两组样例验证"
            extra={
              <button className="link" onClick={() => navigate(3)}>
                预览输入
                <ChevronRight size={14} />
              </button>
            }
          />
        </Card>
      </div>
      <Card
        title="最近活动"
        extra={
          <button className="link" onClick={() => navigate(4)}>
            全部记录
            <ChevronRight size={14} />
          </button>
        }
      >
        <Logs data={data} compact />
      </Card>
    </>
  )
  let detail: ReactNode = summary
  if (page === 1)
    detail = (
      <>
        <Card title="窗口复用" extra={launch}>
          <Row
            icon={FolderOpen}
            title="ClipStack 样例"
            desc="打开样例，在便笺里输入文字。再从另一个入口启动，检查文字是否保留。"
            extra={<Dot on={sample}>{sample ? '已打开' : '未打开'}</Dot>}
          />
        </Card>
        <Card title="快捷面板与桌面浮窗">{entries}</Card>
        <Card
          title="屏幕录制权限"
          extra={
            <button onClick={refresh}>
              <RefreshCw size={14} />
              重新检查
            </button>
          }
        >
          <Row
            icon={Eye}
            title={
              data.capture === null
                ? '此平台尚未接入'
                : data.capture
                  ? '系统已授权'
                  : '系统未授权'
            }
            desc="此版本只查询权限，不采集画面。未授权时仍可使用其他功能。"
            extra={<LockKeyhole size={15} />}
          />
        </Card>
      </>
    )
  if (page === 2)
    detail = (
      <>
        <Card title="本机样例服务" extra={floating('service')}>
          <Row
            icon={SquareTerminal}
            tone="mint"
            title={port ? '127.0.0.1:' + port : '服务未运行'}
            desc={
              port
                ? '实例 ' +
                  data.service.generation +
                  ' · ' +
                  (granted ? '已授权本次运行' : '只读')
                : '启动时分配本机随机端口'
            }
            extra={serviceControls}
          />
        </Card>
        <Card title="接管流程">
          <Row
            icon={Power}
            title="启动样例"
            desc="工作台创建自己的临时服务，默认只读。"
            extra={<Dot on={!!port}>{port ? '运行中' : '未启动'}</Dot>}
          />
          <Row
            icon={ShieldCheck}
            title="授权接管"
            desc="仅授权当前实例。停止后授权自动失效。"
            extra={<Dot on={granted}>{granted ? '已授权' : '未授权'}</Dot>}
          />
          <Row
            icon={Unplug}
            title="撤销授权"
            desc="撤销后原服务保持运行，停止按钮消失。"
            extra={null}
          />
        </Card>
        <Info>
          只操作本应用创建的测试服务，不扫描其他进程。彻底退出工作台时测试服务自动释放。
        </Info>
      </>
    )
  if (page === 3) detail = <Privacy />
  if (page === 4)
    detail = (
      <Card
        title={'本机记录 · ' + data.history.length}
        extra={
          data.history.length > 0 && (
            <div className="buttons">
              {confirm && (
                <button onClick={() => setConfirm(false)}>取消</button>
              )}
              <button
                onClick={async () => {
                  if (!confirm) return setConfirm(true)
                  try {
                    await invoke('clear_history')
                    setConfirm(false)
                  } catch (e) {
                    tell(String(e))
                  }
                }}
              >
                {confirm ? '确认清空' : '清空记录'}
              </button>
            </div>
          )
        }
      >
        <p className="hint">只保留最近 40 条验证操作，不记录便笺和资料正文。</p>
        <Logs data={data} />
      </Card>
    )
  return (
    <div className="shell">
      <aside>
        <div data-tauri-drag-region className="side-drag" />
        <div className="brand">
          <img src={mark} alt="" />
          个人工作台
        </div>
        <nav>
          {pages.map(([name, I], i) => (
            <button
              key={name}
              className={page === i ? 'active' : ''}
              onClick={() => navigate(i)}
            >
              <I size={17} />
              {name}
            </button>
          ))}
        </nav>
        <div className="side-tail">
          <span>
            <Database size={15} /> 本机存储
          </span>
          <small>M0 · 技术验证版</small>
        </div>
      </aside>
      <main>
        <header data-tauri-drag-region>
          <h1>{pages[page][0]}</h1>
          {quick}
        </header>
        <div className="content" key={page}>
          {detail}
        </div>
        <footer>
          <Dot on>本机运行</Dot>
          <span>仅使用样例数据</span>
        </footer>
      </main>
      {notification}
    </div>
  )
}

createRoot(document.getElementById('root')!).render(<App />)
