import { useState } from 'react'
import {
  ArrowUpRight,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  CircleAlert,
  CircleDashed,
  Command,
  Folder,
  FolderOpen,
  FolderPlus,
  Layers3,
  Link2,
  LoaderCircle,
  PanelTop,
  Pencil,
  Pin,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Settings2,
  SquareStack,
} from 'lucide-react'
import { Card, Icon, Logs, Row } from '../ui'
import {
  api,
  appName,
  description,
  icons,
  nameOf,
  origins,
  progress,
  root,
  titleOf,
  tones,
  when,
  type Actions,
  type Item,
  type Overview,
  type Project,
  type Run,
  type Snapshot,
  type Status,
  type Target,
} from './model'
import { pickTarget } from './TargetEditor'

const statusLabels: Record<Status, string> = {
  queued: '等待中',
  opening: '正在打开',
  opened: '已打开',
  reused: '已复用',
  unknown: '未确认',
  failed: '失败',
  cancelled: '已取消',
}

type ViewProps = { p: Project; a: Actions }
export function ProjectMark({ p }: { p: Project }) {
  return (
    <span
      className={'project-mark tone-' + (parseInt(p.id.slice(0, 2), 16) % 5)}
    >
      {Array.from(p.name)[0]?.toUpperCase()}
    </span>
  )
}

function ResumeButton({ p, a }: ViewProps) {
  const [opening, setOpening] = useState(false)
  async function temporary() {
    setOpening(true)
    try {
      const app = await pickTarget('app', a.tell)
      if (app)
        await a.launch(p, {
          type: 'temporary',
          target: { ...root(), app: app.path },
        })
    } finally {
      setOpening(false)
    }
  }
  return (
    <div className="hero-actions">
      <button
        className="primary"
        disabled={p.busy || opening}
        onClick={() => a.launch(p)}
      >
        {p.busy ? (
          <LoaderCircle size={15} className="spin" />
        ) : (
          <Play fill="currentColor" size={13} />
        )}
        {p.busy ? '正在启动' : '继续工作'}
      </button>
      <button
        className="glass"
        disabled={p.busy || opening}
        onClick={temporary}
        title="选择应用临时打开主文件夹，不会替换固定方案"
      >
        临时打开…
        <ChevronDown size={13} />
      </button>
      <span className="truncate" title={description(p)}>
        {description(p)}
      </span>
    </div>
  )
}

function Banner({ p, a, home = false }: ViewProps & { home?: boolean }) {
  const config = p.details.config
  return (
    <div className="banner project-banner">
      <div className="project-title">
        <ProjectMark p={p} />
        <div className="grow">
          <h1 className="truncate" title={p.name}>
            {p.name}
          </h1>
          <small className="truncate" title={config.root}>
            {config.root}
          </small>
        </div>
        {home ? (
          <button className="glass" onClick={() => a.switchTo(p)}>
            项目详情
            <ChevronRight size={13} />
          </button>
        ) : (
          <button
            className="glass"
            onClick={() => a.edit({ project: p, tab: 'info' })}
          >
            <Settings2 size={14} />
            项目设置
          </button>
        )}
      </div>
      <ResumeButton p={p} a={a} />
    </div>
  )
}

function ResultRow({
  p,
  a,
  run,
  item,
  index,
}: { run: Run; item: Item; index: number } & ViewProps) {
  const { target: t, status } = item
  const [expanded, setExpanded] = useState(false)
  const location = t.kind === 'root' ? p.details.config.root : t.path
  const successful = status === 'opened' || status === 'reused'
  const pending = status === 'opening' || status === 'queued'
  const S = successful ? CheckCircle2 : pending ? CircleDashed : CircleAlert
  const action = (type: 'retry' | 'manual' | 'confirm') =>
    a.launch(p, { type, run: run.id, index })
  return (
    <div className={'result-row ' + status}>
      <button
        className="result-toggle"
        aria-expanded={expanded}
        onClick={() => setExpanded(!expanded)}
      >
        <Icon icon={icons[t.kind]} tone={tones[t.kind]} />
        <div className="grow">
          <b className="truncate" title={titleOf(t)}>
            {titleOf(t)}
          </b>
          <small className="truncate" title={location}>
            {location}
          </small>
        </div>
        <span className="result-label">
          <S size={13} className={status === 'opening' ? 'spin' : ''} />
          {statusLabels[status]}
        </span>
        <ChevronDown className={expanded ? 'up' : ''} size={13} />
      </button>
      {expanded && (
        <div className="result-path">
          {location}
          {t.app && (
            <>
              <br />
              {t.app}
            </>
          )}
        </div>
      )}
      {(expanded || (!successful && !pending)) && item.message && (
        <p className="result-reason">{item.message}</p>
      )}
      {!p.busy && !successful && !pending && (
        <div className="result-actions">
          {status === 'unknown' ? (
            <>
              {item.canConfirm && (
                <button
                  className="link"
                  title="确认已看到这个目标，更新本次记录"
                  onClick={() => action('confirm')}
                >
                  <Check size={14} />
                  确认已打开
                </button>
              )}
              <button
                className="link"
                title="再次发出请求，可能新建窗口"
                onClick={() => action('manual')}
              >
                手动打开
                <ArrowUpRight size={13} />
              </button>
            </>
          ) : (
            <button className="link" onClick={() => action('retry')}>
              <RefreshCw size={13} />
              {status === 'cancelled' ? '启动此项' : '重试此项'}
            </button>
          )}
        </div>
      )}
    </div>
  )
}

