import { useEffect, useRef, useState, type ReactNode } from 'react'
import {
  Check,
  ChevronRight,
  FolderOpen,
  FolderPlus,
  Layers3,
  Link2,
  Pin,
  Plus,
  RotateCcw,
  Settings2,
  Trash2,
  X,
} from 'lucide-react'
import { Icon } from '../ui'
import {
  Application,
  pickTarget,
  ResourceList,
  TargetButtons,
  TargetRow,
  type Report,
} from './TargetEditor'
import {
  addResource,
  api,
  emptyConfig,
  leaf,
  nameOf,
  pickedTarget,
  root,
  titleOf,
  when,
  type Config,
  type EditorRequest,
  type EditTab,
  type Picked,
  type Plan,
  type Target,
} from './model'

type Props = {
  request: EditorRequest
  close: () => void
  saved: (id: string | null) => void
  onDrop: (fn: (picks: Picked[]) => void) => void
}
const scenePresets = [
  { label: '写作与自媒体', planName: '写作现场', placeholder: '例如：长篇书稿 / 公众号专栏' },
  { label: '职场项目', planName: '日常推进', placeholder: '例如：季度产品方案' },
  { label: '学习与论文', planName: '专注学习', placeholder: '例如：毕业论文 / 考研笔记' },
  { label: '生活筹备', planName: '事项整理', placeholder: '例如：家庭旅行 / 新房装修' },
  { label: '软件开发', planName: '日常开发', placeholder: '例如：我的开源应用' },
] as const

const tabs = [
  ['info', '项目', Settings2],
  ['method', '打开方式', RotateCcw],
  ['plans', '启动方案', Layers3],
  ['resources', '关联资源', Link2],
] as const

function withPicks(config: Config, picks: Picked[]) {
  let c = config
  if (!c.root) {
    const main = picks.find((p) => p.kind === 'folder')
    if (main) c = { ...c, root: main.path, name: c.name || main.name }
  }
  return picks.reduce((prev, p) => addResource(prev, pickedTarget(p)), c)
}

function Method({
  c,
  change,
  report,
  last,
  forget,
  setForget,
  goPlans,
}: {
  c: Config
  change: (c: Config) => void
  report: Report
  last?: { target: Target; at: number } | null
  forget: boolean
  setForget: (flag: boolean) => void
  goPlans: () => void
}) {
  const next = c.next
  function update(t: Target | null) {
    change({ ...c, next: t, mode: 'follow' })
  }
  return (
    <div className="form-stack">
      <div className="mode-switch">
        <button
          className={c.mode === 'follow' ? 'chosen' : ''}
          onClick={() => change({ ...c, mode: 'follow' })}
        >
          <RotateCcw size={16} />
          跟随上次使用
        </button>
        <button
          className={c.mode === 'fixed' ? 'chosen' : ''}
          onClick={() =>
            change({
              ...c,
              mode: 'fixed',
              pinned: c.pinned ?? c.plans[0]?.id ?? null,
            })
          }
        >
          <Pin size={16} />
          固定启动方案
        </button>
      </div>
      {c.mode === 'follow' ? (
        <>
          <div className="box">
            <div className="between">
              <b>下次打开</b>
              {next && (
                <button className="link" onClick={() => update(null)}>
                  取消指定
                </button>
              )}
            </div>
            <p className="hint">
              指定一次打开方式。成功后会记住这次选择，失败时保留原记录。
            </p>
            <div className="action-row">
              <button
                className={next?.kind !== 'project' ? 'selected' : ''}
                onClick={() => update({ ...root(), app: next?.app ?? null })}
              >
                项目主目录
              </button>
              <button
                className={next?.kind === 'project' ? 'selected' : ''}
                onClick={async () => {
                  const t = await pickTarget('project', report)
                  if (t) update({ ...t, app: next?.app ?? null })
                }}
              >
                <FolderOpen size={15} />
                {next?.kind === 'project' ? '更换工程' : '指定工程'}
              </button>
              <Application
                target={next ?? root()}
                config={c}
                onChange={update}
                required
                report={report}
              />
            </div>
            {next && (
              <div className="summary-line" title={next.path}>
                {next.app ? titleOf(next) : nameOf(next) + ' · 请选择应用'}
              </div>
            )}
          </div>
          <div className="box">
            <div className="between">
              <b>上次成功使用</b>
              {last && (
                <button className="link" onClick={() => setForget(!forget)}>
                  {forget ? '恢复记录' : '忘记此记录'}
                </button>
              )}
            </div>
            <p className="hint">
              {!forget && last
                ? titleOf(last.target) + ' · ' + when(last.at)
                : '暂无记录。未指定时在访达中打开主文件夹。'}
            </p>
          </div>
        </>
      ) : (
        <>
          <div className="between">
            <b>固定的方案</b>
            <button className="link" onClick={goPlans}>
              管理方案
              <ChevronRight size={14} />
            </button>
          </div>
          {!c.plans.length ? (
            <button className="empty-note" onClick={goPlans}>
              <Plus size={17} />
              新建第一套方案
            </button>
          ) : (
            c.plans.map((p) => (
              <button
                className={
                  'plan-option ' + (c.pinned === p.id ? 'selected' : '')
                }
                key={p.id}
                onClick={() => change({ ...c, pinned: p.id })}
              >
                <Icon icon={Layers3} />
                <div className="grow">
                  <b>{p.name}</b>
                  <small className="truncate">
                    {p.targets.map(titleOf).join('、')}
                  </small>
                </div>
                {c.pinned === p.id && <Check size={17} />}
              </button>
            ))
          )}
          <p className="hint">
            从三个入口继续时都会使用固定方案。临时用其他应用打开不会替换它。
          </p>
        </>
      )}
    </div>
  )
}

