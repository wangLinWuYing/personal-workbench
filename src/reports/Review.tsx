import { useEffect, useRef, useState } from 'react'
import { Modal } from '../desk/Assets'
import { when } from '../projects/model'
import {
  send,
  fields,
  sensitive,
  span,
  label,
  type Grant,
  type Period,
  type Fact,
  type Input,
  type Selection,
} from './model'

export function Facts({ list }: { list: (Fact | null)[] }) {
  return (
    <div className="rp-facts">
      {list.map((x, i) => (
        <div key={i}>
          <small>
            [{i + 1}]{' '}
            {x
              ? fields[x.kind] +
                ' · ' +
                x.title +
                (x.done ? ' · 已完成' : '') +
                (x.observed ? ' · 发现于 ' + when(x.observed) : '') +
                (x.occurred && x.occurred !== x.observed
                  ? ' · 发生于 ' + when(x.occurred)
                  : '')
              : '原版本不可用'}
          </small>
          {x && <p>{x.detail}</p>}
        </div>
      ))}
    </div>
  )
}
type Target = { id: string; name: string; grant?: Grant }
type Item = { key: string; selection: Selection; input?: Input; issue?: string }
function Preview({
  target,
  period,
  update,
  locked,
}: {
  target: Target
  period: Period
  update: (x: Item) => void
  locked: boolean
}) {
  const [extras, set] = useState<Record<string, string>>({})
  const [data, show] = useState<Item>()
  const [fileError, warn] = useState('')
  const { id: project, name, grant } = target
  const key = JSON.stringify(extras)
  const current = data?.key === key ? data : undefined
  function change(kind: string, body: string) {
    update({ key, selection: { project, extras: [] } })
    set((prev) => ({ ...prev, [kind]: body }))
  }
  useEffect(() => {
    let alive = true
    const selection = {
      project,
      extras: Object.entries(extras)
        .filter(([, body]) => body.trim())
        .map(([kind, body]) => ({ kind, body })),
    }
    function done(x: Item) {
      if (alive) {
        show(x)
        update(x)
      }
    }
    const timer = setTimeout(
      () =>
        void send<Input>('preview', { selection, period })
          .then((input) => done({ selection, key, input }))
          .catch((e) => done({ selection, key, issue: String(e) })),
      160,
    )
    return () => {
      alive = false
      clearTimeout(timer)
    }
  }, [key, project, period])
  const extra = grant?.fields.filter((x) => sensitive.includes(x)) ?? []
  return (
    <section className="rp-box">
      <div className="rp-row">
        <b className="grow truncate">{name}</b>
        <small>{grant ? label(grant) : '未授权'}</small>
      </div>
      {extra.length > 0 && (
        <details>
          <summary>本次补充敏感资料 · 可选</summary>
          {extra.map((kind) => (
            <label className="rp-extra" key={kind}>
              {fields[kind]}
              {kind === 'image' ? (
                <>
                  <input
                    type="file"
                    disabled={locked}
                    accept="image/png,image/jpeg"
                    onChange={(e) => {
                      const file = e.target.files?.[0]
                      change(kind, '')
                      warn('')
                      if (!file) return
                      if (
                        !['image/png', 'image/jpeg'].includes(file.type) ||
                        file.size > 2 * 1024 * 1024
                      ) {
                        warn('请选择 2 MB 以内的 PNG 或 JPEG')
                        return
                      }
                      const reader = new FileReader()
                      const el = e.currentTarget
                      reader.onload = () => {
                        if (el.files?.[0] === file)
                          change(kind, String(reader.result).split(',')[1])
                      }
                      reader.readAsDataURL(file)
                    }}
                  />
                  {extras.image && (
                    <img
                      alt="本次图片"
                      src={
                        'data:image/' +
                        (extras.image.startsWith('/9j/') ? 'jpeg' : 'png') +
                        ';base64,' +
                        extras.image
                      }
                    />
                  )}
                  {fileError && <small>{fileError}</small>}
                </>
              ) : (
                <textarea
                  disabled={locked}
                  maxLength={3000}
                  className="rp-input"
                  placeholder="粘贴本项目的片段，最多 3000 字"
                  value={extras[kind] ?? ''}
                  onChange={(e) => change(kind, e.target.value)}
                />
              )}
            </label>
          ))}
        </details>
      )}
      {current?.input ? (
        <details>
          <summary>
            查看 {current.input.facts.length} 项输入
            {current.input.service === 'deepseek'
              ? ' · 将发往 DeepSeek'
              : ' · 本机处理'}
          </summary>
          <Facts list={current.input.facts} />
        </details>
      ) : (
        <small className="rp-warning">
          {current?.issue ?? '正在检查授权…'}
        </small>
      )}
      {current?.input &&
        current.input.total >
          current.input.facts.length - current.selection.extras.length && (
          <small className="rp-warning">
            原始记录共 {current.input.total} 条，内容已按上限截取。
          </small>
        )}
    </section>
  )
}
export function Review({
  period,
  targets,
  report,
  close,
  finish,
}: {
  period: Period
  targets: Target[]
  report?: string
  close: () => void
  finish: (id: string) => void
}) {
  const [items, set] = useState<Record<string, Item>>({})
  const [progress, working] = useState('')
  const [error, warn] = useState('')
  const stopped = useRef(false),
    active = useRef('')
  const ready = targets.every((t) => items[t.id]?.input || items[t.id]?.issue)
  const any = targets.some((t) => items[t.id]?.input)
  function stop() {
    stopped.current = true
    if (active.current)
      void send('cancel', { project: active.current }).catch((e) =>
        warn(String(e)),
      )
  }
  useEffect(() => () => stop(), [])
  async function run() {
    stopped.current = false
    working('准备中…')
    warn('')
    try {
      const id =
        report ??
        (await send<string>('create', {
          period,
          projects: targets.map((t) => t.id),
        }))
      for (const target of targets) {
        if (stopped.current) break
        working('正在处理 ' + target.name)
        active.current = target.id
        const item = items[target.id]
        await send('generate', {
          id,
          selection: item.selection,
          ticket: item.input?.ticket ?? '',
        })
        active.current = ''
      }
      finish(id)
    } catch (e) {
      warn(String(e))
      working('')
    }
  }
  return (
    <Modal
      title={report ? '补充项目摘要' : '确认汇总资料'}
      close={() => {
        if (!progress) close()
      }}
      style="rp-dialog"
    >
      <div className="sheet-body rp-stack">
        <b>
          {period.kind} · {span(period)}
        </b>
        <p className="rp-help">
          每个项目只使用自己的授权。仅将下列资料、报告类型和时间范围用于生成。结果在本机合并，缺失的项目可稍后补充。
        </p>
        {targets.map((target) => (
          <Preview
            key={target.id}
            period={period}
            target={target}
            locked={!!progress}
            update={(item) => set((prev) => ({ ...prev, [target.id]: item }))}
          />
        ))}
        <small>
          优先笔记和提交，最多 120 条，每条最多 800
          字。临时资料仅本次使用。取消无法收回已发送的资料。
        </small>
      </div>
      {error && <div className="inline-error">{error}</div>}
      <div className="sheet-actions">
        <small className="grow truncate">
          {progress ||
            (!any && ready ? '暂无可用资料，请先授权或调整日期' : '尚未发送')}
        </small>
        {progress ? (
          <button onClick={stop}>停止生成</button>
        ) : (
          <>
            <button onClick={close}>返回</button>
            <button className="primary" disabled={!ready || !any} onClick={run}>
              {targets.some((t) => items[t.id]?.input?.service === 'deepseek')
                ? '确认发送并生成'
                : '确认生成'}
            </button>
          </>
        )}
      </div>
    </Modal>
  )
}