function TargetPreview({ t }: { t: Target }) {
  return (
    <Row
      icon={icons[t.kind]}
      tone={tones[t.kind]}
      title={nameOf(t)}
      desc={t.kind === 'app' ? '启动应用' : appName(t)}
      extra={
        <span className="muted">
          <CircleDashed size={15} />
        </span>
      }
    />
  )
}
export function Results({ p, a }: ViewProps) {
  const { config: c, last, run } = p.details
  const targets =
    c.mode === 'fixed'
      ? c.plans.find((x) => x.id === c.pinned)?.targets
      : [c.next ?? last?.target ?? root()]
  if (!run)
    return (
      <Card
        title="准备打开"
        extra={
          <button
            className="link"
            onClick={() => a.edit({ project: p, tab: 'plans' })}
          >
            管理方案
            <ChevronRight size={14} />
          </button>
        }
      >
        {targets?.map((t, i) => (
          <TargetPreview key={i} t={t} />
        ))}
        {c.mode === 'follow' && !last && !c.next && (
          <p className="hint">
            默认使用访达。可以指定打开工程的软件，也可以创建一套工作环境。
          </p>
        )}
      </Card>
    )
  return (
    <Card
      title="启动结果"
      style="results"
      extra={
        p.busy ? (
          <button
            className="link danger"
            disabled={run.cancelRequested}
            onClick={() => a.launch(p, { type: 'cancel', run: run.id })}
          >
            {run.cancelRequested ? '正在取消' : '取消剩余项'}
          </button>
        ) : (
          <small>{when(run.started)}</small>
        )
      }
    >
      <div className="result-summary">
        <span className="truncate">
          {run.title} · {origins[run.source]}
        </span>
        {p.failed > 0 && !p.busy ? (
          <button
            className="link"
            title="跳转至首个未完成项"
            onClick={(e) => {
              const retry = e.currentTarget
                .closest('.results')
                ?.querySelector<HTMLButtonElement>(
                  '.failed .result-actions button, .cancelled .result-actions button',
                )
              retry?.focus({ preventScroll: true })
              retry?.scrollIntoView({ block: 'center' })
            }}
          >
            {progress(p)} <ChevronDown size={13} />
          </button>
        ) : (
          <span>{progress(p)}</span>
        )}
      </div>
      {run.items.map((item, index) => (
        <ResultRow
          key={run.id + ':' + index}
          item={item}
          index={index}
          p={p}
          a={a}
          run={run}
        />
      ))}
    </Card>
  )
}

