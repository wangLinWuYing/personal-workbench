import { invoke } from '@tauri-apps/api/core'
import { useEffect, useState } from 'react'
import { Paperclip, RefreshCw } from 'lucide-react'
type Choice = { key: string; source: string; name: string }
type Bundle = {
  options: Choice[]
  note: string | null
  detail: string
  pins: { key: string; name: string; state: string; changed: boolean }[]
  messages: string[]
}
export function Carry({
  project,
  selected,
  set,
  busy,
}: {
  project: string
  selected: string[]
  set: (x: string[]) => void
  busy: boolean
}) {
  const [data, setData] = useState<Bundle>()
  const [revision, refresh] = useState(0)
  const [status, report] = useState('')
  const [filter, search] = useState('')
  const [progress, opening] = useState(false)
  const [ready, stage] = useState(false)
  useEffect(() => {
    let live = true
    stage(false)
    invoke<Bundle>('ticket', { project, request: { type: 'read' } })
      .then((v) => {
        if (live) {
          setData(v)
          stage(true)
        }
      })
      .catch((e) => {
        if (live) report(String(e))
      })
    return () => {
      live = false
    }
  }, [project, revision])
  const missing =
    data?.pins.filter((p) => p.state === '可补开').map((p) => p.key) ?? []
  async function open(keys: string[], manual = false) {
    if (!ready || !data?.note || progress) return
    opening(true)
    report('')
    try {
      const v = await invoke<Bundle>('ticket', {
        project,
        request: { type: 'open', keys, note: data.note, manual },
      })
      report(v.messages.join(' · '))
    } catch (e) {
      report(String(e))
    } finally {
      refresh((n) => n + 1)
      opening(false)
    }
  }
  const locked = busy || progress || !ready
  const options =
    data?.options.filter((o) =>
      (o.name + o.source).toLowerCase().includes(filter.trim().toLowerCase()),
    ) ?? []
  return (
    <div className="carry">
      {data?.note && (
        <div className="saved-trip">
          <div className="between">
            <b>上次带上的资料</b>
            <button
              className="link"
              disabled={progress}
              onClick={() => {
                report('')
                refresh((n) => n + 1)
              }}
            >
              <RefreshCw size={13} />
              重新检查
            </button>
          </div>
          <p>{data.detail}</p>
          {data.pins.map((p) => (
            <div className="inline carry-row" key={p.key}>
              <span className="grow truncate" title={p.name}>
                {p.name}
              </span>
              {p.changed && <small>有修改</small>}
              <small>{p.state}</small>
              {['可补开', '待确认'].includes(p.state) && (
                <button
                  className="link"
                  disabled={locked}
                  title={
                    p.state === '待确认'
                      ? '无法判断窗口是否已开，手动打开可能重复'
                      : '打开这份资料'
                  }
                  onClick={() => open([p.key], p.state === '待确认')}
                >
                  {p.state === '待确认' ? '手动打开' : '打开'}
                </button>
              )}
            </div>
          ))}
          {missing.length > 0 && (
            <button
              className="fill-missing"
              disabled={locked}
              onClick={() => open(missing)}
            >
              {progress ? '正在打开…' : '只补开 ' + missing.length + ' 项'}
            </button>
          )}
        </div>
      )}
      {status && <p role="status">{status}</p>}
      <details>
        <summary>
          <Paperclip size={14} />
          带上资料
          {selected.length ? ' · 已选 ' + selected.length + ' 项' : '（可选）'}
        </summary>
        <input
          type="search"
          placeholder="筛选目录、方案和已关联素材"
          value={filter}
          onChange={(e) => search(e.target.value)}
        />
        <div className="carry-list">
          {options.slice(0, 100).map((o) => {
            const checked = selected.includes(o.key)
            return (
              <label key={o.key}>
                <input
                  type="checkbox"
                  disabled={locked || (!checked && selected.length >= 12)}
                  checked={checked}
                  onChange={() =>
                    set(
                      checked
                        ? selected.filter((k) => k !== o.key)
                        : [...selected, o.key],
                    )
                  }
                />
                <span className="grow truncate" title={o.name}>
                  {o.name}
                </span>
                <small className="truncate">{o.source}</small>
              </label>
            )
          })}
          {options.length > 100 && (
            <small>仅显示前 100 项，可输入关键词查找</small>
          )}
          {!options.length && (
            <small>{ready ? '没有匹配的资料' : '正在读取项目资料…'}</small>
          )}
        </div>
        {!!selected.length && (
          <button className="link" disabled={busy} onClick={() => set([])}>
            清空选择
          </button>
        )}
      </details>
    </div>
  )
}
