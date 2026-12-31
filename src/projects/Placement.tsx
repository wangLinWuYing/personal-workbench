import { useState } from 'react'
import { createPortal } from 'react-dom'
import { PanelsTopLeft, RotateCcw } from 'lucide-react'
import { invoke } from '@tauri-apps/api/core'
import type { Project, Actions } from './model'
import { Modal } from '../desk/Assets'
import './placement.css'

type Frame = { screen: string; x: number; y: number; w: number; h: number }
type Row = {
  key: string
  name: string
  source: string
  frame?: Frame
  revision: string
  undo: boolean
}
type State = { trusted: boolean; message: string; rows: Row[] }
type Action = 'read' | 'capture' | 'apply' | 'forget' | 'undo'
export function Placement({ p, a }: { p: Project; a: Actions }) {
  const [state, set] = useState<State>()
  const [busy, lock] = useState(false)
  const [feedback, say] = useState<string[]>([])
  const [confirm, ask] = useState('')
  const saved = state?.rows.filter((x) => x.frame) ?? []
  const screens = Array.from(new Set(saved.map((x) => x.frame!.screen)))
  const undo = saved.filter((x) => x.undo)
  async function send(action: Action, rows: (Row | undefined)[] = [undefined]) {
    if (busy) return
    lock(true)
    say([])
    ask('')
    const log: string[] = []
    try {
      for (const r of rows) {
        try {
          const s = await invoke<State>('placement', {
            project: p.id,
            request: { action, key: r?.key ?? '', revision: r?.revision ?? '' },
          })
          set(s)
          if (r) log.push(r.name + ' · ' + s.message)
        } catch (e) {
          if (!r) a.tell(String(e))
          else log.push(r.name + ' · ' + String(e))
        }
      }
      say(log)
    } finally {
      lock(false)
    }
  }
  function close() {
    if (!busy) {
      set(undefined)
      say([])
      ask('')
    }
  }
  return (
    <>
      <button
        className="glass open-layout"
        title="桌面布局 · 记住和恢复本项目的窗口位置"
        aria-label="桌面布局"
        disabled={busy || p.busy}
        onClick={() => send('read')}
      >
        <PanelsTopLeft size={15} />
        桌面布局
      </button>
      {state &&
        createPortal(
          <Modal
            title={p.name + ' · 桌面布局'}
            close={close}
            style="place-sheet"
          >
            <div className="sheet-body">
              {saved.length > 0 && (
                <div className="place-map">
                  {screens.map((screen, i) => (
                    <figure key={screen}>
                      <div>
                        {saved.map((r, n) => {
                          const f = r.frame!
                          if (f.screen !== screen) return null
                          const w = Math.min(1, f.w),
                            h = Math.min(1, f.h)
                          return (
                            <i
                              title={r.name}
                              key={r.key}
                              style={{
                                left:
                                  Math.min(1 - w, Math.max(f.x, 0)) * 100 + '%',
                                top:
                                  Math.min(1 - h, Math.max(f.y, 0)) * 100 + '%',
                                width: w * 100 + '%',
                                height: h * 100 + '%',
                              }}
                            >
                              {n + 1}
                            </i>
                          )
                        })}
                      </div>
                      <figcaption>屏幕 {i + 1} · 已记住的位置</figcaption>
                    </figure>
                  ))}
                </div>
              )}
              <p className="hint">
                {state.trusted
                  ? '先摆好窗口，再逐个记住位置。只调整能明确识别的普通窗口。原屏幕断开时，窗口会移至主屏。'
                  : '窗口控制不可用。macOS 需要已有的辅助功能授权，你仍可以照常启动项目。'}
              </p>
              {state.rows.map((r) => (
                <div key={r.key} className="place-line">
                  <b>{r.frame ? saved.indexOf(r) + 1 : '·'}</b>
                  <div className="grow">
                    <strong>{r.name}</strong>
                    <small>
                      {r.source}
                      {r.frame
                        ? ' · 屏幕 ' + (screens.indexOf(r.frame.screen) + 1)
                        : ''}
                    </small>
                  </div>
                  {confirm === r.key ? (
                    <>
                      <button
                        disabled={busy}
                        onClick={() => send('forget', [r])}
                      >
                        确认移除位置
                      </button>
                      <button onClick={() => ask('')}>取消</button>
                    </>
                  ) : (
                    <>
                      {r.undo && (
                        <button
                          className="link"
                          disabled={busy || !!p.busy || !state.trusted}
                          onClick={() => send('undo', [r])}
                        >
                          撤销
                        </button>
                      )}
                      {r.frame && (
                        <button
                          className="link"
                          disabled={busy}
                          onClick={() => ask(r.key)}
                        >
                          移除
                        </button>
                      )}
                      <button
                        className="link"
                        disabled={busy || !!p.busy || !state.trusted}
                        onClick={() => send('capture', [r])}
                      >
                        {r.frame ? '更新位置' : '记住位置'}
                      </button>
                      {r.frame && (
                        <button
                          disabled={busy || !!p.busy || !state.trusted}
                          onClick={() => send('apply', [r])}
                        >
                          恢复
                        </button>
                      )}
                    </>
                  )}
                </div>
              ))}
              <small>
                网页和全屏窗口不参与。重新记住位置会替换上次的位置和撤销记录。
              </small>
            </div>
            <div className="place-status" role="status">
              {busy
                ? '正在检查窗口…'
                : feedback.map((s, i) => <div key={i}>{s}</div>)}
            </div>
            <div className="sheet-actions">
              {undo.length > 0 && (
                <button
                  className="undo-place"
                  disabled={busy || !!p.busy || !state.trusted}
                  onClick={() => send('undo', undo)}
                >
                  <RotateCcw size={14} />
                  全部撤销
                </button>
              )}
              <div className="grow" />
              <button
                onClick={() => {
                  if (!saved.length || !state.trusted) close()
                  else say(['等窗口打开后，点「恢复」调整位置。'])
                  void a.launch(p)
                }}
                disabled={busy || p.busy}
              >
                {saved.length && state.trusted ? '先启动项目' : '仅启动项目'}
              </button>
              {saved.length > 0 && (
                <button
                  className="primary restore-place"
                  disabled={busy || !!p.busy || !state.trusted}
                  onClick={() => send('apply', saved)}
                >
                  恢复 {saved.length} 个位置
                </button>
              )}
            </div>
          </Modal>,
          document.body,
        )}
    </>
  )
}