function ModeSelector({ p, a }: ViewProps) {
  const { config: c, last } = p.details
  const plan = c.plans.find((plan) => plan.id === c.pinned) ?? c.plans[0]
  const follow = c.next ?? last?.target ?? root()
  return (
    <Card
      title="继续工作时打开"
      extra={
        <div className="inline spaced">
          <button
            className="link"
            onClick={() => a.edit({ project: p, tab: 'method' })}
          >
            {c.mode === 'fixed' ? '更换固定方案' : '指定下次'}
          </button>
          <button
            className="link"
            onClick={() => a.edit({ project: p, tab: 'plans' })}
          >
            管理方案
            <ChevronRight size={14} />
          </button>
        </div>
      }
    >
      <div className="modes">
        <button
          disabled={p.busy}
          aria-pressed={c.mode === 'follow'}
          className={'plan-option ' + (c.mode === 'follow' ? 'selected' : '')}
          onClick={() => {
            if (c.mode === 'follow') a.edit({ project: p, tab: 'method' })
            else void a.save(p, { ...c, mode: 'follow' })
          }}
        >
          <span className="radio" />
          <div className="grow">
            <b>跟随上次使用</b>
            <small className="truncate">
              {c.next ? '下次指定 · ' : ''}
              {titleOf(follow)}
            </small>
          </div>
          <RotateCcw size={17} />
        </button>
        <button
          disabled={p.busy}
          aria-pressed={c.mode === 'fixed'}
          className={'plan-option ' + (c.mode === 'fixed' ? 'selected' : '')}
          onClick={() => {
            if (!plan || c.mode === 'fixed')
              a.edit({ project: p, tab: 'plans' })
            else void a.save(p, { ...c, mode: 'fixed', pinned: plan.id })
          }}
        >
          <span className="radio" />
          <div className="grow">
            <b className="truncate">
              固定{plan ? ' · ' + plan.name : '启动方案'}
            </b>
            <small className="truncate">
              {plan
                ? plan.targets
                    .map((t) => (t.kind === 'app' ? nameOf(t) : appName(t)))
                    .join('、')
                : '添加应用、工程、目录和网页'}
            </small>
          </div>
          <Pin size={17} />
        </button>
      </div>
    </Card>
  )
}

function Resources({ p, a }: ViewProps) {
  const c = p.details.config
  return (
    <Card
      title="关联资源"
      extra={
        <button
          className="link"
          onClick={() => a.edit({ project: p, tab: 'resources' })}
        >
          <Plus size={15} />
          管理资源
        </button>
      }
    >
      <button
        className="resource-button"
        disabled={p.busy}
        title={c.root}
        onClick={() => a.launch(p, { type: 'reveal' })}
      >
        <Icon icon={Folder} tone="blue" />
        <div className="grow">
          <b>主文件夹</b>
          <small className="truncate">{c.root}</small>
        </div>
        <ArrowUpRight size={15} />
      </button>
      {c.resources.map(({ name, target: t }, i) => (
        <button
          key={i}
          className="resource-button"
          disabled={p.busy}
          title={t.path}
          onClick={() => a.launch(p, { type: 'resource', index: i })}
        >
          <Icon icon={icons[t.kind]} tone={tones[t.kind]} />
          <div className="grow">
            <b className="truncate">{name}</b>
            <small className="truncate">{t.path}</small>
          </div>
          <ArrowUpRight size={15} />
        </button>
      ))}
      {!c.resources.length && (
        <button
          className="empty-note"
          onClick={() => a.edit({ project: p, tab: 'resources' })}
        >
          <Link2 size={15} />
          关联其他目录、应用或网页
        </button>
      )}
    </Card>
  )
}

function SavedPlans({ p, a }: ViewProps) {
  const c = p.details.config
  return (
    <Card
      title="启动方案"
      extra={
        <button
          className="link"
          onClick={() => a.edit({ project: p, tab: 'plans' })}
        >
          管理方案
          <ChevronRight size={14} />
        </button>
      }
    >
      {c.plans.length ? (
        c.plans.map((plan) => (
          <div className="row" key={plan.id}>
            <Icon
              icon={plan.id === c.pinned && c.mode === 'fixed' ? Pin : Layers3}
            />
            <div className="grow">
              <b className="truncate">{plan.name}</b>
              <small
                className="truncate"
                title={plan.targets.map(titleOf).join('、')}
              >
                {plan.targets.map(titleOf).join('、')}
              </small>
            </div>
            <button
              className="square"
              aria-label={'编辑 ' + plan.name}
              onClick={() =>
                a.edit({ project: p, tab: 'plans', planId: plan.id })
              }
            >
              <Pencil size={14} />
            </button>
            <button
              className="link"
              disabled={p.busy}
              onClick={() => a.launch(p, { type: 'plan', id: plan.id })}
            >
              启动
            </button>
          </div>
        ))
      ) : (
        <button
          className="empty-note"
          onClick={() => a.edit({ project: p, tab: 'plans' })}
        >
          <Plus size={16} />
          新建一套启动方案
        </button>
      )}
    </Card>
  )
}

