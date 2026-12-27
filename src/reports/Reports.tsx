import { useEffect, useRef, useState } from 'react'
import {
  ArrowRight,
  ChevronLeft,
  Download,
  FileText,
  History,
  LockKeyhole,
  ShieldCheck,
  Trash2,
} from 'lucide-react'
import { Card } from '../ui'
import { when, type Actions, type Project } from '../projects/model'
import { ProjectMark } from '../projects/ProjectPage'
import { GrantDialog } from './GrantDialog'
import { Facts, Review } from './Review'
import {
  send,
  label,
  presets,
  preset,
  periodOf,
  providers,
  span,
  type Fact,
  type RecordPart,
  type Report,
  type Catalog,
  type Period,
} from './model'

function Evidence({ part, id }: { part: RecordPart; id: string }) {
  const [list, set] = useState<(Fact | null)[]>(),
    [error, warn] = useState('')
  const changed = part.refs.filter((x) => x.status !== '可追溯')
  return (
    <>
      {changed.length > 0 && (
        <small className="rp-warning">
          {Array.from(new Set(changed.map((x) => x.status))).join('、')} ·
          已保留原文
        </small>
      )}
      {part.refs.length > 0 && (
        <details
          onToggle={(e) => {
            if (e.currentTarget.open && !list)
              void send<(Fact | null)[]>('evidence', {
                id,
                project: part.project,
              })
                .then(set)
                .catch((e) => warn(String(e)))
          }}
        >
          <summary>查看 {part.refs.length} 条原始依据</summary>
          {list ? <Facts list={list} /> : <small>{error || '正在读取…'}</small>}
        </details>
      )}
      {part.supplemental && <small>包含本次补充的临时资料，原件未保存。</small>}
    </>
  )
}
type Plan = { period: Period; ids: string[]; report?: string }
export function Reports({
  projects,
  a,
  scope,
}: {
  projects: Project[]
  a: Actions
  scope: string | null
}) {
  const [catalog, set] = useState<Catalog>({ grants: [], reports: [] })
  const [form, change] = useState(() => preset('周报'))
  const [chosen, choose] = useState(scope ? [scope] : projects.map((p) => p.id))
  const [editing, edit] = useState('')
  const [plan, preview] = useState<Plan>()
  const [view, show] = useState<Report>()
  const [confirm, ask] = useState(false)
  const [error, warn] = useState('')
  const counter = useRef(0)
  const top = useRef<HTMLDivElement>(null)
  const selected = projects.filter((x) => chosen.includes(x.id))
  const period = periodOf(form)
  const current = projects.find((x) => x.id === editing)
  const grant = (id: string) => catalog.grants.find((g) => g.project === id)
  async function refresh() {
    set(await send<Catalog>('catalog'))
  }
  useEffect(() => {
    void refresh().catch((e) => warn(String(e)))
  }, [projects])
  async function read(id?: string) {
    const token = ++counter.current
    ask(false)
    warn('')
    try {
      const next = id ? await send<Report>('read', { id }) : undefined
      if (token !== counter.current) return
      show(next)
      top.current?.scrollIntoView({ block: 'start' })
      await refresh()
    } catch (e) {
      warn(String(e))
    }
  }
  async function remove(id: string) {
    try {
      await send('delete', { id })
      await read()
      a.tell('报告已删除，工作记录不变')
    } catch (e) {
      warn(String(e))
    }
  }
  function configure(id: string) {
    edit(id)
    warn('')
  }
  return (
    <>
      <div ref={top} className="rp-row rp-nav">
        {view ? (
          <button onClick={() => read()}>
            <ChevronLeft size={15} />
            新建报告
          </button>
        ) : (
          <div className="segmented">
            {presets.map((kind) => (
              <button
                key={kind}
                aria-pressed={kind === form.kind}
                onClick={() => change(preset(kind))}
              >
                {kind}
              </button>
            ))}
          </div>
        )}
        <span className="grow" />
        {view ? (
          <>
            <button
              className="square danger"
              aria-label="删除报告"
              onClick={() => ask(true)}
            >
              <Trash2 size={15} />
            </button>
            <button
              className="primary"
              onClick={() =>
                void send<boolean>('export', { id: view.id })
                  .then((ok) => {
                    if (ok) a.tell('已导出 Markdown')
                  })
                  .catch((e) => warn(String(e)))
              }
            >
              <Download size={15} />
              导出 Markdown
            </button>
          </>
        ) : (
          <small>
            <LockKeyhole size={13} />
            本机合并
          </small>
        )}
      </div>
      {error && <div className="inline-error">{error}</div>}
      <div className="rp-grid">
        {view ? (
          <Card
            title={view.period.kind}
            style="rp-main"
            extra={<small>{span(view.period)}</small>}
          >
            {confirm && (
              <div className="rp-row rp-help">
                <span className="grow">永久删除这份报告？</span>
                <button onClick={() => ask(false)}>取消</button>
                <button className="destructive" onClick={() => remove(view.id)}>
                  确认删除
                </button>
              </div>
            )}
            <p className="rp-help">
              生成于 {when(view.created)} ·{' '}
              {view.parts.filter((x) => x.body).length} / {view.parts.length}{' '}
              个项目已完成。请核对依据后再分享。
            </p>
            {view.parts.map((part) => {
              const exists = projects.some((x) => x.id === part.project)
              return (
                <section key={view.id + part.project} className="rp-section">
                  <div className="rp-row">
                    <h2 className="grow truncate">{part.name}</h2>
                    <small>
                      {part.service
                        ? providers[part.service] + ' ' + part.model
                        : '待补充'}
                    </small>
                  </div>
                  {part.body ? (
                    <>
                      <div className="rp-prose">{part.body}</div>
                      <Evidence part={part} id={view.id} />
                    </>
                  ) : (
                    <>
                      <p className="rp-warning">
                        {exists ? part.issue : '项目已移除，无法补充'}
                      </p>
                      {exists && (
                        <div className="rp-row">
                          <button onClick={() => configure(part.project)}>
                            项目授权
                          </button>
                          {grant(part.project) && (
                            <button
                              className="primary"
                              onClick={() =>
                                preview({
                                  period: view.period,
                                  ids: [part.project],
                                  report: view.id,
                                })
                              }
                            >
                              单独补充
                            </button>
                          )}
                        </div>
                      )}
                    </>
                  )}
                </section>
              )
            })}
          </Card>
        ) : (
          <Card
            title="生成范围"
            style="rp-main"
            extra={<small>按记录发现日期</small>}
          >
            <div className="rp-row rp-dates">
              <input
                type="date"
                aria-label="起始日期"
                value={form.start}
                min="1970-01-01"
                max={form.end}
                onChange={(e) => change({ ...form, start: e.target.value })}
              />
              <small>至</small>
              <input
                type="date"
                aria-label="结束日期"
                value={form.end}
                min={form.start}
                onChange={(e) => change({ ...form, end: e.target.value })}
              />
            </div>
            <div className="rp-row rp-heading">
              <h2 className="grow">项目与授权</h2>
              <button
                className="link"
                onClick={() =>
                  choose(
                    selected.length === projects.length
                      ? []
                      : projects.map((x) => x.id),
                  )
                }
              >
                {selected.length === projects.length ? '取消全选' : '全选'}
              </button>
            </div>
            {projects.map((p) => {
              const g = grant(p.id)
              return (
                <div key={p.id} className="rp-row rp-project">
                  <label className="rp-row grow">
                    <input
                      type="checkbox"
                      checked={chosen.includes(p.id)}
                      onChange={(e) =>
                        choose(
                          e.target.checked
                            ? [...chosen, p.id]
                            : chosen.filter((id) => id !== p.id),
                        )
                      }
                    />
                    <ProjectMark p={p} />
                    <span className="grow">
                      <b className="truncate">{p.name}</b>
                      <small className="truncate">
                        {g
                          ? label(g) + ' · ' + g.fields.length + ' 类资料'
                          : '未授权 · 保留待补充'}
                      </small>
                    </span>
                  </label>
                  <button
                    className={g ? 'link' : ''}
                    onClick={() => configure(p.id)}
                  >
                    {g ? '管理授权' : '设置授权'}
                  </button>
                </div>
              )
            })}
            {!projects.length && (
              <button
                className="empty-note"
                onClick={() => a.edit({ tab: 'info' })}
              >
                添加第一个项目
              </button>
            )}
            <div className="rp-row rp-submit">
              <small className="grow">已选 {selected.length} 个项目</small>
              <button
                className="primary"
                disabled={
                  !selected.length ||
                  !(period.from < period.until) ||
                  !selected.some((p) => grant(p.id))
                }
                onClick={() =>
                  preview({ period, ids: selected.map((p) => p.id) })
                }
              >
                预览并生成
                <ArrowRight size={15} />
              </button>
            </div>
            <div className="rp-help">
              <b>
                <ShieldCheck size={15} />
                按项目分别处理
              </b>
              <p>
                首次使用先设置授权。可选择离线摘录，或关闭「仅允许本机处理」后接入
                DeepSeek。确认预览前不会发送资料。
              </p>
            </div>
          </Card>
        )}
        <div className="rp-stack">
          <Card
            title="历史报告"
            extra={<History size={16} />}
            style="rp-history"
          >
            {!catalog.reports.length && (
              <div className="rp-empty">
                <FileText size={26} />
                生成的报告会长期保存在本机
              </div>
            )}
            {catalog.reports.map((r) => (
              <button
                className="rp-past"
                key={r.id}
                aria-pressed={view?.id === r.id}
                onClick={() => read(r.id)}
              >
                <span className="rp-row">
                  <b className="grow">{r.title.split(' · ')[0]}</b>
                  <small className={r.pending ? 'rp-warning' : 'rp-good'}>
                    {r.pending ? r.pending + ' 待补充' : '已完成'}
                  </small>
                </span>
                <small>{r.title.split(' · ')[1]}</small>
                <small>
                  {r.count} 个项目 · {when(r.created)}
                </small>
              </button>
            ))}
          </Card>
          <Card title="接入状态" style="rp-connections">
            <p className="rp-row">
              <b className="grow">本机摘录</b>
              <small className="rp-good">离线可用</small>
            </p>
            <p className="rp-row">
              <b className="grow">DeepSeek</b>
              <small>需 API 密钥</small>
            </p>
            <p className="rp-row">
              <b className="grow">Codex CLI</b>
              <small title="工具与上下文隔离尚未验证">暂停接入</small>
            </p>
            <small>
              在项目授权中管理连接。各项目独立生成，失败时不会切换服务。
            </small>
          </Card>
        </div>
      </div>
      {current && (
        <GrantDialog
          name={current.name}
          project={current.id}
          current={grant(current.id)}
          close={() => edit('')}
          refresh={refresh}
        />
      )}
      {plan && (
        <Review
          period={plan.period}
          targets={plan.ids.map((id) => ({
            id,
            name: projects.find((p) => p.id === id)?.name ?? '原项目',
            grant: grant(id),
          }))}
          report={plan.report}
          close={() => preview(undefined)}
          finish={(id) => {
            preview(undefined)
            void read(id)
          }}
        />
      )}
    </>
  )
}
