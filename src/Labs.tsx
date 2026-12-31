import { Backups } from './Backups'
import { useRef, useState, type ReactNode } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  Activity,
  ArrowUpRight,
  Check,
  CircleCheck,
  Command,
  Eye,
  FileText,
  FolderOpen,
  LockKeyhole,
  PanelTop,
  Play,
  RefreshCw,
  ShieldCheck,
} from 'lucide-react'
import { Card, Dot, Info, Logs, Row } from './ui'
import type { Commands, Page, Snapshot } from './projects/model'
import mark from './mark.svg'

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
          extra={<ShieldCheck size={18} color="#2b5b78" />}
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

export function Sample({
  show,
  notification,
}: {
  show: Commands['show']
  notification: ReactNode
}) {
  const strip = <div className="strip" data-tauri-drag-region />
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
        desc="返回窗口与权限，再次切回即可检查便笺。"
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
}
export function Lab({
  data,
  commands,
  page,
}: {
  data: Snapshot
  commands: Commands
  page: Page
}) {
  const { tell, refresh, show } = commands
  const [confirm, setConfirm] = useState(false)
  const sample = data.windows.includes('sample')
  const launch = (
    <button className="primary" onClick={() => show('sample')}>
      <Play fill="currentColor" size={13} />
      {sample ? '切回项目' : '继续工作'}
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

  const [devMode, setDevMode] = useState<boolean>(() => {
    try {
      return localStorage.getItem('su.devMode') === '1'
    } catch {
      return false
    }
  })

  const toggleDevMode = () => {
    const next = !devMode
    setDevMode(next)
    try {
      localStorage.setItem('su.devMode', next ? '1' : '0')
    } catch {}
    window.dispatchEvent(new Event('su-dev-mode'))
    tell(next ? '已显示「应用中心（后台服务与端口监控）」' : '已隐藏后台服务监控，界面恢复精简模式')
  }

  const openSuite = async (url: string, name: string) => {
    try {
      await invoke('open_suite_url', { url })
      tell('已打开 ' + name)
    } catch (e) {
      tell(String(e))
    }
  }

  let detail: ReactNode = null
  if (page === 'windows')
    detail = (
      <>
        <Backups />
        <Card title="素序 · SuSuite 生态应用">
          <p className="hint" style={{ paddingTop: 4 }}>
            工作台是「素序 1 + 4」本地效率生态的中枢，单装即可用；装齐兄弟应用后可一键直达，数据全部只留在你本机。
          </p>
          <div className="buttons" style={{ flexWrap: 'wrap', paddingBottom: 10 }}>
            <button onClick={() => void openSuite('clipstack://open', 'ClipStack')}>
              打开 ClipStack
              <ArrowUpRight size={14} />
            </button>
            <button onClick={() => void openSuite('calendartodo://today', 'CalendarTodo')}>
              打开 CalendarTodo
              <ArrowUpRight size={14} />
            </button>
            <button onClick={() => void openSuite('markwrite://focus?enabled=0', '墨写 MarkWrite')}>
              打开 墨写 MarkWrite
              <ArrowUpRight size={14} />
            </button>
            <button onClick={() => void openSuite('activitylogger://dashboard', '素时账本')}>
              打开 素时账本
              <ArrowUpRight size={14} />
            </button>
            <button
              onClick={() =>
                void openSuite(
                  `activitylogger://log?project=${encodeURIComponent(
                    data.workspace?.active
                      ? (data.workspace.projects.find((p) => p.id === data.workspace?.active)?.name ?? '个人工作台')
                      : '个人工作台',
                  )}&minutes=25`,
                  '素时账本（已记 25 分钟）',
                )
              }
            >
              向素时账本记 25 分钟
              <ArrowUpRight size={14} />
            </button>
            <button
              className="primary"
              onClick={async () => {
                try {
                  await invoke('open_suite_url', { url: 'calendartodo://today' })
                  await invoke('open_suite_url', { url: 'clipstack://pause?minutes=25' })
                  tell('已开启 25 分钟专注仪式：日程已就位，ClipStack 静默免打扰 25 分钟')
                } catch (e) {
                  tell(String(e))
                }
              }}
            >
              开启 25 分钟专注仪式
              <ArrowUpRight size={14} />
            </button>
          </div>
          <p className="hint" style={{ paddingTop: 2 }}>
            一键场景联动套餐（自动同步所有运行中的素序应用开关）：
          </p>
          <div className="buttons" style={{ flexWrap: 'wrap', paddingBottom: 10 }}>
            <button onClick={() => void openSuite('activitylogger://preset?mode=writer', '写作者套餐')}>
              写作者套餐
            </button>
            <button onClick={() => void openSuite('activitylogger://preset?mode=office', '上班族套餐')}>
              上班族套餐
            </button>
            <button onClick={() => void openSuite('activitylogger://preset?mode=quiet', '安静单品模式')}>
              安静单品模式
            </button>
          </div>
        </Card>
        <Card title="界面精简与开发者选项">
          <Row
            icon={Activity}
            title="显示后台服务与端口监控（开发者模式）"
            desc="默认对日常用户隐藏「应用中心」的本地进程、Docker 与端口监控；开发者可随时打开。"
            extra={
              <button onClick={toggleDevMode}>
                {devMode ? '已开启 · 点击隐藏' : '未开启 · 点击显示'}
              </button>
            }
          />
          <Row
            icon={Command}
            title="素序五款应用无冲突快捷键参考"
            desc="ClipStack 快速粘贴 ⌥Space · CalendarTodo 贴边日历 ⌥C · 工作台快捷切换 ⌥W · 所有单品均可在各自设置中自定义。"
            extra={<Dot on={true}>v2.1</Dot>}
          />
        </Card>
        <Card title="窗口复用测试 · 样例窗口" extra={launch}>
          <Row
            icon={FolderOpen}
            title="ClipStack 样例"
            desc="打开样例，在便笺里输入文字。再次切回这里，检查文字是否保留。"
            extra={<Dot on={sample}>{sample ? '已打开' : '未打开'}</Dot>}
          />
        </Card>
        <Card title="快捷面板与桌面浮窗">{entries}</Card>
        <Card
          title="窗口识别与预览"
          extra={
            <button onClick={refresh}>
              <RefreshCw size={14} />
              重新检查
            </button>
          }
        >
          <Row
            icon={FolderOpen}
            title={data.inspect ? '可核对部分应用的文档地址' : '辅助功能未授权'}
            desc="仅在启动时核对目标窗口。无法确认时保留手动打开入口，不读取窗口标题。"
            extra={<LockKeyhole size={15} />}
          />
          <Row
            icon={Eye}
            title={
              data.capture === null
                ? '此平台尚未接入'
                : data.capture
                  ? '屏幕录制已授权'
                  : '屏幕录制未授权'
            }
            desc="在应用中心按需预览可见窗口。未授权时仍可启动应用。"
            extra={<LockKeyhole size={15} />}
          />
        </Card>
      </>
    )
  if (page === 'privacy') detail = <Privacy />
  if (page === 'logs')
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
        <p className="hint">
          保留最近 40 条工作台操作，最长 90
          天。清空不影响项目设置及上次打开方式。
        </p>
        <Logs data={data} />
      </Card>
    )

  return detail
}
