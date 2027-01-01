import { useRef, useState } from 'react'
import { Copy } from 'lucide-react'
import { Modal } from './Assets'
import { copyText } from '../memory/copy'

export type Line = { project: string; detail: string; done: boolean }
export function composeRecap(lines: Line[], date: string) {
  const plain = (text: string) => text.replace(/\s+/g, ' ').trim()
  const section = (done: boolean, title: string) => {
    const selected = lines.filter((l) => l.done === done)
    return selected.length
      ? [
          title,
          ...selected.map(
            (l) => '· ' + plain(l.project) + '　' + plain(l.detail),
          ),
        ].join('\n')
      : ''
  }
  return [
    date + '　工作小结',
    section(true, '今天完成'),
    section(false, '下次继续'),
  ]
    .filter(Boolean)
    .join('\n\n')
}

export function Recap({
  initial,
  scope,
  close,
}: {
  initial: string
  scope: string
  close: () => void
}) {
  const [text, edit] = useState(initial)
  const [status, say] = useState('')
  const [busy, lock] = useState(false)
  const area = useRef<HTMLTextAreaElement>(null)
  async function copy() {
    if (!area.current || busy) return
    lock(true)
    try {
      await copyText(text, area.current.parentElement!)
      say('已复制工作小结')
    } catch {
      area.current?.select()
      say('未能复制，请按 ⌘ / Ctrl + C 手动复制')
    } finally {
      lock(false)
    }
  }
  return (
    <Modal
      title="收工小结"
      style="plan-compose recap"
      close={() => {
        if (!busy) close()
      }}
    >
      <div className="sheet-body">
        <p className="hint">
          {scope} · 只包含已完成和已安排的待办。可改写，关闭后不保留修改。
        </p>
        <textarea
          aria-label="小结正文"
          ref={area}
          value={text}
          readOnly={busy}
          onChange={(e) => {
            edit(e.target.value)
            say('')
          }}
        />
      </div>
      <div className="sheet-actions">
        <small role="status" className="grow">
          {status || '请检查后再复制，原待办保持不变。'}
        </small>
        <button
          disabled={busy || !text.trim()}
          className="primary"
          onClick={copy}
        >
          <Copy size={15} />
          复制小结
        </button>
      </div>
    </Modal>
  )
}
