import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ArrowUpRight, Check, Pause, Play, Timer } from 'lucide-react'
import { Modal } from '../desk/Assets'
import type { Actions, Overview, Project } from '../projects/model'
import { onResume } from '../resume'
import './focus.css'

const LENGTH = 25 * 60
const seconds = () => Math.floor(Date.now() / 1000)
function left(session: Overview['focus'], now: number) {
  if (!session) return LENGTH
  return Math.max(
    0,
    session.remaining - Math.max(0, now - (session.since ?? now)),
  )
}

// The header wakes only at minute boundaries. Show seconds in the open dialog.
function useRemaining(session: Overview['focus'], open: boolean) {
  const [now, set] = useState(seconds)
  const { since, remaining } = session ?? {}
  useEffect(() => {
    if (since == null || !remaining) return
    let timer: number | undefined
    function sync() {
      window.clearTimeout(timer)
      const at = seconds()
      set(at)
      if (document.hidden || since == null || !remaining) return
      const rest = since + remaining - at
      if (rest <= 0) return
      const wait = open ? 1 : ((rest - 1) % 60) + 1
      timer = window.setTimeout(sync, (at + wait) * 1000 - Date.now() + 25)
    }
    sync()
    const stop = onResume(sync)
    document.addEventListener('visibilitychange', sync)
    window.addEventListener('focus', sync)
    return () => {
      stop()
      window.clearTimeout(timer)
      document.removeEventListener('visibilitychange', sync)
      window.removeEventListener('focus', sync)
    }
  }, [since, remaining, open])
  return left(session, now)
}

const pad = (n: number) => String(n).padStart(2, '0')
function Dial({ rest, label }: { rest: number; label: string }) {
  return (
    <div className="minute-dial">
      <svg viewBox="0 0 212 212" aria-hidden="true">
        <circle cx="106" cy="106" r="89" fill="none" stroke="var(--line)" />
        <circle
          cx="106"
          cy="106"
          r="89"
          fill="none"
          stroke="currentColor"
          strokeWidth="3"
          pathLength="1500"
          strokeDasharray={rest + ' 1500'}
          transform="rotate(-90 106 106)"
        />
        {Array.from({ length: 25 }, (_, i) => (
          <path
            key={i}
            d={i % 5 ? 'M106 6v4' : 'M106 3v8'}
            stroke={i * 60 < rest ? 'currentColor' : '#c4bdb1'}
            transform={'rotate(' + i * 14.4 + ' 106 106)'}
          />
        ))}
      </svg>
      <strong>
        {pad(Math.floor(rest / 60))}:{pad(rest % 60)}
      </strong>
      <small>{label}</small>
    </div>
  )
}

type Change = 'start' | 'pause' | 'resume' | 'record' | 'discard'
export function Focus({
  space,
  active,
  a,
}: {
  space: Overview<Project>
  active: Project
  a: Actions
}) {
  const session = space.focus
  const owner = space.projects.find((p) => p.id === session?.project) ?? active
  const [open, show] = useState(false)
  const [task, edit] = useState('')
  const [error, warn] = useState('')
  const [busy, lock] = useState(false)
  const [discard, ask] = useState(false)
  const rest = useRemaining(session, open)
  const paused = session?.since === null
  const label = !session
    ? '准备开始'
    : !rest
      ? '本次完成'
      : paused
        ? '已暂停'
        : '专注中'
  function close() {
    show(false)
    warn('')
    ask(false)
    edit('')
  }
  async function change(type: Change) {
    if (busy) return
    lock(true)
    warn('')
    try {
      const request =
        type === 'start'
          ? { type, project: active.id, task }
          : { type, token: session?.token }
      await invoke('focus_session', { request })
      if (type === 'discard' || type === 'record') {
        close()
        if (type === 'record') a.tell('已记入「' + owner.name + '」的工作记忆')
      } else if (type === 'start') edit('')
    } catch (e) {
      warn(String(e))
      ask(false)
    } finally {
      await a.refresh()
      lock(false)
    }
  }

  return (
    <>
      <button
        className="focus-trigger"
        data-running={!!session}
        title={session ? owner.name + ' · ' + label : '本机计时 25 分钟'}
        onClick={() => show(true)}
      >
        {!rest ? (
          <Check size={15} />
        ) : paused ? (
          <Pause size={14} />
        ) : (
          <Timer size={15} />
        )}
        {!session
          ? '专注'
          : !rest
            ? '专注完成'
            : paused
              ? '已暂停'
              : Math.ceil(rest / 60) + ' 分钟'}
      </button>
      {open && (
        <Modal
          title="项目专注"
          style="focus-dialog"
          close={() => {
            if (!busy) close()
          }}
        >
          <div className="sheet-body">
            <div className="focus-owner">
              <b className="truncate" title={owner.name}>
                {owner.name}
              </b>
              {session && owner.id !== active.id && (
                <button
                  className="link"
                  disabled={busy}
                  onClick={() => {
                    close()
                    void a.board(owner)
                  }}
                >
                  回到项目 <ArrowUpRight size={14} />
                </button>
              )}
            </div>
            <Dial rest={rest} label={label} />
            {!session ? (
              <input
                aria-label="本次专注内容"
                placeholder="这 25 分钟想做什么？（可选）"
                value={task}
                disabled={busy}
                maxLength={160}
                onChange={(e) => edit(e.target.value)}
              />
            ) : (
              session.task && <p className="focus-task">{session.task}</p>
            )}
            <div className="hint" role="status">
              {discard
                ? '放弃本次计时和任务文字？不会写入工作记忆。'
                : !rest
                  ? '可将本次时长和任务文字作为笔记，保存在上方项目中。'
                  : paused
                    ? '已暂停，稍后可从这里继续。'
                    : '仅在本机计时。切换项目、睡眠和退出应用期间仍计时。'}
            </div>
            {error && (
              <small role="alert" className="danger">
                {error}
              </small>
            )}
          </div>
          <div className="sheet-actions">
            {discard ? (
              <>
                <button disabled={busy} onClick={() => ask(false)}>
                  返回
                </button>
                <button
                  className="destructive"
                  disabled={busy}
                  onClick={() => change('discard')}
                >
                  确认放弃
                </button>
              </>
            ) : (
              <>
                {session && (
                  <button
                    disabled={busy}
                    className="link focus-discard"
                    onClick={() => ask(true)}
                  >
                    {rest ? '放弃本次' : '不记录'}
                  </button>
                )}
                {session && !!rest && (
                  <button
                    disabled={busy}
                    onClick={() =>
                      paused ? change('resume') : change('pause')
                    }
                  >
                    {paused ? <Play size={14} /> : <Pause size={14} />}
                    {paused ? '继续计时' : '暂停计时'}
                  </button>
                )}
                {!session ? (
                  <button
                    className="primary"
                    disabled={busy}
                    onClick={() => change('start')}
                  >
                    开始 25 分钟
                  </button>
                ) : !rest ? (
                  <button
                    className="primary"
                    disabled={busy}
                    onClick={() => change('record')}
                  >
                    记入工作记忆
                  </button>
                ) : (
                  <button className="primary" disabled={busy} onClick={close}>
                    收起
                  </button>
                )}
              </>
            )}
          </div>
        </Modal>
      )}
    </>
  )
}
