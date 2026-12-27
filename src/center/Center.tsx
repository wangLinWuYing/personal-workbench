import { useState, useEffect } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  AppWindow,
  ArrowUpRight,
  ChevronRight,
  Cpu,
  Eye,
  LayoutGrid,
  MemoryStick,
  PanelTop,
  Plus,
  RefreshCw,
  Search,
  ShieldCheck,
  Star,
  TriangleAlert,
  X,
} from 'lucide-react'
import { Modal } from '../desk/Assets'
import { Card, Dot, Icon, Info } from '../ui'
import {
  api,
  type Actions,
  type Snapshot,
  type Project,
} from '../projects/model'
import {
  appAction,
  bytes,
  change,
  kinds,
  percent,
  ram,
  status,
  useApps,
  useRead,
  type AppInfo,
  type Change,
  type Overview,
  type Item,
  type Point,
} from './model'
import { AppIcon, Favorite } from './Widgets'
type Props = { a: Actions; data: Snapshot; projects: Project[] }
type Run = (c: Change) => Promise<boolean>
type Preview = { title: string; image: string; id: number }
function PreviewDialog({
  app,
  close,
  a,
  data,
}: {
  app: AppInfo
  close: () => void
  data: Snapshot
  a: Actions
}) {
  const [shots, setShots] = useState<Preview[]>()
  const [err, warn] = useState('')
  const [busy, wait] = useState(false)
  async function load() {
    wait(true)
    warn('')
    setShots(undefined)
    try {
      if (!data.capture) {
        const ok = await invoke<boolean>('center_capture')
        await a.refresh()
        if (!ok)
          throw '未获得屏幕录制权限。可在系统设置中允许个人工作台后再重试。'
      }
      setShots(await appAction<Preview[]>(app.id, 'preview'))
    } catch (e) {
      warn(String(e))
    } finally {
      wait(false)
    }
  }
  useEffect(() => {
    if (data.capture) void load()
  }, [])
  async function activate(id?: number) {
    try {
      await appAction(app.id, id ? 'focus' : 'open', id)
      close()
    } catch (e) {
      warn(String(e))
    }
  }
  return (
    <Modal title={app.name + ' · 窗口预览'} close={close}>
      <div className="sheet-body">
        {!data.capture && !shots && (
          <Info>
            预览需要 macOS
            屏幕录制权限，只在此处读取所选应用的可见窗口。画面不写入磁盘。仍可直接切换应用。
          </Info>
        )}
        {busy && <p className="hint">正在读取窗口…</p>}
        {shots?.length === 0 && <p>没有找到可以预览的可见窗口。</p>}
        {!!shots?.length && (
          <div className="window-shots">
            {shots.map((s) => (
              <button
                key={s.id}
                disabled={!data.inspect}
                onClick={() => activate(s.id)}
              >
                <img src={s.image} alt="" />
                <span className="truncate">{s.title || app.name}</span>
              </button>
            ))}
          </div>
        )}
        {shots && !data.inspect && (
          <p className="hint">精确切换到指定窗口需要系统辅助功能权限。</p>
        )}
        {err && <p className="warn-text">{err}</p>}
      </div>
      <div className="sheet-actions">
        <button disabled={busy} onClick={load}>
          {data.capture ? '刷新预览' : '请求预览权限'}
        </button>
        <button className="primary" onClick={() => activate()}>
          切换到应用
        </button>
      </div>
    </Modal>
  )
}

