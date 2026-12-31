import { Usage, Views, type Smart } from './References'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  ArrowUpRight,
  Check,
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  CloudOff,
  File,
  FileAudio,
  FileText,
  Film,
  FolderOpen,
  FolderPlus,
  Image,
  Layers,
  Link2,
  LoaderCircle,
  RefreshCw,
  Search,
  Trash2,
  X,
} from 'lucide-react'
import { Card, Icon } from '../ui'
import { api, leaf, when, type Actions, type Project } from '../projects/model'
import {
  change,
  file,
  size,
  useImage,
  useMedia,
  type Asset,
  type By,
  type Group,
  type View,
  type Change,
} from './media'

export function Modal({
  title,
  children,
  close,
  style = '',
}: {
  title: string
  children: ReactNode
  close: () => void
  style?: string
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  return (
    <dialog
      ref={ref}
      aria-label={title}
      className={'desk-dialog ' + style}
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
    >
      <div className="sheet-title">
        <h2 className="truncate" title={title}>
          {title}
        </h2>
        <button className="square" aria-label="关闭" onClick={close}>
          <X size={17} />
        </button>
      </div>
      {children}
    </dialog>
  )
}
const photos =
  /^(JPG|JPEG|PNG|HEIC|HEIF|GIF|WEBP|TIFF|TIF|BMP|AVIF|ICO|PDF|PSD|SVG)$/
function Placeholder({ item }: { item: Asset }) {
  const Icon = item.offline
    ? CloudOff
    : photos.test(item.kind)
      ? Image
      : /^(MP4|MOV|M4V|WEBM|MKV)$/.test(item.kind)
        ? Film
        : /^(MP3|WAV|AAC|FLAC)$/.test(item.kind)
          ? FileAudio
          : /^(MD|TXT|DOCX?|PPTX?|CSV|JSON)$/.test(item.kind)
            ? FileText
            : File
  return (
    <span className="file-symbol">
      <Icon size={26} strokeWidth={1.5} />
      <small>{item.offline ? '离线' : item.kind}</small>
    </span>
  )
}
export function Thumbnail({ item }: { item: Asset }) {
  const image = useImage(
    !item.offline && photos.test(item.kind)
      ? item.id + '-' + item.modified + '-' + item.bytes
      : '',
    () => file(item.id, 'thumb'),
  )
  return (
    <span className={'thumb color-' + (item.kind.charCodeAt(0) % 5)}>
      {image ? <img alt="" src={image} /> : <Placeholder item={item} />}
      {item.projects.length > 1 && (
        <span className="shared">
          <Link2 size={11} />
          共用
        </span>
      )}
    </span>
  )
}
export function Gallery({
  items,
  show,
  selection,
  toggle,
  compact = false,
}: {
  items: Asset[]
  show: (id: string) => void
  selection?: Set<string>
  toggle?: (id: string) => void
  compact?: boolean
}) {
  return (
    <div className={'gallery' + (compact ? ' compact' : '')}>
      {items.map((item) => (
        <button
          key={item.id}
          className={'media-tile' + (selection?.has(item.id) ? ' picked' : '')}
          title={item.path}
          onClick={() => (toggle ? toggle(item.id) : show(item.id))}
        >
          <Thumbnail item={item} />
          {toggle && (
            <span className="pickbox">
              {selection?.has(item.id) && <Check size={12} />}
            </span>
          )}
          <b className="truncate">{item.name}</b>
          {!compact && (
            <small className="truncate">
              {item.kind} · {size(item.bytes)}
              {!item.projects.length ? ' · 未关联' : ''}
            </small>
          )}
        </button>
      ))}
    </div>
  )
}
const colors = [
  '#706be0',
  '#37afa9',
  '#f2a25f',
  '#de81a7',
  '#6d9ee6',
  '#8390ae',
]
const views: Record<By, string> = {
  location: '存放位置',
  project: '关联项目',
  kind: '文件类型',
}
function Distribution({
  view,
  by,
  choose,
  active,
}: {
  view: View
  by: By
  choose: (key: string | null) => void
  active: string | null
}) {
  const groups = view.groups
  let start = 0
  const total = groups.reduce((n, g) => n + g.count, 0)
  const stops = groups
    .map((g, i) => {
      const a = start
      start += (100 * g.count) / total
      return colors[i % colors.length] + ' ' + a + '% ' + start + '%'
    })
    .join(',')
  const label = (g: Group) => (by === 'location' ? leaf(g.name) : g.name)
  return (
    <div className="distribution">
      <button
        className="total-ring"
        style={{
          background: stops ? 'conic-gradient(' + stops + ')' : '#ebeefa',
        }}
        onClick={() => choose(null)}
        title="查看全部素材"
      >
        <span>
          <strong>{view.totals.count.toLocaleString()}</strong>
          <small>{size(view.totals.bytes)}</small>
        </span>
      </button>
      <div className="group-list grow">
        {groups.map((g, i) => (
          <button
            key={g.key}
            title={g.name}
            className={active === g.key ? 'chosen' : ''}
            onClick={() => choose(active === g.key ? null : g.key)}
          >
            <i style={{ background: colors[i % colors.length] }} />
            <span className="grow truncate">{label(g)}</span>
            {g.offline > 0 && <CloudOff size={13} />}
            <span>{g.count} 项</span>
            <small>{size(g.bytes)}</small>
            <ChevronRight size={13} />
          </button>
        ))}
        {!groups.length && <p className="hint">当前范围还没有素材</p>}
      </div>
    </div>
  )
}

type Shared = { projects: Project[]; tick: number; a: Actions }
export function Preview({
  changed,
  id,
  close,
  projects,
  tick,
  a,
}: { changed?: () => void; id: string; close: () => void } & Shared) {
  const [item, set] = useState<Asset>()
  const [preview, render] = useState('')
  const [error, warn] = useState('')
  const [status, say] = useState('')
  const [pending, busy] = useState(false)
  useEffect(() => {
    let live = true
    invoke<Asset>('media_item', { id })
      .then((asset) => {
        if (live) {
          set(asset)
          warn('')
        }
      })
      .catch((e) => {
        if (live) {
          warn(String(e))
          set(undefined)
        }
      })
    return () => {
      live = false
    }
  }, [id, tick])
  useEffect(() => {
    let live = true
    render('')
    if (item && !item.offline)
      file(id, 'preview')
        .then((result) => {
          if (live) render(result)
        })
        .catch((e) => {
          if (live) render('error:' + String(e))
        })
    return () => {
      live = false
    }
  }, [id, item?.modified, item?.offline, item?.bytes])
  async function link(project: string, link: boolean) {
    busy(true)
    try {
      await change({ type: 'link', ids: [id], project, link })
      changed?.()
      set(await invoke<Asset>('media_item', { id }))
      say(link ? '已关联，原件仍在原处' : '已解除关联，原件已保留')
    } catch (e) {
      say(String(e))
    } finally {
      busy(false)
    }
  }
  async function act(action: 'open' | 'reveal') {
    busy(true)
    try {
      say(await file(id, action))
    } catch (e) {
      say(String(e))
    } finally {
      busy(false)
    }
  }
  return (
    <Modal title={item?.name ?? '素材详情'} close={close} style="asset-preview">
      <div className="sheet-body">
        {error ||
          (!item ? (
            '正在读取素材…'
          ) : (
            <>
              <div className="preview-canvas">
                {item.offline ? (
                  <Placeholder item={item} />
                ) : preview.startsWith('data:image/png;') ||
                  preview.startsWith('data:image/svg+xml;base64,') ? (
                  <img src={preview} alt={item.name} />
                ) : preview.startsWith('text:') ? (
                  <pre>{preview.slice(5)}</pre>
                ) : preview ? (
                  <>
                    <Placeholder item={item} />
                    <small>{preview.slice(6)}</small>
                  </>
                ) : (
                  <LoaderCircle className="spin" />
                )}
              </div>
              <div className="file-data">
                <b>
                  {item.kind} · {size(item.bytes)}
                </b>
                <small>
                  {item.offline
                    ? '目录离线，重新连接后刷新'
                    : when(item.modified / 1000) + ' 修改'}
                </small>
              </div>
              <div className="file-path">{item.path}</div>
              <h2>关联项目</h2>
              <div className="relate">
                {projects.map((p) => (
                  <label key={p.id}>
                    <input
                      type="checkbox"
                      disabled={pending}
                      checked={item.projects.includes(p.id)}
                      onChange={(e) => link(p.id, e.target.checked)}
                    />
                    <span className="truncate">{p.name}</span>
                  </label>
                ))}
                {!projects.length && (
                  <button
                    className="link"
                    onClick={() => {
                      close()
                      a.edit({ tab: 'info' })
                    }}
                  >
                    新建项目
                  </button>
                )}
              </div>
              {item.projects.length > 0 && (
                <Usage
                  key={JSON.stringify([item.id, item.projects, tick])}
                  item={item}
                  projects={projects}
                />
              )}
            </>
          ))}
      </div>
      <div className="sheet-actions">
        <small className="grow" role="status">
          {status || '同一原件在全局只统计一次'}
        </small>
        <button
          disabled={!item || item.offline || pending}
          onClick={() => act('reveal')}
        >
          <FolderOpen size={14} />
          在访达中显示
        </button>
        <button
          className="primary"
          disabled={!item || item.offline || pending}
          onClick={() => act('open')}
        >
          打开
          <ArrowUpRight size={14} />
        </button>
      </div>
    </Modal>
  )
}

function Directories({ view, close }: { view: View; close: () => void }) {
  const [ask, set] = useState('')
  const [error, warn] = useState('')
  const [pending, busy] = useState(false)
  const [scanning, scan] = useState('')
  const [completed, finish] = useState('')
  async function run(action?: Change) {
    busy(true)
    scan(action?.type === 'scanSource' ? action.id : '')
    finish('')
    warn('')
    try {
      if (!action) {
        const choice = await api.choose('folder')
        if (!choice) return
        action = { type: 'add', path: choice.path }
      }
      await change(action)
      if (action.type === 'scanSource') finish(action.id)
      set('')
    } catch (e) {
      warn(String(e))
    } finally {
      busy(false)
      scan('')
    }
  }
  return (
    <Modal title="管理素材目录" close={close}>
      <div className="sheet-body">
        <p className="hint">
          递归收录所选目录的文件，跳过隐藏项、符号链接、应用包和常见构建目录。目录离线时保留索引。
        </p>
        {view.sources.map((s) => (
          <div key={s.id} className="source-row">
            <div className="row">
              <Icon
                icon={s.problem ? CloudOff : FolderOpen}
                tone={s.problem ? 'amber' : 'purple'}
              />
              <div className="grow">
                <b>{leaf(s.path)}</b>
                <small className="file-path">{s.path}</small>
                <small>
                  {s.count} 项 ·{' '}
                  {s.problem ||
                    (s.checked ? when(s.checked) + ' 检查' : '等待扫描')}
                </small>
              </div>
              <button
                className="link source-scan"
                aria-label={(s.problem ? '重试 ' : '刷新 ') + s.path}
                title="只检查这个目录，不影响自动扫描设置"
                disabled={view.busy || pending}
                onClick={() => run({ type: 'scanSource', id: s.id })}
              >
                {scanning === s.id ? (
                  <LoaderCircle className="spin" size={14} />
                ) : completed === s.id && !s.problem ? (
                  <Check size={14} />
                ) : (
                  <RefreshCw size={14} />
                )}
                {scanning === s.id ? '检查中' : s.problem ? '重试' : '刷新'}
              </button>
              <button
                className="square danger"
                aria-label={'移除 ' + s.path}
                disabled={view.busy || pending}
                onClick={() => set(s.id)}
              >
                <Trash2 size={15} />
              </button>
            </div>
            {ask === s.id && (
              <div className="confirm-row">
                <small className="grow">
                  移除该目录独有的索引和项目关联？磁盘文件会保留。
                </small>
                <button onClick={() => set('')}>取消</button>
                <button
                  className="destructive"
                  disabled={pending || view.busy}
                  onClick={() => run({ type: 'remove', id: s.id })}
                >
                  确认移除
                </button>
              </div>
            )}
          </div>
        ))}
        {error && (
          <p role="alert" className="danger">
            {error}
          </p>
        )}
      </div>
      <div className="sheet-actions">
        <small className="grow">
          {view.busy ? '正在扫描…' : '重叠目录中的原件只计一次'}
        </small>
        {view.busy ? (
          <button
            onClick={() =>
              change({ type: 'cancel' }).catch((e) => warn(String(e)))
            }
          >
            取消扫描
          </button>
        ) : (
          <button className="primary" disabled={pending} onClick={() => run()}>
            <FolderPlus size={15} />
            添加目录
          </button>
        )}
        <button onClick={close}>完成</button>
      </div>
    </Modal>
  )
}

type Props = Shared & {
  paused: boolean
  toggleScan: () => void
  scope: string | null
  setScope: (id: string | null) => void
  show: (id: string) => void
}
export function Library({
  paused,
  toggleScan,
  scope,
  setScope,
  projects,
  tick,
  a,
  show,
}: Props) {
  const [smart, filter] = useState<Smart>('all')
  const [by, setBy] = useState<By>('location')
  const [search, find] = useState('')
  const [group, select] = useState<string | null>(null)
  const [offset, move] = useState(0)
  const [manage, setManage] = useState(false)
  const [selection, pick] = useState<Set<string>>()
  const [destination, dest] = useState('')
  const { view, error } = useMedia(
    { smart, by, search, offset, group, project: scope },
    tick,
  )
  const [last, keep] = useState<View>()
  useEffect(() => {
    if (view) keep(view)
  }, [view])
  const data = view ?? last
  const current = view?.groups.find((g) => g.key === group)
  const [changing, setChanging] = useState(false)
  const choose = (id: string | null) => {
    select(id)
    move(0)
    pick(undefined)
  }
  useEffect(() => {
    if (view && offset > 0 && offset >= view.matches) move(0)
  }, [view, group, current, offset])
  async function run(changeSet: Change) {
    setChanging(true)
    try {
      await change(changeSet)
      if (changeSet.type === 'link') {
        pick(undefined)
        a.tell(changeSet.link ? '已关联所选素材' : '已解除关联，源文件已保留')
      }
    } catch (e) {
      a.tell(String(e))
    } finally {
      setChanging(false)
    }
  }
  function toggle(id: string) {
    const next = new Set(selection)
    if (next.has(id)) next.delete(id)
    else if (next.size < 500) next.add(id)
    else return a.tell('一次最多选择 500 项')
    pick(next)
  }
  if (!data) return <div className="hint">{error || '正在读取本机索引…'}</div>
  return (
    <>
      <div className="media-bar">
        <select
          className="scope-select"
          aria-label="素材范围"
          value={scope ?? ''}
          onChange={(e) => {
            setScope(e.target.value || null)
            if (smart === 'orphan') filter('all')
            choose(null)
            find('')
          }}
        >
          <option value="">全局素材</option>
          {projects.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
        <div className="grow" />
        <button
          className="link"
          onClick={toggleScan}
          title="仅暂停本次运行的自动扫描，当前扫描和手动刷新不受影响"
        >
          {paused ? '恢复并补扫' : '暂停自动扫描'}
        </button>
        <button
          className="link"
          disabled={changing && !data.busy}
          onClick={() => run({ type: data.busy ? 'cancel' : 'scan' })}
        >
          {data.busy ? (
            <LoaderCircle className="spin" size={14} />
          ) : (
            <RefreshCw size={14} />
          )}
          {data.busy ? '取消扫描' : '刷新'}
        </button>
        <button onClick={() => setManage(true)}>
          <FolderOpen size={15} />
          管理目录
        </button>
      </div>
      {error && <p className="danger">{error}</p>}
      {data.sources.some((s) => s.problem) && (
        <button className="offline-bar" onClick={() => setManage(true)}>
          <CircleAlert size={15} />
          有目录离线或无权访问，统计保留上次索引。检查目录
          <ChevronRight size={13} />
        </button>
      )}
      {!data.sources.length ? (
        <div className="library-empty card">
          <Icon icon={Layers} />
          <h2>把分散的素材放在一起查看</h2>
          <p>
            选择一个素材目录，按存放位置、关联项目或文件类型浏览。原件留在原处。
          </p>
          <button className="primary" onClick={() => setManage(true)}>
            <FolderPlus size={16} />
            添加素材目录
          </button>
        </div>
      ) : (
        <>
          <Views
            rules={{ smart, by, search, group, project: scope }}
            apply={(q) => {
              filter(q.smart)
              setBy(q.by)
              find(q.search)
              setScope(q.project)
              choose(q.group)
            }}
          />
          {group && view && !current && (
            <button className="link" onClick={() => choose(null)}>
              此分组暂无素材 · 清除分组
            </button>
          )}
          <Card
            title="素材分布"
            style="distribution-card"
            extra={
              <div className="segmented">
                {(Object.keys(views) as By[]).map((key) => (
                  <button
                    key={key}
                    aria-pressed={by === key}
                    onClick={() => {
                      setBy(key)
                      choose(null)
                    }}
                  >
                    {views[key]}
                  </button>
                ))}
              </div>
            }
          >
            <Distribution view={data} by={by} active={group} choose={choose} />
            {by === 'project' && (
              <small>共用素材分别计入关联项目，总计按原件去重。</small>
            )}
          </Card>
          <Card
            title={'最近素材' + (view ? ' · ' + view.matches : '')}
            style="all-assets"
            extra={
              <div className="inline">
                <label className="media-search">
                  <Search size={14} />
                  <input
                    type="search"
                    placeholder="搜索文件名或路径"
                    value={search}
                    onChange={(e) => {
                      find(e.target.value)
                      move(0)
                    }}
                  />
                </label>
                {projects.length > 0 && (
                  <button
                    className="link"
                    onClick={() => {
                      pick(selection ? undefined : new Set())
                      dest(scope ?? projects[0]?.id ?? '')
                    }}
                  >
                    {selection ? '退出选择' : '多选'}
                  </button>
                )}
              </div>
            }
          >
            {current && (
              <button className="filter-chip" onClick={() => choose(null)}>
                <span className="truncate">{current.name}</span>
                <X size={13} />
              </button>
            )}
            {selection && (
              <div className="bulk">
                <small>已选 {selection.size} 项</small>
                <button
                  className="link"
                  onClick={() => pick(new Set(data.items.map((v) => v.id)))}
                >
                  选择此页
                </button>
                <select
                  aria-label="关联到项目"
                  value={destination}
                  onChange={(e) => dest(e.target.value)}
                >
                  {projects.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
                </select>
                {[true, false].map((link) => (
                  <button
                    key={String(link)}
                    disabled={!selection.size || changing || !destination}
                    onClick={() =>
                      run({
                        type: 'link',
                        ids: [...selection],
                        project: destination,
                        link,
                      })
                    }
                  >
                    {link ? '关联' : '解除关联'}
                  </button>
                ))}
              </div>
            )}
            {view?.items.length ? (
              <Gallery
                items={view.items}
                show={show}
                selection={selection}
                toggle={selection ? toggle : undefined}
              />
            ) : (
              <div className="empty-gallery">
                {!view ? (
                  '正在查找…'
                ) : scope && !view.totals.count ? (
                  <button
                    className="link"
                    onClick={() => {
                      setScope(null)
                      choose(null)
                      find('')
                    }}
                  >
                    从全局素材挑选并关联
                    <ChevronRight size={14} />
                  </button>
                ) : search ? (
                  '没有匹配项，请调整搜索内容。'
                ) : (
                  '当前目录中没有可收录的文件。'
                )}
              </div>
            )}
            {view && view.matches > 48 && (
              <div className="pager">
                <button disabled={!offset} onClick={() => move(offset - 48)}>
                  <ChevronLeft size={14} />
                  上一页
                </button>
                <small>
                  {1 + offset / 48} / {Math.ceil(view.matches / 48)}
                </small>
                <button
                  disabled={offset + 48 >= view.matches}
                  onClick={() => move(offset + 48)}
                >
                  下一页
                  <ChevronRight size={14} />
                </button>
              </div>
            )}
          </Card>
        </>
      )}
      {manage && <Directories view={data} close={() => setManage(false)} />}
    </>
  )
}