function Plans({
  c,
  change,
  report,
  selected,
  select,
}: {
  c: Config
  change: (c: Config) => void
  report: Report
  selected: string
  select: (id: string) => void
}) {
  const plan = c.plans.find((p) => p.id === selected) ?? c.plans[0]
  const end = useRef<HTMLDivElement>(null)
  const scroll = () =>
    requestAnimationFrame(() =>
      end.current?.scrollIntoView({ block: 'nearest' }),
    )
  function create() {
    let name = '日常工作',
      n = c.plans.length + 1
    if (c.plans.length) name = '方案 ' + n
    while (c.plans.some((p) => p.name === name)) name = '方案 ' + ++n
    const id = Array.from(crypto.getRandomValues(new Uint8Array(12)), (v) =>
      v.toString(16).padStart(2, '0'),
    ).join('')
    change({
      ...c,
      plans: [...c.plans, { id, name, targets: [root()] }],
      pinned: c.pinned ?? id,
      mode: c.plans.length ? c.mode : 'fixed',
    })
    select(id)
  }
  function update(part: Partial<Plan>) {
    change({
      ...c,
      plans: c.plans.map((p) => (p === plan ? { ...p, ...part } : p)),
    })
  }
  function add(t: Target) {
    const duplicate = plan.targets.some(
      (i) => i.path === t.path && i.kind === t.kind && i.app === t.app,
    )
    if (duplicate && t.kind !== 'root')
      return report('目标已存在，可以直接更换打开方式')
    update({ targets: [...plan.targets, t] })
    scroll()
  }
  function remove() {
    const plans = c.plans.filter((p) => p !== plan)
    const pinned = c.pinned === plan.id ? (plans[0]?.id ?? null) : c.pinned
    change({ ...c, plans, pinned, mode: !pinned ? 'follow' : c.mode })
    select(pinned ?? '')
  }
  if (!plan)
    return (
      <div className="empty-plan">
        <Icon icon={Layers3} />
        <h2>把常用的打开步骤存成方案</h2>
        <p>例如，在编辑器里打开工程，同时打开参考目录和任务页。</p>
        <button className="primary" onClick={create}>
          <Plus size={16} />
          新建方案
        </button>
      </div>
    )
  const fixed = c.pinned === plan.id && c.mode === 'fixed'
  return (
    <div className="form-stack tight">
      <div className="plan-tabs">
        {c.plans.map((p) => (
          <button
            key={p.id}
            onClick={() => select(p.id)}
            className={plan === p ? 'selected' : ''}
          >
            {c.pinned === p.id && c.mode === 'fixed' && <Pin size={13} />}
            <span className="truncate">{p.name || '未命名'}</span>
          </button>
        ))}
        <button className="link" onClick={create}>
          <Plus size={14} />
          新建方案
        </button>
      </div>
      <div className="inline">
        <input
          className="text-input"
          aria-label="方案名称"
          placeholder="方案名称"
          maxLength={40}
          value={plan.name}
          onChange={(e) => update({ name: e.target.value })}
        />
        <button
          className={fixed ? 'selected' : ''}
          onClick={() =>
            change({ ...c, mode: fixed ? 'follow' : 'fixed', pinned: plan.id })
          }
        >
          <Pin size={14} />
          {fixed ? '已固定' : '固定此方案'}
        </button>
        <button
          className="square danger"
          aria-label="删除此方案"
          title="删除此方案"
          onClick={remove}
        >
          <Trash2 size={16} />
        </button>
      </div>
      <div className="between">
        <b>添加启动目标</b>
        {c.resources.length > 0 && (
          <select
            aria-label="从关联资源添加"
            value=""
            onChange={(e) => {
              if (e.target.value !== '')
                add(c.resources[Number(e.target.value)].target)
            }}
          >
            <option value="" disabled>
              从关联资源添加
            </option>
            {c.resources.map((r, i) => (
              <option key={i} value={i}>
                {r.name}
              </option>
            ))}
          </select>
        )}
      </div>
      <TargetButtons
        types={['root', 'project', 'app', 'folder', 'file', 'web']}
        add={add}
        report={report}
      />
      <small>
        按下方顺序启动。需要指定终端时，给主目录或文件夹选择终端应用。
      </small>
      <div key={plan.id} className="target-list">
        {plan.targets.map((t, i) => (
          <TargetRow
            key={i}
            target={t}
            index={i}
            count={plan.targets.length}
            config={c}
            report={report}
            onChange={(next) =>
              update({
                targets: plan.targets.map((old, j) => (j === i ? next : old)),
              })
            }
            onRemove={() =>
              update({ targets: plan.targets.filter((_, j) => j !== i) })
            }
            onMove={(step) => {
              const items = plan.targets.slice()
              items.splice(i + step, 0, ...items.splice(i, 1))
              update({ targets: items })
            }}
          />
        ))}
      </div>
      <div ref={end} />
    </div>
  )
}

