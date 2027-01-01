import { Carry } from './Carry'
import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ChevronRight, Ticket, TrainFront } from 'lucide-react'
import { Modal } from './Assets'
import { useMemoryCard } from '../memory/model'
import { useTicketDraft } from '../memory/Notes'
import { description, type Project, type Actions } from '../projects/model'
import { localDate } from '../memory/calendar'

function LastStop({ p, a }: { p: Project; a: Actions }) {
  const { view, error } = useMemoryCard(p.id, true)
  const first = view?.items[0]
  if (error)
    return (
      <small role="alert" className="danger">
        {error}
      </small>
    )
  if (!first)
    return (
      <small>
        {view
          ? '保存后可在这个项目的「工作记忆 → 待办」中找到。'
          : '正在读取本项目的待办…'}
      </small>
    )
  return (
    <button className="last-stop" onClick={() => a.memory(p.id, true)}>
      <span className="grow">
        <small>最近的待办</small>
        <span className="truncate" title={first.detail}>
          {first.detail}
        </span>
      </span>
      全部 {view.pending} 项<ChevronRight size={14} />
    </button>
  )
}

export function NextStop({
  p,
  a,
  now,
  requested,
  requestedNote,
  handled,
}: {
  requestedNote?: string
  requested: boolean
  handled: () => void
  p: Project
  a: Actions
  now: Date
}) {
  useEffect(() => {
    if (requested) {
      selectNote(requestedNote)
      show(true)
      handled()
    }
  }, [requested, requestedNote, handled])
  const [note, selectNote] = useState<string>()
  const [visible, show] = useState(false)
  const [sending, send] = useState(false)
  const [error, warn] = useState('')
  const field = useRef<HTMLTextAreaElement>(null)
  const { draft, set, busy, save, status, selected, choose } = useTicketDraft(
    p.id,
  )
  useEffect(() => {
    if (visible) field.current?.focus()
  }, [visible])
  async function submit() {
    if (!draft.trim() || busy) return
    warn('')
    try {
      await save()
      show(false)
      a.tell('已加入「' + p.name + '」的待办')
    } catch (e) {
      warn(String(e))
    }
  }
  async function sendToCalendarTodo() {
    const text = draft.trim()
    if (!text || busy || sending) return
    send(true)
    warn('')
    try {
      const title = `[${p.name}] ${text}`
      await invoke('open_suite_url', {
        url: `calendartodo://add?title=${encodeURIComponent(title)}`,
      })
      a.tell('已请求添加，请在 CalendarTodo 中确认')
    } catch (e) {
      warn(String(e))
    } finally {
      send(false)
    }
  }
  return (
    <>
      <button
        className="ticket-link"
        title="查看本项目待办，给下次留一句话"
        onClick={() => {
          warn('')
          selectNote(undefined)
          show(true)
        }}
      >
        <Ticket size={15} />
        下一站
        {(draft.trim() || selected.length > 0) && (
          <i aria-label="有未保存的待办" />
        )}
      </button>
      {visible && (
        <Modal
          title="下一站"
          style="note-dialog ticket"
          close={() => {
            if (!busy) show(false)
          }}
        >
          <div className="pass">
            <div className="grow">
              <small>项目车票</small>
              <h2 className="truncate" title={p.name}>
                {p.name}
              </h2>
              <div className="track">
                <i />
                <span />
                <TrainFront size={18} />
                <span />
                <i />
              </div>
              <div className="truncate" title={description(p)}>
                {description(p)}
              </div>
            </div>
            <div className="stub">
              <span>{now.getFullYear()}</span>
              <b>{localDate(now).slice(5).replace('-', ' / ')}</b>
              <span>星期{'日一二三四五六'[now.getDay()]}</span>
              <i aria-hidden="true" />
            </div>
          </div>
          <div className="sheet-body">
            <LastStop p={p} a={a} />
            <Carry
              initial={note}
              key={p.id + (note ?? '')}
              project={p.id}
              selected={selected}
              set={choose}
              busy={busy}
            />
            <label>
              下次从哪里继续？
              <textarea
                value={draft}
                ref={field}
                maxLength={12000}
                disabled={busy}
                placeholder="写给下次打开这个项目的自己…"
                onChange={(e) => set(e.target.value)}
                onKeyDown={(e) => {
                  if (
                    (e.metaKey || e.ctrlKey) &&
                    e.key === 'Enter' &&
                    !e.nativeEvent.isComposing
                  ) {
                    e.preventDefault()
                    if (!e.repeat) void submit()
                  }
                }}
              />
            </label>
            {error && (
              <small role="alert" className="danger">
                {error}
              </small>
            )}
            <div className="inline">
              <small className="grow">
                {draft || selected.length ? status + ' · ' : ''}⌘ / Ctrl + Enter
              </small>
              <button
                type="button"
                disabled={sending || busy || !draft.trim()}
                title="仅发送项目名和待办正文，关联资料留在本机"
                onClick={() => void sendToCalendarTodo()}
              >
                发到日历待办
              </button>
              <button
                className="primary"
                disabled={busy || !draft.trim()}
                onClick={submit}
              >
                {busy ? '正在保存…' : '保存为待办'}
              </button>
            </div>
          </div>
        </Modal>
      )}
    </>
  )
}
