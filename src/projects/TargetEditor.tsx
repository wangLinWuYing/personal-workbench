import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  Plus,
  Trash2,
  X,
} from 'lucide-react'
import { useState } from 'react'
import { Icon } from '../ui'
import {
  api,
  appName,
  icons,
  kindNames,
  leaf,
  nameOf,
  pickedTarget,
  root,
  tones,
  type Config,
  type Kind,
  type Target,
} from './model'

export type Report = (message: string) => void

export async function pickTarget(
  kind: Kind,
  report: Report,
): Promise<Target | null> {
  try {
    if (kind === 'root') return root()
    if (kind === 'web') return { kind: 'web', path: '', app: null }
    const p = await api.choose(kind)
    if (!p) return null
    return kind === 'project'
      ? { kind, path: p.path, app: null }
      : pickedTarget(p)
  } catch (e) {
    report(String(e))
    return null
  }
}

export function Application({
  target,
  config,
  onChange,
  report,
  required = false,
}: {
  target: Target
  config: Config
  onChange: (t: Target) => void
  report: Report
  required?: boolean
}) {
  const known = new Set<string>()
  for (const t of [
    ...config.resources.map((r) => r.target),
    ...config.plans.flatMap((p) => p.targets),
    config.next,
    target,
  ]) {
    if (t?.kind === 'app') known.add(t.path)
    if (t?.app) known.add(t.app)
  }
  async function choose() {
    const app = await pickTarget('app', report)
    if (app) onChange({ ...target, app: app.path })
  }
  return (
    <div className="app-choice">
      {known.size > 0 && (
        <select
          aria-label="打开应用"
          value={target.app ?? ''}
          onChange={(e) => onChange({ ...target, app: e.target.value || null })}
        >
          <option value="" disabled={required}>
            {required ? '请选择应用' : appName({ ...target, app: null })}
          </option>
          {[...known].map((app) => (
            <option key={app} value={app} title={app}>
              {leaf(app)}
            </option>
          ))}
        </select>
      )}
      <button onClick={choose} title={target.app || undefined}>
        {target.app ? '更换应用' : required ? '选择应用' : '指定应用'}
      </button>
    </div>
  )
}

export function TargetRow({
  target: t,
  index,
  count,
  config,
  onChange,
  onRemove,
  onMove,
  report,
}: {
  target: Target
  index: number
  count: number
  config: Config
  onChange: (t: Target) => void
  onRemove: () => void
  onMove: (step: number) => void
  report: Report
}) {
  async function changePath() {
    const picked = await pickTarget(t.kind, report)
    if (picked) onChange({ ...picked, app: t.app })
  }
  return (
    <div className="target-edit">
      <div className="target-head">
        <Icon icon={icons[t.kind]} tone={tones[t.kind]} />
        <div className="grow">
          <b className="truncate">{t.kind === 'web' ? '网页' : nameOf(t)}</b>
          <small className="truncate" title={t.path}>
            {t.kind === 'root'
              ? '跟随项目主目录'
              : t.kind === 'web'
                ? appName(t)
                : t.path}
          </small>
        </div>
        <div className="inline">
          <button
            className="square"
            aria-label={'上移目标 ' + (index + 1)}
            title="上移"
            disabled={!index}
            onClick={() => onMove(-1)}
          >
            <ArrowUp size={14} />
          </button>
          <button
            className="square"
            aria-label={'下移目标 ' + (index + 1)}
            title="下移"
            disabled={index === count - 1}
            onClick={() => onMove(1)}
          >
            <ArrowDown size={14} />
          </button>
          <button
            className="square danger"
            aria-label={'移除目标 ' + (index + 1)}
            title="移除"
            onClick={onRemove}
          >
            <Trash2 size={14} />
          </button>
        </div>
      </div>
      {t.kind === 'web' && (
        <input
          className="text-input"
          aria-label={'网页地址 ' + (index + 1)}
          type="url"
          autoFocus
          spellCheck={false}
          placeholder="https://…"
          value={t.path}
          onChange={(e) => onChange({ ...t, path: e.target.value })}
        />
      )}
      <div className="target-foot">
        {t.kind !== 'app' ? (
          <Application
            target={t}
            config={config}
            required={t.kind === 'project'}
            onChange={onChange}
            report={report}
          />
        ) : (
          <small>只启动应用</small>
        )}
        {!['web', 'root'].includes(t.kind) && (
          <button className="link" onClick={changePath}>
            更换{kindNames[t.kind]}
          </button>
        )}
      </div>
    </div>
  )
}

