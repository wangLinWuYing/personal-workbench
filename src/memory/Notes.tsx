import { invoke } from '@tauri-apps/api/core'
import { send, type Impact } from '../reports/model'
import {
  createContext,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import { PencilLine, Trash2 } from 'lucide-react'
import { Card } from '../ui'
import { Modal } from '../desk/Assets'
import { type Project } from '../projects/model'
import { edit, projectName, sources, type Entry } from './model'

const categories = ['笔记', '决定', '验证', '待办']
const hints = [
  '记录刚才的进展或想法…',
  '做了什么决定？为什么？',
  '验证了什么？结果如何？',
  '下一步要做什么？',
]
function Categories({
  value,
  change,
}: {
  value: string
  change: (type: string) => void
}) {
  return (
    <div className="segmented memo-types">
      {categories.map((x) => (
        <button key={x} aria-pressed={value === x} onClick={() => change(x)}>
          {x}
        </button>
      ))}
    </div>
  )
}
export function ProjectSelect({
  value,
  projects,
  select,
  all = false,
  drafts,
}: {
  value: string
  projects: Project[]
  select: (id: string) => void
  all?: boolean
  drafts?: Drafts
}) {
  return (
    <select
      className="memo-select"
      aria-label={all ? '时间线范围' : '笔记所属项目'}
      value={value}
      onChange={(e) => select(e.target.value)}
    >
      {all && <option value="">全部项目</option>}
      {projects.map((x) => (
        <option key={x.id} value={x.id}>
          {x.name}
          {drafts?.[x.id]?.detail.trim() ? ' · 草稿' : ''}
        </option>
      ))}
    </select>
  )
}

type Draft = { title: string; detail: string }
type TicketText = { detail: string; keys: string[] }
type Drafts = Record<string, Draft>
function useDrafts() {
  const [drafts, set] = useState<Drafts>({})
  const [tickets, setTickets] = useState<Record<string, TicketText>>({})
  const [saving, setSaving] = useState(false)
  type Row = Draft & { project: string; ticket: boolean; keys?: string[] }
  const [ready, loaded] = useState(false)
  const [error, warn] = useState('')
  const [writing, mark] = useState(false)
  const tail = useRef(Promise.resolve())
  const pending = useRef(new Map<string, Row>())
  useEffect(() => {
    let live = true
    invoke<Row[]>('read_drafts')
      .then((rows) => {
        if (!live) return
        set(
          Object.fromEntries(
            rows
              .filter((d) => !d.ticket)
              .map(({ project, title, detail }) => [
                project,
                { title, detail },
              ]),
          ),
        )
        setTickets(
          Object.fromEntries(
            rows
              .filter((d) => d.ticket)
              .map((d) => [
                d.project,
                { detail: d.detail, keys: d.keys ?? [] },
              ]),
          ),
        )
        loaded(true)
      })
      .catch(() => warn('未能读取本机草稿，请重新打开工作台'))
    return () => {
      live = false
    }
  }, [])
  function persist(d: Row) {
    const key = d.project + ':' + d.ticket
    const current = pending.current
    const queued = current.has(key)
    current.set(key, d)
    if (queued) return
    mark(true)
    const task = tail.current
      .then(async () => {
        const draft = current.get(key)!
        current.delete(key)
        await invoke('write_draft', { draft })
      })
      .catch(() => warn('草稿写入失败，请勿退出，先保存正文'))
    tail.current = task
    void task.then(() => {
      if (task === tail.current) mark(false)
    })
  }
  const status = error || (writing ? '正在写入草稿…' : '草稿已存本机')
  return {
    drafts,
    set,
    saving: saving || !ready,
    setSaving,
    tickets,
    setTickets,
    status,
    persist,
    tail,
    error,
    writing,
  }
}
const DraftContext = createContext<ReturnType<typeof useDrafts> | null>(null)
// Only the main window reads drafts. They never enter reports or backups.
export function DraftProvider({
  children,
  projects,
}: {
  children: ReactNode
  projects: Project[]
}) {
  const state = useDrafts()
  const { drafts, set, tickets, setTickets } = state
  useEffect(() => {
    const live = new Set(projects.map((p) => p.id))
    if (Object.keys(drafts).some((id) => !live.has(id))) {
      set((prev) =>
        Object.fromEntries(Object.entries(prev).filter(([id]) => live.has(id))),
      )
    }
    if (Object.keys(tickets).some((id) => !live.has(id))) {
      setTickets((prev) =>
        Object.fromEntries(Object.entries(prev).filter(([id]) => live.has(id))),
      )
    }
  }, [projects, drafts, set, tickets, setTickets])
  return (
    <DraftContext.Provider value={state}>
      {children}
      {state.error && (
        <div className="toast" role="alert">
          {state.error}
        </div>
      )}
    </DraftContext.Provider>
  )
}

// A handoff and an ordinary note can both be in progress for one project.
export function useTicketDraft(id: string) {
  const { tickets, setTickets, saving, setSaving, status, persist, tail } =
    useContext(DraftContext)!
  const { detail: draft, keys } = tickets[id] ?? { detail: '', keys: [] }
  const change = (detail: string, selection: string[]) => {
    const value = { detail, keys: selection }
    setTickets((prev) => ({ ...prev, [id]: value }))
    persist({ project: id, ticket: true, title: '待办', ...value })
  }
  const set = (text: string) => change(text, keys)
  const choose = (selection: string[]) => change(draft, selection)
  async function save() {
    if (!draft.trim() || saving) return
    setSaving(true)
    try {
      await tail.current
      if (keys.length)
        await invoke('ticket', {
          project: id,
          request: { type: 'save', keys, detail: draft },
        })
      else
        await edit({
          type: 'note',
          ticket: true,
          project: id,
          title: '待办',
          detail: draft,
        })
      setTickets((prev) => ({ ...prev, [id]: { detail: '', keys: [] } }))
    } finally {
      setSaving(false)
    }
  }
  return { draft, set, busy: saving, save, status, selected: keys, choose }
}

type ComposerProps = {
  projects: Project[]
  scope: string | null
  active?: string
  saved: (title: string) => void
  popup?: boolean
}
export function QuickNote({
  projects,
  active,
  tell,
}: {
  projects: Project[]
  active?: string
  tell: (message: string) => void
}) {
  const [visible, show] = useState(false)
  const { saving, drafts } = useContext(DraftContext)!
  const hasDraft = Object.values(drafts).some((d) => d.detail.trim())
  const button = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    function shortcut(e: KeyboardEvent) {
      if (
        e.code !== 'KeyN' ||
        !(e.metaKey || e.ctrlKey) ||
        e.altKey ||
        e.shiftKey ||
        e.isComposing ||
        e.defaultPrevented ||
        document.querySelector('dialog[open]')
      )
        return
      e.preventDefault()
      if (!e.repeat) button.current?.click()
    }
    window.addEventListener('keydown', shortcut)
    return () => window.removeEventListener('keydown', shortcut)
  }, [])
  return (
    <>
      <button
        ref={button}
        className="note-trigger"
        title="快速笔记 · ⌘ / Ctrl + N"
        onClick={() => {
          const field = document.querySelector<HTMLTextAreaElement>(
            '.memo-compose textarea',
          )
          if (field) field.focus()
          else show(true)
        }}
      >
        <PencilLine size={15} />
        记一笔{hasDraft && <i aria-label="有未保存的草稿" />}
      </button>
      {visible && (
        <Modal
          title="快速笔记"
          style="note-dialog"
          close={() => {
            if (!saving) show(false)
          }}
        >
          <Composer
            projects={projects}
            active={active}
            scope={null}
            popup
            saved={(title) => {
              show(false)
              tell(title + '已保存到本机')
            }}
          />
        </Modal>
      )}
    </>
  )
}