function Graph({
  points,
  metric,
  end,
}: {
  points: Point[]
  metric: 1 | 2
  end: number
}) {
  const [cursor, setCursor] = useState<number>()
  const start = end - 3600
  const time = start + (cursor ?? 1) * 3600
  const nearest =
    cursor === undefined
      ? undefined
      : points.reduce<Point | undefined>(
          (best, p) =>
            Math.abs(p[0] - time) < Math.abs((best?.[0] ?? -Infinity) - time)
              ? p
              : best,
          undefined,
        )
  const sample =
    nearest && Math.abs(nearest[0] - time) <= 10 ? nearest : undefined
  const max = Math.max(
    metric === 1 ? 100 : 1,
    ...points.map((p) => p[metric] ?? 0),
  )
  const segments: string[][] = []
  let last = 0
  for (const point of points) {
    const value = point[metric]
    if (value == null || point[0] < start) {
      last = 0
      continue
    }
    if (!last || point[0] - last > 20) segments.push([])
    const xy =
      ((point[0] - start) / 6).toFixed(2) +
      ',' +
      (79 - (75 * value) / max).toFixed(2)
    segments[segments.length - 1].push(xy)
    last = point[0]
  }
  const fmt = metric === 1 ? percent : bytes
  return (
    <div className={'metric metric-' + metric}>
      <div className="between">
        <b>
          {metric === 1 ? 'CPU' : '内存'} · {fmt(points.at(-1)?.[metric])}
        </b>
        <small>{fmt(max)}</small>
      </div>
      <div
        className="plot"
        onMouseLeave={() => setCursor(undefined)}
        onMouseMove={(event) => {
          const rect = event.currentTarget.getBoundingClientRect()
          setCursor(
            Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width)),
          )
        }}
      >
        {cursor !== undefined && (
          <div className="time-guide" style={{ left: cursor * 100 + '%' }}>
            <span style={cursor > 0.65 ? { right: 6 } : { left: 6 }}>
              {new Date((sample?.[0] ?? time) * 1000).toLocaleTimeString(
                'zh-CN',
              )}{' '}
              · {fmt(sample?.[metric])}
            </span>
          </div>
        )}
        <svg
          viewBox="0 0 600 84"
          preserveAspectRatio="none"
          role="img"
          aria-label={metric === 1 ? 'CPU 变化趋势' : '内存变化趋势'}
        >
          {segments.map((s, i) =>
            s.length === 1 ? (
              <circle
                key={i}
                cx={s[0].split(',')[0]}
                cy={s[0].split(',')[1]}
                r="2.4"
                fill="currentColor"
              />
            ) : (
              <polyline
                key={i}
                points={s.join(' ')}
                fill="none"
                stroke="currentColor"
                strokeWidth="2.3"
                strokeLinejoin="round"
                strokeLinecap="round"
              />
            ),
          )}
        </svg>
        {!segments.length && <small>暂无采样</small>}
      </div>
      <div className="between">
        <small>60 分钟前</small>
        <small>30 分钟前</small>
        <small>现在</small>
      </div>
    </div>
  )
}