export function TargetButtons({
  types,
  add,
  report,
}: {
  types: Kind[]
  add: (t: Target) => void
  report: Report
}) {
  return (
    <div className="target-buttons">
      {types.map((kind) => {
        const I = icons[kind]
        return (
          <button
            key={kind}
            onClick={async () => {
              const t = await pickTarget(kind, report)
              if (t) add(t)
            }}
          >
            <I size={14} />
            {kindNames[kind]}
          </button>
        )
      })}
    </div>
  )
}

export function ResourceList({
  config: c,
  change,
  report,
}: {
  config: Config
  change: (c: Config) => void
  report: Report
}) {
  const [edit, setEdit] = useState<number | null>(null)
  function remove(index: number) {
    change({ ...c, resources: c.resources.filter((_, i) => i !== index) })
    setEdit(null)
  }
  return (
    <>
      <div className="section-title">添加关联资源</div>
      <TargetButtons
        types={['folder', 'file', 'web', 'app']}
        report={report}
        add={(t) => {
          if (
            t.path &&
            (c.root === t.path ||
              c.resources.some((r) => r.target.path === t.path))
          )
            return report('该位置已经关联')
          change({
            ...c,
            resources: [
              { name: t.kind === 'web' ? '网页' : nameOf(t), target: t },
              ...c.resources,
            ],
          })
          setEdit(0)
        }}
      />
      <p className="hint">
        也可以直接拖入文件、目录或应用。解除关联不会删除原件。
      </p>
      <div className="resource-list">
        {c.resources.map((r, i) => {
          const t = r.target
          function update(target: Target, name = r.name) {
            change({
              ...c,
              resources: c.resources.map((item, j) =>
                j === i ? { name, target } : item,
              ),
            })
          }
          return (
            <div key={i} className="resource-edit">
              <div className="target-head">
                <Icon icon={icons[t.kind]} tone={tones[t.kind]} />
                <div className="grow">
                  <b className="truncate">{r.name || kindNames[t.kind]}</b>
                  <small title={t.path} className="truncate">
                    {t.path}
                  </small>
                </div>
                <button
                  className="link"
                  onClick={() => setEdit(edit === i ? null : i)}
                >
                  {edit === i ? (
                    <>
                      <Check size={14} />
                      收起
                    </>
                  ) : (
                    <>
                      编辑
                      <ChevronDown size={14} />
                    </>
                  )}
                </button>
                <button
                  className="square danger"
                  aria-label={'解除关联 ' + r.name}
                  title="解除关联"
                  onClick={() => remove(i)}
                >
                  <X size={15} />
                </button>
              </div>
              {edit === i && (
                <div className="form-stack tight">
                  {t.kind === 'web' && (
                    <input
                      className="text-input"
                      autoFocus
                      placeholder="https://…"
                      type="url"
                      spellCheck={false}
                      aria-label="资源网址"
                      value={t.path}
                      onChange={(e) => {
                        const next = { ...t, path: e.target.value }
                        update(
                          next,
                          (r.name === '网页' || r.name === nameOf(t)) &&
                            e.target.value
                            ? nameOf(next)
                            : r.name,
                        )
                      }}
                    />
                  )}
                  <label className="inline">
                    名称
                    <input
                      className="text-input"
                      maxLength={128}
                      value={r.name}
                      onChange={(e) => update(t, e.target.value)}
                    />
                  </label>
                  <div className="target-foot">
                    {t.kind !== 'app' && (
                      <Application
                        target={t}
                        config={c}
                        onChange={(next) => update(next)}
                        report={report}
                      />
                    )}
                    {t.kind !== 'web' && (
                      <button
                        className="link"
                        onClick={async () => {
                          const next = await pickTarget(t.kind, report)
                          if (next)
                            update(
                              { ...next, app: t.app },
                              r.name === nameOf(t) ? nameOf(next) : r.name,
                            )
                        }}
                      >
                        更换位置
                      </button>
                    )}
                  </div>
                </div>
              )}
            </div>
          )
        })}
      </div>
      {!c.resources.length && (
        <div className="empty-note">
          <Plus size={17} />
          把分散的参考资料收在这里，文件留在原处。
        </div>
      )}
    </>
  )
}