export function Editor({ request, close, saved, onDrop }: Props) {
  const { project: p } = request
  const original = p?.details.config ?? emptyConfig()
  const [c, set] = useState(() => withPicks(original, request.picks ?? []))
  const [tab, setTab] = useState<EditTab>(request.tab)
  const [selected, select] = useState(
    request.planId ?? original.pinned ?? original.plans[0]?.id ?? '',
  )
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [forget, setForget] = useState(false)
  const [ask, setAsk] = useState<'remove' | 'discard' | null>(null)
  const dialog = useRef<HTMLDialogElement>(null)
  const body = useRef<HTMLDivElement>(null)
  const dirty = forget || JSON.stringify(c) !== JSON.stringify(original)
  function change(next: Config) {
    set(next)
    setError('')
    setAsk(null)
  }
  function switchTab(t: EditTab) {
    setTab(t)
    setError('')
    setAsk(null)
  }
  useEffect(() => {
    const el = dialog.current!
    el.showModal()
    return () => el.close()
  }, [])
  useEffect(() => {
    body.current?.scrollTo(0, 0)
  }, [tab, selected])
  useEffect(() => {
    onDrop((items) => {
      if (!items.length || busy) return
      if (tab === 'plans' && c.plans.length) {
        const plan = c.plans.find((plan) => plan.id === selected) ?? c.plans[0]
        change({
          ...c,
          plans: c.plans.map((p) =>
            p === plan
              ? { ...p, targets: [...p.targets, ...items.map(pickedTarget)] }
              : p,
          ),
        })
      } else {
        const next = withPicks(c, items)
        change(next)
        if (next.resources.length !== c.resources.length) switchTab('resources')
        else if (next.root === c.root) setError('这个位置已添加')
      }
    })
  })
  async function chooseFolder() {
    try {
      const item = await api.choose('folder')
      if (item)
        change({
          ...c,
          root: item.path,
          name: !c.name || c.name === leaf(c.root) ? item.name : c.name,
        })
    } catch (e) {
      setError(String(e))
    }
  }
  function cancel() {
    if (busy) return
    if (ask) return setAsk(null)
    if (dirty) return setAsk('discard')
    close()
  }
  async function save() {
    if (busy) return
    if (!c.root || !c.name.trim()) {
      switchTab('info')
      return setError('请选择主文件夹并填写项目名')
    }
    if (c.next && !c.next.app) {
      switchTab('method')
      return setError('请为下次打开指定应用，或取消指定')
    }
    if (c.mode === 'fixed' && !c.pinned) {
      switchTab('plans')
      return setError('请先创建方案或改为跟随上次使用')
    }
    for (const plan of c.plans) {
      if (
        !plan.name.trim() ||
        !plan.targets.length ||
        plan.targets.some(
          (t) =>
            (t.kind === 'project' && !t.app) ||
            (t.kind === 'web' && !t.path.trim()),
        )
      ) {
        switchTab('plans')
        select(plan.id)
        return setError('请补全方案名称、工程应用和网址，并保留至少一个目标')
      }
    }
    if (c.resources.some((r) => !r.name.trim() || !r.target.path.trim())) {
      switchTab('resources')
      return setError('请填写资源名称和完整地址')
    }
    setBusy(true)
    try {
      saved(await api.save(p, c, forget))
    } catch (e) {
      setBusy(false)
      setError(String(e))
    }
  }
  async function remove() {
    if (!p || busy) return
    setBusy(true)
    try {
      await api.remove(p)
      saved(null)
    } catch (e) {
      setBusy(false)
      setAsk(null)
      setError(String(e))
    }
  }
  let content: ReactNode
  if (tab === 'info')
    content = (
      <div className="form-stack">
        {!p && (
          <div className="form-stack tight">
            快速场景参考
            <div className="buttons" style={{ flexWrap: 'wrap', gap: 6 }}>
              {scenePresets.map((preset) => (
                <button
                  key={preset.label}
                  type="button"
                  onClick={() => {
                    const nextPlans = c.plans.length
                      ? c.plans
                      : [{ id: crypto.randomUUID(), name: preset.planName, targets: [root()] }]
                    change({
                      ...c,
                      name: c.name.trim() ? c.name : preset.label,
                      plans: nextPlans,
                    })
                  }}
                >
                  {preset.label}
                </button>
              ))}
            </div>
            <small>选一个贴近你用途的场景，自动帮你建好起步方案，随时可改名或调整。</small>
          </div>
        )}
        <label className="form-stack tight">
          项目名称
          <input
            className="text-input"
            maxLength={80}
            placeholder="选择文件夹后自动填写"
            value={c.name}
            onChange={(e) => change({ ...c, name: e.target.value })}
          />
        </label>
        <div className="form-stack tight">
          主文件夹
          <button className="folder-picker" onClick={chooseFolder}>
            <Icon icon={c.root ? FolderOpen : FolderPlus} tone="blue" />
            <div className="grow">
              <b>{c.root ? leaf(c.root) : '选择或拖入主文件夹'}</b>
              <small title={c.root} className="truncate">
                {c.root ? c.root : '原文件保留在本机，不会移动或复制'}
              </small>
            </div>
            <span>{c.root ? '更换' : '选择'}</span>
          </button>
          {p && c.root !== original.root && (
            <small>
              保存后，主目录目标跟随新位置。上次成功记录将重置，已关联的其他路径保留。
            </small>
          )}
        </div>
        <div className="box field-links">
          <button onClick={() => switchTab('method')}>
            继续工作时打开
            <small className="truncate">
              {c.mode === 'fixed'
                ? '固定 · ' +
                  (c.plans.find((x) => x.id === c.pinned)?.name ?? '请选择')
                : c.next
                  ? titleOf(c.next)
                  : '跟随上次使用'}
            </small>
            <ChevronRight size={14} />
          </button>
          <button onClick={() => switchTab('plans')}>
            启动方案<small>{c.plans.length} 套</small>
            <ChevronRight size={14} />
          </button>
          <button onClick={() => switchTab('resources')}>
            关联资源<small>{c.resources.length} 项</small>
            <ChevronRight size={14} />
          </button>
        </div>
        {p && (
          <button className="link danger left" onClick={() => setAsk('remove')}>
            <Trash2 size={14} />
            从工作台移除项目
          </button>
        )}
      </div>
    )
  if (tab === 'method')
    content = (
      <Method
        c={c}
        change={change}
        last={p?.details.last}
        report={setError}
        forget={forget}
        setForget={setForget}
        goPlans={() => switchTab('plans')}
      />
    )
  if (tab === 'plans')
    content = (
      <Plans
        c={c}
        change={change}
        selected={selected}
        select={select}
        report={setError}
      />
    )
  if (tab === 'resources')
    content = <ResourceList config={c} change={change} report={setError} />
  return (
    <dialog
      ref={dialog}
      aria-labelledby="editor-title"
      onCancel={(e) => {
        e.preventDefault()
        cancel()
      }}
      onKeyDown={(e) => {
        if (e.metaKey && e.key === 's' && !ask) {
          e.preventDefault()
          void save()
        }
      }}
    >
      <div className="sheet">
        <div className="sheet-title">
          <h2 id="editor-title" className="truncate">
            {p ? '项目设置 · ' + p.name : '添加项目'}
          </h2>
          <button className="square" aria-label="关闭" onClick={cancel}>
            <X size={18} />
          </button>
        </div>
        <div className="editor-tabs">
          {tabs.map(([k, name, I]) => (
            <button
              key={k}
              className={tab === k ? 'active' : ''}
              onClick={() => switchTab(k)}
            >
              <I size={15} />
              {name}
            </button>
          ))}
        </div>
        <div className="sheet-body" ref={body}>
          {content}
        </div>
        {error && !ask && (
          <div className="inline-error" role="alert">
            {error}
          </div>
        )}
        <div className="sheet-actions">
          {ask ? (
            <>
              <span className="grow">
                {ask === 'remove'
                  ? '移除项目配置、启动、专注计时和自动记录？笔记会保留在全部项目的工作记忆中，磁盘文件不变。'
                  : '放弃未保存的更改？'}
              </span>
              <button onClick={() => setAsk(null)}>返回</button>
              <button
                disabled={busy}
                className="destructive"
                onClick={ask === 'remove' ? remove : close}
              >
                {ask === 'remove' ? '确认移除' : '放弃更改'}
              </button>
            </>
          ) : (
            <>
              <small className="grow">
                {c.mode === 'fixed' ? '继续时启动固定方案' : '跟随上次使用'} ·
                仅保存在本机
              </small>
              <button disabled={busy} onClick={cancel}>
                取消
              </button>
              <button className="primary" disabled={busy} onClick={save}>
                {busy ? '保存中…' : p ? '保存更改' : '创建项目'}
              </button>
            </>
          )}
        </div>
      </div>
    </dialog>
  )
}