export function ProjectPage({ p, a }: ViewProps) {
  return (
    <>
      <Banner p={p} a={a} />
      <ModeSelector p={p} a={a} />
      <div className="columns align-start">
        <div className="stack">
          <Resources p={p} a={a} />
          <SavedPlans p={p} a={a} />
        </div>
        <div className="stack">
          <Results p={p} a={a} />
        </div>
      </div>
    </>
  )
}

export function Home({
  space,
  data,
  a,
  p,
}: {
  space: Overview<Project>
  data: Snapshot
  a: Actions
  p?: Project
}) {
  const [picking, setPicking] = useState(false)
  async function choose() {
    try {
      setPicking(true)
      const item = await api.choose('folder')
      if (item) a.edit({ tab: 'info', picks: [item] })
    } catch (e) {
      a.tell(String(e))
    } finally {
      setPicking(false)
    }
  }
  const sorted = space.projects
    .slice()
    .sort((a, b) => (b.at ?? 0) - (a.at ?? 0))
  const widget = data.windows.includes('project')
  const entry = (
    <Card
      title="快速入口"
      extra={
        <button className="link" onClick={() => a.navigate('windows')}>
          窗口与权限
          <ChevronRight size={14} />
        </button>
      }
    >
      <Row
        icon={Command}
        title="快捷面板"
        desc={data.shortcut ? 'Control + Option + K' : '全局快捷键未注册'}
        extra={
          <button className="link" onClick={() => a.show('quick')}>
            打开面板
            <ArrowUpRight size={14} />
          </button>
        }
      />
      <Row
        icon={PanelTop}
        tone="blue"
        title="项目浮窗"
        desc={p ? '跟随当前项目' : '添加项目后可从浮窗继续'}
        extra={
          <button className="link" onClick={() => a.show('project')}>
            {widget ? '显示浮窗' : '打开浮窗'}
            <ArrowUpRight size={14} />
          </button>
        }
      />
    </Card>
  )
  const logs = (
    <Card
      title="最近活动"
      extra={
        <button className="link" onClick={() => a.navigate('logs')}>
          全部记录
          <ChevronRight size={14} />
        </button>
      }
    >
      <Logs data={data} compact />
    </Card>
  )
  if (!p)
    return (
      <>
        <div className="banner welcome">
          <div className="project-title">
            <div>
              <h1>从一个文件夹开始</h1>
              <small>选择或拖入主文件夹，保存这个项目的工作环境。</small>
            </div>
          </div>
          <div className="hero-actions">
            <button className="primary" disabled={picking} onClick={choose}>
              <FolderPlus size={16} />
              选择主文件夹
            </button>
            <span>也可以直接拖入窗口</span>
          </div>
        </div>
        <div className="columns">
          <Card title="设置工作环境">
            <Row
              icon={FolderOpen}
              title="关联分散的资源"
              desc="文件、目录和网页都能放在同一项目下。"
              tone="blue"
              extra={null}
            />
            <Row
              icon={Layers3}
              title="保存多套启动方案"
              desc="为开发、设计或调试分别搭配应用和工程。"
              extra={null}
            />
            <Row
              icon={RotateCcw}
              title="从上次的进度继续"
              desc="按项目记住成功打开工程的软件。"
              tone="mint"
              extra={null}
            />
          </Card>
          <div className="stack">
            {entry}
            <button className="tip" onClick={() => a.edit({ tab: 'info' })}>
              <SquareStack size={19} />
              <div className="grow">
                <b>先配置，再启动</b>
                <small>可以在创建项目时一并设置方案</small>
              </div>
              <ChevronRight size={14} />
            </button>
          </div>
        </div>
        {logs}
      </>
    )
  return (
    <>
      <Banner p={p} a={a} home />
      <div className="columns align-start">
        <div className="stack">
          <Card
            title="最近项目"
            extra={
              <button className="link" onClick={() => a.edit({ tab: 'info' })}>
                <Plus size={14} />
                添加项目
              </button>
            }
          >
            {sorted.slice(0, 5).map((item) => (
              <div className="recent-project" key={item.id}>
                <button
                  className="resource-button"
                  title={item.details.config.root}
                  onClick={() => a.switchTo(item)}
                >
                  <ProjectMark p={item} />
                  <div className="grow">
                    <b className="truncate">{item.name}</b>
                    <small className="truncate">{description(item)}</small>
                  </div>
                </button>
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
          </Card>
          {entry}
        </div>
        <div className="stack">
          <Results p={p} a={a} />
          <SavedPlans p={p} a={a} />
        </div>
      </div>
      {logs}
    </>
  )
}