export function Composer({
  projects,
  scope,
  active,
  saved,
  popup,
}: ComposerProps) {
  const [selected, select] = useState(active)
  const project =
    scope ?? projects.find((x) => x.id === selected)?.id ?? projects[0].id
  const {
    drafts,
    set,
    saving: busy,
    setSaving,
    persist,
    status,
    tail,
  } = useContext(DraftContext)!
  const { title, detail } = drafts[project] ?? { title: '笔记', detail: '' }
  const field = useRef<HTMLTextAreaElement>(null)
  useEffect(() => {
    if (!popup) return
    // The parent dialog calls showModal after the child effects run.
    const frame = requestAnimationFrame(() => field.current?.focus())
    return () => cancelAnimationFrame(frame)
  }, [popup])
  function update(draft: Draft) {
    persist({ ...draft, project, ticket: false })
    set((all) => ({ ...all, [project]: draft }))
  }
  const [error, warn] = useState('')
  useEffect(() => warn(''), [project])
  async function save() {
    if (busy || !detail.trim()) return
    setSaving(true)
    warn('')
    try {
      await tail.current
      await edit({ type: 'note', title, detail, project })
      set((all) => ({ ...all, [project]: { title, detail: '' } }))
      saved(title)
    } catch (e) {
      warn(String(e))
    } finally {
      setSaving(false)
    }
  }
  const form = (
    <fieldset disabled={busy}>
      {scope ? (
        <b className="truncate">{projects.find((x) => x.id === scope)?.name}</b>
      ) : (
        <ProjectSelect
          projects={projects}
          value={project}
          select={select}
          drafts={drafts}
        />
      )}
      <Categories value={title} change={(title) => update({ title, detail })} />
      <textarea
        ref={field}
        value={detail}
        aria-label="笔记内容"
        maxLength={12000}
        placeholder={hints[categories.indexOf(title)]}
        onChange={(e) => update({ title, detail: e.target.value })}
        onKeyDown={(e) => {
          if (
            (e.metaKey || e.ctrlKey) &&
            e.key === 'Enter' &&
            !e.nativeEvent.isComposing
          ) {
            e.preventDefault()
            void save()
          }
        }}
      />
      {error && <small role="alert">{error}</small>}
      <div className="memo-line">
        <small className="grow">{detail ? status : '⌘ / Ctrl + Enter'}</small>
        <button
          className="primary"
          disabled={!detail.trim()}
          title="⌘ / Ctrl + Enter"
          onClick={save}
        >
          {busy ? '保存中…' : '保存' + title}
        </button>
      </div>
    </fieldset>
  )
  return popup ? (
    <div className="sheet-body memo-compose">{form}</div>
  ) : (
    <Card
      title="快速笔记"
      style="memo-compose"
      extra={<PencilLine size={16} />}
    >
      {form}
    </Card>
  )
}
export function stamp(t: number) {
  return new Date(t * 1000).toLocaleString('zh-CN', { hour12: false })
}
export function Detail({
  changed,
  toggle = false,
  row,
  projects,
  close,
}: {
  changed?: () => void
  toggle?: boolean
  row: Entry
  projects: Project[]
  close: () => void
}) {
  const [title, setTitle] = useState(row.title)
  const [detail, setDetail] = useState(row.detail)
  const [confirm, ask] = useState(false)
  const [busy, working] = useState(false)
  const [error, warn] = useState('')
  const [impact, list] = useState<Impact[]>()
  const [selected, select] = useState<string[]>([])
  useEffect(() => {
    void send<Impact[]>('impact', { id: row.id })
      .then(list)
      .catch((e) => warn(String(e)))
  }, [row.id])
  const note = row.kind === 'note'
  async function submit() {
    working(true)
    warn('')
    const { id, revision } = row
    try {
      await edit(
        toggle
          ? { type: 'toggle', id, revision }
          : confirm
            ? { type: 'delete', id, revision }
            : { type: 'update', id, revision, title, detail },
        { seen: impact?.map((x) => x.id) ?? [], selected },
      )
      changed?.()
      close()
    } catch (e) {
      warn(String(e))
      working(false)
    }
  }
  return (
    <Modal
      title={projectName(row, projects) + ' · 记录详情'}
      close={() => {
        if (!busy) close()
      }}
      style="memo-detail"
    >
      <div className="sheet-body">
        <div className="memo-info">
          <b>
            {sources[row.source]} ·{' '}
            {row.kind === 'file' || row.kind === 'git' ? '发现于' : '记录于'}{' '}
            {stamp(row.observed)}
          </b>
          {row.occurred && row.since ? (
            <span>
              {row.kind === 'git' ? '提交时间' : '文件修改时间'}{' '}
              {stamp(row.occurred)}
            </span>
          ) : row.since ? (
            <span>上次检查于 {stamp(row.since)}，实际发生时间未知。</span>
          ) : null}
          {row.edited && <span>上次更正于 {stamp(row.edited)}</span>}
        </div>
        {toggle ? (
          <b>
            {row.done ? '恢复待办' : '完成待办'} · {row.detail}
          </b>
        ) : note ? (
          <Categories value={title} change={setTitle} />
        ) : (
          <input
            aria-label="记录标题"
            value={title}
            maxLength={250}
            onChange={(e) => setTitle(e.target.value)}
          />
        )}
        {!toggle && (
          <textarea
            aria-label="记录内容"
            value={detail}
            maxLength={12000}
            onChange={(e) => setDetail(e.target.value)}
          />
        )}
        {impact && impact.length > 0 && (
          <div className="rp-impact">
            <div className="rp-row">
              <b className="grow">同步到历史报告 · {impact.length}</b>
              <button
                className="link"
                onClick={() =>
                  select(
                    selected.length === impact.length
                      ? []
                      : impact.map((x) => x.id),
                  )
                }
              >
                {selected.length === impact.length ? '全部取消' : '全选'}
              </button>
            </div>
            <small>
              勾选后用仍有效的原始记录在本机重写对应项目段落，原 AI
              摘要和临时补充内容会被替换。未勾选的报告可能仍包含原记录。
            </small>
            {impact.map((x) => (
              <label key={x.id} className="rp-row">
                <input
                  type="checkbox"
                  checked={selected.includes(x.id)}
                  onChange={(e) =>
                    select(
                      e.target.checked
                        ? [...selected, x.id]
                        : selected.filter((id) => id !== x.id),
                    )
                  }
                />
                {x.title} · {stamp(x.created)}
              </label>
            ))}
          </div>
        )}
        <small>
          {confirm
            ? '确定永久删除这条记录？此操作无法撤销。'
            : note
              ? '笔记长期保存在本机。'
              : '自动记录自发现起保留 90 天。更正和删除不影响源文件。'}
        </small>
      </div>
      {error && <div className="inline-error">{error}</div>}
      <div className="sheet-actions">
        {!confirm && !toggle && (
          <button disabled={busy} className="danger" onClick={() => ask(true)}>
            <Trash2 size={14} />
            删除
          </button>
        )}
        <span className="grow" />
        <button
          disabled={busy}
          onClick={() => (confirm ? ask(false) : close())}
        >
          取消
        </button>
        <button
          className={confirm ? 'danger' : 'primary'}
          disabled={
            busy ||
            !impact ||
            (!toggle &&
              !confirm &&
              (!title.trim() ||
                !detail.trim() ||
                (title === row.title && detail === row.detail)))
          }
          onClick={submit}
        >
          {toggle ? '确认修改' : confirm ? '确认删除' : '保存更正'}
        </button>
      </div>
    </Modal>
  )
}
