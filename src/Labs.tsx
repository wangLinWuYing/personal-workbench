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
  Power,
  RefreshCw,
  ShieldCheck,
  SquareTerminal,
  Unplug,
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
  const { port, granted } = data.service
  const sample = data.windows.includes('sample')
  const launch = (
    <button className="primary" onClick={() => show('sample')}>
      <Play fill="currentColor" size={13} />
      {sample ? '切回项目' : '继续工作'}
    </button>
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

  let detail: ReactNode = null
  if (page === 'windows')
    detail = (
      <>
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
            desc="此版本只查询权限，不采集画面。未授权时仍可使用其他功能。"
            extra={<LockKeyhole size={15} />}
          />
        </Card>
      </>
    )
  if (page === 'service')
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
