import { useState, type ReactNode } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  ArrowUpRight,
  ChevronRight,
  Pin,
  PinOff,
  PanelRightClose,
  PanelRightOpen,
  AppWindow,
} from 'lucide-react'
import { Card, Dot, Icon } from '../ui'
import { useImage } from '../desk/media'
import type { Actions } from '../projects/model'
import {
  type AppInfo,
  type Overview,
  type Item,
  appAction,
  percent,
  ram,
  bytes,
  status,
  useRead,
} from './model'

export function AppIcon({ app }: { app: AppInfo }) {
  const img = useImage('center-' + app.id, () => appAction(app.id, 'icon'))
  return img ? (
    <img className="center-icon" alt="" src={img} />
  ) : (
    <Icon icon={AppWindow} />
  )
}
export function Favorite({ app, a }: { app: AppInfo; a: Actions }) {
  return (
    <button
      className="launcher"
      title={app.name}
      onClick={() =>
        void appAction(app.id, 'open')
          .then(a.tell)
          .catch((e) => a.tell(String(e)))
      }
    >
      <AppIcon app={app} />
      <span className="truncate">
        {app.name === 'Visual Studio Code' ? 'VS Code' : app.name}
      </span>
    </button>
  )
}
function Mini({ row }: { row: Item }) {
  return (
    <div className="mini-row">
      <Dot on={row.live && row.available}>
        <span className="truncate">{row.name}</span>
      </Dot>
      <small className={row.alerts.length ? 'warn-text' : ''}>
        {row.alerts[0] || (!row.live ? status(row) : bytes(row.bytes))}
      </small>
    </div>
  )
}
function Vitals({ data }: { data?: Overview }) {
  return (
    <div className="vitals">
      <span>
        CPU <b>{percent(data?.cpu)}</b>
      </span>
      <span>
        内存{' '}
        <b className={data?.pressure ? 'warn-text' : ''}>
          {percent(ram(data))}
        </b>
      </span>
      <span>
        {data?.items.filter((i) => i.live && i.available).length ?? '–'} 运行中
      </span>
    </div>
  )
}
export function AlertCount() {
  const { data } = useRead<Overview>('summary')
  const n =
    (data?.items.filter((i) => i.alerts.length).length ?? 0) +
    Number(!!data?.pressure)
  return n > 0 ? (
    <span className="alert-count" aria-label={n + ' 项异常提醒'}>
      {n}
    </span>
  ) : null
}
export function MiniServices({ a }: { a: Actions }) {
  const { data, error } = useRead<Overview>('summary')
  return (
    <Card
      title="后台服务"
      extra={
        <div className="buttons">
          <button className="link" onClick={() => a.show('service')}>
            服务浮窗
            <ArrowUpRight size={13} />
          </button>
          <button className="link" onClick={() => a.navigate('service')}>
            应用中心
            <ChevronRight size={13} />
          </button>
        </div>
      }
    >
      <Vitals data={data} />
      {data?.items.slice(0, 3).map((row) => (
        <Mini key={row.id} row={row} />
      ))}
      {!data?.items.length && (
        <p className="hint">
          {error || (!data?.at ? '正在检查本机服务…' : '暂无可识别的服务')}
        </p>
      )}
    </Card>
  )
}
export function Floating({
  children,
  title,
  tell,
}: {
  children: ReactNode
  title: string
  tell: (s: string) => void
}) {
  const [pinned, pin] = useState(true)
  const [folded, fold] = useState(false)
  async function adjust(p: boolean, f: boolean) {
    try {
      await invoke('float_mode', { pinned: p, folded: f })
      pin(p)
      fold(f)
    } catch (e) {
      tell(String(e))
    }
  }
  return (
    <>
      <div className="strip float-strip" data-tauri-drag-region>
        {folded ? (
          <button className="link" onClick={() => adjust(pinned, false)}>
            <PanelRightOpen size={14} />
            {title}
          </button>
        ) : (
          <>
            <button
              className="square"
              title={pinned ? '取消置顶' : '置顶'}
              onClick={() => adjust(!pinned, false)}
            >
              {pinned ? <Pin size={14} /> : <PinOff size={14} />}
            </button>
            <button
              className="square"
              title="贴边收起"
              onClick={() => adjust(pinned, true)}
            >
              <PanelRightClose size={14} />
            </button>
          </>
        )}
      </div>
      {!folded && children}
    </>
  )
}
export function ServiceWidget({ tell }: { tell: (s: string) => void }) {
  const { data, error } = useRead<Overview>('summary')
  return (
    <div className="popup widget live-widget">
      <Floating title="后台服务" tell={tell}>
        <div className="between">
          <h2>后台服务</h2>
          <small>
            {data?.at
              ? new Date(data.at * 1000).toLocaleTimeString('zh-CN')
              : '采集中'}
          </small>
        </div>
        <Vitals data={data} />
        <div className="mini-scroll">
          {data?.items.map((row) => (
            <Mini row={row} key={row.id} />
          ))}
          {!data?.items.length && <small>{error || '暂无可用服务'}</small>}
        </div>
        <button
          onClick={() =>
            void invoke('center_show').catch((e) => tell(String(e)))
          }
        >
          打开应用中心 <ArrowUpRight size={14} />
        </button>
      </Floating>
    </div>
  )
}