function ServiceDetails({
  item,
  at,
  close,
  run,
  pending,
  error,
}: {
  item?: Item
  at: number
  close: () => void
  run: Run
  pending: boolean
  error: string
}) {
  const { data, error: readError } = useRead<Point[]>(
    'history',
    item?.id || 'host',
  )
  const [mode, setMode] = useState<'normal' | 'grant' | 'stop' | 'start'>(
    'normal',
  )
  const [always, remember] = useState(false)
  const grant = item?.grant
  const operate = async (action: 'wake' | 'stop' | 'start') => {
    if (
      item &&
      (await run({
        type: 'operate',
        id: item.id,
        revision: item.revision,
        action,
      }))
    )
      close()
  }
  const stopText = item?.app ? '请求退出' : '停止服务'
  return (
    <Modal title={(item?.name || '本机资源') + ' · 最近一小时'} close={close}>
      <div className="sheet-body">
        {item && (
          <div className="service-description">
            <b>
              {kinds[item.kind][0]} · {status(item)}{' '}
              {item.ports.map((p) => ' :' + p).join(' ')}
            </b>
            <div>{item.location}</div>
            {item.cwd && <div>工作目录　{item.cwd}</div>}
            <small>
              身份 {item.id.slice(0, 10)} ·{' '}
              {grant === 'always' ? '永久记住' : grant ? '本次授权' : '只读'}
            </small>
          </div>
        )}
        {item?.alerts.map((msg) => (
          <div className="warn-text" key={msg}>
            {msg}
          </div>
        ))}
        {mode === 'normal' ? (
          <>
            <Graph points={data || []} end={at} metric={1} />
            <Graph points={data || []} end={at} metric={2} />
            <small>
              {!item
                ? '整机 CPU 与活跃、压缩和有线内存'
                : item.kind === 'docker'
                  ? '容器资源'
                  : '主进程驻留内存，CPU 按单核 100% 计算'}{' '}
              · 采样缺失时保留空白
            </small>
            {item && !item.canControl && (
              <p className="hint">
                当前只支持查看。服务未运行、身份不明确或系统限制时无法接管。
              </p>
            )}
          </>
        ) : mode === 'grant' ? (
          <div className="grant-note">
            <Info>
              只授权这个服务的
              {item?.app
                ? '唤起和正常退出'
                : item?.kind === 'docker'
                  ? '启动和停止'
                  : '正常停止'}
              。授权不会立即执行操作，也不包括项目数据访问。
            </Info>
            <label>
              <input
                type="checkbox"
                checked={always}
                onChange={(e) => remember(e.target.checked)}
              />
              永久记住
            </label>
            <p className="hint">
              {always
                ? '保存到本机。下次确认同一服务后恢复授权，可以随时撤销。'
                : '仅本次实例有效。服务重启或退出工作台后需要重新授权。'}
            </p>
          </div>
        ) : (
          <Info>
            {mode === 'start'
              ? '启动所选容器及其已配置的入口程序。'
              : item?.kind === 'docker'
                ? '容器会先收到停止请求。等待 10 秒后，Docker 可能强制结束容器，请先保存工作。'
                : item?.kind === 'database'
                  ? '停止数据库会断开现有连接，可能影响未提交的事务。请先保存工作。'
                  : item?.app
                    ? '应用将收到正常退出请求，请先保存文档。'
                    : '停止会中断正在处理的请求和依赖此服务的任务。'}
          </Info>
        )}
        {(error || readError) && (
          <p className="warn-text">{error || readError}</p>
        )}
      </div>
      {item && (
        <div className="sheet-actions center-actions">
          {mode !== 'normal' ? (
            <>
              <button disabled={pending} onClick={() => setMode('normal')}>
                返回
              </button>
              {mode === 'grant' ? (
                <button
                  className="primary"
                  disabled={pending}
                  onClick={async () => {
                    if (
                      await run({
                        type: 'grant',
                        id: item.id,
                        revision: item.revision,
                        always,
                      })
                    )
                      setMode('normal')
                  }}
                >
                  确认授权
                </button>
              ) : (
                <button
                  disabled={pending}
                  className={mode === 'stop' ? 'danger' : 'primary'}
                  onClick={() => operate(mode)}
                >
                  {mode === 'stop' ? '确认' + stopText : '确认启动'}
                </button>
              )}
            </>
          ) : (
            <>
              {!item.live && item.alerts.length > 0 && (
                <button
                  disabled={pending}
                  onClick={async () => {
                    if (await run({ type: 'dismiss', id: item.id })) close()
                  }}
                >
                  知道了
                </button>
              )}
              {grant && (
                <button
                  disabled={pending}
                  onClick={() => run({ type: 'revoke', id: item.id })}
                >
                  撤销授权
                </button>
              )}
              <div className="grow" />
              {item.canControl &&
                (!grant ? (
                  <button
                    className="primary"
                    disabled={pending}
                    onClick={() => setMode('grant')}
                  >
                    <ShieldCheck size={15} />
                    授权接管
                  </button>
                ) : (
                  <>
                    {item.app && (
                      <button
                        disabled={pending}
                        onClick={() => operate('wake')}
                      >
                        唤起
                      </button>
                    )}
                    <button
                      className={item.live ? 'danger' : 'primary'}
                      disabled={pending}
                      onClick={() => setMode(item.live ? 'stop' : 'start')}
                    >
                      {item.live ? stopText : '启动容器'}
                    </button>
                  </>
                ))}
            </>
          )}
        </div>
      )}
    </Modal>
  )
}
function Grants({
  close,
  run,
  pending,
  error,
  items,
}: {
  close: () => void
  run: Run
  pending: boolean
  error: string
  items: Item[]
}) {
  const { data, error: readError } =
    useRead<{ name: string; id: string }[]>('permissions')
  const entries = [...(data || []), ...items.filter((i) => i.grant === 'once')]
  return (
    <Modal title="接管授权" close={close}>
      <div className="sheet-body">
        <p className="hint">
          永久授权保存在本机。撤销不会停止服务，离线服务同样可以撤销。
        </p>
        {!entries.length && <div className="empty">还没有授权服务</div>}
        {entries.map((r) => {
          const item = items.find((i) => i.id === r.id)
          return (
            <div className="row" key={r.id}>
              <Icon icon={ShieldCheck} />
              <div className="grow">
                <b>{r.name}</b>
                <small>
                  {item?.grant === 'once' ? '本次实例' : '永久记住'} ·{' '}
                  {item ? status(item) : '未发现'} · {r.id.slice(0, 10)}
                </small>
              </div>
              <button
                disabled={pending}
                onClick={() => run({ type: 'revoke', id: r.id })}
              >
                撤销授权
              </button>
            </div>
          )
        })}
        {(error || readError) && (
          <p className="warn-text">{error || readError}</p>
        )}
      </div>
    </Modal>
  )
}
export function Center({ a, data, projects }: Props) {
  const { apps, error: appError } = useApps()
  const { data: view, error: readError } = useRead<Overview>('summary')
  const [search, find] = useState('')
  const [tab, select] = useState('services')
  const [group, filter] = useState('')
  const [preview, show] = useState<AppInfo>()
  const [detail, inspect] = useState('')
  const [pending, wait] = useState(false)
  const [err, warn] = useState('')
  const [more, expand] = useState(24)
  const rows = view?.items || []
  const current = rows.find((i) => i.id === detail)
  const alerts = rows.filter((i) => i.alerts.length)
  const term = search.trim().toLowerCase()
  const visible = rows.filter(
    (i) =>
      (group === 'alerts' ? i.alerts.length : !group || group === i.kind) &&
      [i.name, i.location, i.ports.join(' '), i.cwd, kinds[i.kind][0]]
        .join(' ')
        .toLowerCase()
        .includes(term),
  )
  const favorites = apps.filter((app) => app.favorite)
  const matched = apps.filter(
    (i) =>
      (tab !== 'running' || i.running) && i.name.toLowerCase().includes(term),
  )
  const run: Run = async (c) => {
    wait(true)
    warn('')
    try {
      a.tell(await change(c))
      return true
    } catch (e) {
      warn(String(e))
      return false
    } finally {
      wait(false)
    }
  }
  const close = () => {
    inspect('')
    warn('')
  }
  async function add(custom: boolean) {
    try {
      const pick = await api.choose('app')
      if (pick) await run({ type: 'add', path: pick.path, custom })
    } catch (e) {
      warn(String(e))
    }
  }
  const error = err || readError || appError
  const host = () => inspect('host')
  return (
    <>
      <Card
        title="收藏应用"
        extra={
          <div className="buttons">
            <button
              className="link"
              disabled={pending}
              onClick={() => add(false)}
            >
              <Plus size={14} />
              添加应用
            </button>
            <button
              className="link"
              onClick={() => {
                select('apps')
                find('')
              }}
            >
              全部应用
              <ChevronRight size={14} />
            </button>
          </div>
        }
      >
        {favorites.length ? (
          <div className="launch-strip">
            {favorites.map((app) => (
              <Favorite key={app.id} app={app} a={a} />
            ))}
          </div>
        ) : (
          <button className="empty-note" onClick={() => select('apps')}>
            <Star size={16} />
            在全部应用中点击星标，把常用软件放在这里
          </button>
        )}
      </Card>
      <div className="overview-bar">
        <button onClick={host}>
          <Icon icon={Cpu} />
          <span>
            整机 CPU<b>{percent(view?.cpu)}</b>
          </span>
          <Meter value={view?.cpu} />
        </button>
        <button onClick={host}>
          <Icon icon={MemoryStick} tone="mint" />
          <span>
            内存使用<b>{percent(ram(view))}</b>
          </span>
          <Meter value={ram(view)} green />
        </button>
        <button
          onClick={() => {
            select('services')
            filter('')
            find('')
          }}
        >
          <Icon icon={LayoutGrid} tone="blue" />
          <span>
            运行服务<b>{rows.filter((i) => i.live && i.available).length} 项</b>
          </span>
        </button>
        <button
          onClick={() => {
            if (view?.pressure) host()
            else {
              select('services')
              filter('alerts')
              find('')
            }
          }}
        >
          <Icon icon={TriangleAlert} tone="peach" />
          <span>
            异常提醒
            <b className={alerts.length || view?.pressure ? 'warn-text' : ''}>
              {alerts.length + Number(!!view?.pressure)} 项
            </b>
          </span>
        </button>
      </div>
      {view?.pressure && (
        <button className="pressure" onClick={host}>
          本机内存连续一分钟超过 90%，查看趋势
          <ChevronRight size={14} />
        </button>
      )}
      <div className="center-panel card">
        <div className="center-tools">
          <div className="segmented">
            {[
              ['services', '后台服务'],
              ['running', '运行应用'],
              ['apps', '全部应用'],
            ].map(([key, name]) => (
              <button
                key={key}
                aria-pressed={tab === key}
                onClick={() => {
                  select(key)
                  filter('')
                  expand(24)
                  find('')
                }}
              >
                {name}
              </button>
            ))}
          </div>
          <label className="center-search">
            <Search size={14} />
            <input
              placeholder={
                tab === 'services' ? '搜索名称、路径或端口' : '搜索应用'
              }
              value={search}
              onChange={(e) => {
                find(e.target.value)
                expand(24)
              }}
            />
            {search && (
              <button className="link" onClick={() => find('')}>
                <X size={12} />
              </button>
            )}
          </label>
          <button
            className="square"
            disabled={pending}
            title="刷新"
            aria-label="刷新"
            onClick={() => run({ type: 'refresh' })}
          >
            <RefreshCw size={15} className={pending ? 'spin' : ''} />
          </button>
        </div>
        {error && !detail && <p className="warn-text">{error}</p>}
        {tab === 'services' ? (
          <>
            <div className="center-tools subtools">
              <select
                aria-label="服务类别"
                value={group}
                onChange={(e) => filter(e.target.value)}
              >
                <option value="">全部服务 · {rows.length}</option>
                {Object.entries(kinds).map(([id, [name]]) => (
                  <option key={id} value={id}>
                    {name} · {rows.filter((r) => r.kind === id).length}
                  </option>
                ))}
                <option value="alerts">异常提醒 · {alerts.length}</option>
              </select>
              <div className="grow" />
              <button
                className="link"
                onClick={() => add(true)}
                disabled={pending}
              >
                <Plus size={14} />
                自定义应用
              </button>
              <button className="link" onClick={() => inspect('grants')}>
                <ShieldCheck size={14} />
                接管授权
              </button>
              <button className="link" onClick={() => a.show('service')}>
                <PanelTop size={14} />
                服务浮窗
              </button>
            </div>
            {view?.at ? (
              <small className="sampling">
                最近更新 {new Date(view.at * 1000).toLocaleTimeString('zh-CN')}
                　·　{!view.ports ? '监听状态不可用　·　' : ''}
                {!view.running ? '应用状态不可用　·　' : ''}
                {view.docker ? '已连接本机 Docker' : '未连接本机 Docker'}
              </small>
            ) : (
              <p className="hint">正在检查本机服务…</p>
            )}
            <div className="service-grid labels">
              <span>名称与端口</span>
              <span>CPU</span>
              <span>内存</span>
              <span>状态</span>
              <span>接管</span>
              <span />
            </div>
            {visible.map((row) => {
              const [kind, I, tone] = kinds[row.kind]
              const project =
                row.cwd &&
                projects
                  .filter(
                    (p) =>
                      row.cwd === p.details.config.root ||
                      row.cwd?.startsWith(p.details.config.root + '/'),
                  )
                  .sort(
                    (a, b) =>
                      b.details.config.root.length -
                      a.details.config.root.length,
                  )[0]
              return (
                <button
                  key={row.id}
                  className="service-grid service-entry"
                  onClick={() => inspect(row.id)}
                >
                  <div className="entry-name">
                    <Icon icon={I} tone={tone} />
                    <div className="grow">
                      <b className="truncate" title={row.location}>
                        {row.name}
                      </b>
                      <small className="truncate">
                        {[
                          kind,
                          project && project.name,
                          row.ports.length ? ':' + row.ports.join(' · :') : '',
                        ]
                          .filter(Boolean)
                          .join(' · ')}
                      </small>
                    </div>
                  </div>
                  <span>{percent(row.cpu)}</span>
                  <span>{bytes(row.bytes)}</span>
                  {row.alerts.length ? (
                    <small
                      className="warn-text truncate"
                      title={row.alerts.join(' · ')}
                    >
                      {row.alerts[0]}
                    </small>
                  ) : (
                    <Dot on={row.live}>{status(row)}</Dot>
                  )}
                  <span className={row.grant ? 'managed' : ''}>
                    {row.grant === 'always'
                      ? '已记住'
                      : row.grant
                        ? '已授权'
                        : '只读'}
                  </span>
                  <ChevronRight size={14} />
                </button>
              )
            })}
            {!visible.length && !!view?.at && (
              <div className="empty">
                {group === 'alerts'
                  ? '暂无异常提醒'
                  : group === 'docker' && !view.docker
                    ? '本机 Docker 未连接'
                    : '没有符合条件的服务'}
              </div>
            )}
          </>
        ) : (
          <>
            <p className="hint">
              点击应用图标即可启动或切换。点击「预览」按需查看可见窗口。
            </p>
            <div className="app-list">
              {matched.slice(0, more).map((app) => (
                <div key={app.id} className="app-row">
                  <button
                    className="app-open"
                    title={app.path}
                    onClick={() =>
                      void appAction(app.id, 'open')
                        .then(a.tell)
                        .catch((e) => warn(String(e)))
                    }
                  >
                    <AppIcon app={app} />
                    <div className="grow">
                      <b className="truncate">{app.name}</b>
                      <small>
                        {app.running
                          ? '运行中 · ' + bytes(app.bytes)
                          : '启动应用'}
                        {app.custom ? ' · 自定义' : ''}
                      </small>
                    </div>
                  </button>
                  {app.custom && (
                    <button
                      className="square"
                      title="移出自定义服务"
                      disabled={pending}
                      onClick={() => run({ type: 'removeCustom', id: app.id })}
                    >
                      <X size={14} />
                    </button>
                  )}
                  {app.running ? (
                    <button className="link" onClick={() => show(app)}>
                      <Eye size={14} />
                      预览
                    </button>
                  ) : (
                    <ArrowUpRight size={14} />
                  )}
                  <button
                    className="square"
                    title={app.favorite ? '取消收藏' : '收藏应用'}
                    disabled={pending}
                    onClick={() =>
                      run({ type: 'favorite', id: app.id, on: !app.favorite })
                    }
                  >
                    <Star
                      size={16}
                      fill={app.favorite ? '#f2bc4e' : 'none'}
                      color={app.favorite ? '#d7961b' : 'currentColor'}
                    />
                  </button>
                </div>
              ))}
            </div>
            {!matched.length && (
              <div className="empty">
                <AppWindow size={18} />
                没有匹配的应用
              </div>
            )}
            {more < matched.length && (
              <button className="load-apps" onClick={() => expand(more + 24)}>
                显示更多 · 还有 {matched.length - more} 个应用
              </button>
            )}
          </>
        )}
      </div>
      {preview && (
        <PreviewDialog
          app={preview}
          close={() => show(undefined)}
          a={a}
          data={data}
        />
      )}
      {detail === 'grants' ? (
        <Grants
          close={close}
          pending={pending}
          items={rows}
          error={err}
          run={run}
        />
      ) : detail === 'host' || current ? (
        <ServiceDetails
          key={current?.revision || 'host'}
          item={current}
          at={view?.at || 0}
          close={close}
          run={run}
          pending={pending}
          error={err}
        />
      ) : detail ? (
        <Modal title="服务状态已更新" close={close}>
          <div className="sheet-body">此实例已停止或不可用。</div>
        </Modal>
      ) : null}
    </>
  )
}
function Meter({ value, green }: { value?: number | null; green?: boolean }) {
  return (
    <span className={'meter ' + (green ? 'green' : '')}>
      <i style={{ width: Math.min(100, value || 0) + '%' }} />
    </span>
  )
}
