import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ChevronLeft, ChevronRight } from 'lucide-react'
import { Modal, Preview, Thumbnail } from '../desk/Assets'
import { useMedia, type Asset } from '../desk/media'
import { type Project, type Actions } from '../projects/model'
import { providers, send, type Input, type Report } from '../reports/model'
import { localDate, weekEnding } from './calendar'
import { useTimeline, type Entry } from './model'
import { Detail } from './Notes'
import './folio.css'

type Piece = {
  id: string
  label: string
  body: string
  entry?: Entry
  asset?: Asset
}
type Page = { items: Piece[]; copy?: string }
type Props = { date: Date; projects: Project[]; a: Actions; close: () => void }
const plain = (s: string) =>
  s
    .replace(/([\\`*_{}[\]()<>#+!|~-])/g, '\\$1')
    .replace(/\s+/g, ' ')
    .trim()
function excerpt(row: Entry): Piece {
  return {
    id: 'e' + row.id,
    entry: row,
    label:
      row.kind === 'note'
        ? row.title === '待办'
          ? row.done
            ? '完成'
            : '下一步'
          : row.title
        : '记录',
    body: row.kind === 'note' ? row.detail : row.title + ' · ' + row.detail,
  }
}
function print(p: Project, page: Page) {
  const lines = page.items.map(
    (x) => '- **' + plain(x.label) + '**　' + plain(x.body),
  )
  return [
    '## ' + plain(p.name),
    page.copy ? plain(page.copy) : '',
    lines.join('\n'),
  ]
    .filter(Boolean)
    .join('\n\n')
}
function printChatText(
  range: string,
  book: Project[],
  pages: Record<string, Page>,
) {
  const clean = (s: string) => s.replace(/\s+/g, ' ').trim()
  const blocks = book.map((p, idx) => {
    const page = pages[p.id]
    const head = `${idx + 1}. ${clean(p.name)}`
    const copy = page.copy ? `   ${clean(page.copy)}` : ''
    const items = page.items.map(
      (x) => `   · [${clean(x.label)}] ${clean(x.body)}`,
    )
    return [head, copy, ...items].filter(Boolean).join('\n')
  })
  return [`【七日工作同步 · ${range}】`, ...blocks].join('\n\n')
}
export default function Folio({ date, projects, a, close }: Props) {
  const [index, go] = useState(0)
  const [pages, save] = useState<Record<string, Page>>({})
  const [preview, review] = useState(false)
  const [proof, confirm] = useState<Input>()
  const [busy, lock] = useState(false)
  const [status, say] = useState('')
  const [source, show] = useState<Piece>()
  const [tick, refresh] = useState(0)
  const [offset, move] = useState(0)
  const [search, find] = useState('')
  const [suiteDigest, setSuiteDigest] = useState('')
  const [includeSuiteDigest, setIncludeSuiteDigest] = useState(true)
  useEffect(() => {
    invoke<{ summaryLine?: string }>('read_suite_digest')
      .then((res) => {
        if (res?.summaryLine) setSuiteDigest(res.summaryLine)
      })
      .catch(() => {})
  }, [])
  const { days, edges } = weekEnding(date)
  const period = { kind: '周报', from: edges[0], until: edges[84] }
  const range = localDate(days[0]) + ' — ' + localDate(days[6])
  const p = projects[Math.min(index, projects.length - 1)]
  const query = {
    project: p?.id ?? null,
    from: period.from,
    until: period.until,
  }
  const notes = useTimeline({ ...query, kind: 'note', limit: 100 })
  const recent = useTimeline({ ...query, limit: 40 })
  const media = useMedia(
    {
      project: query.project,
      smart: search ? 'all' : 'week',
      limit: 6,
      offset,
      search,
    },
    tick,
    !!p,
  )
  if (!p) return null
  const page = pages[p.id] ?? { items: [] }
  const book = projects.filter((x) => pages[x.id]?.items.length)
  const suiteFootnote =
    includeSuiteDigest && suiteDigest ? `\n\n> 素序本周节奏：${suiteDigest}` : ''
  const body =
    [
      '# 七日作品集　' + range,
      ...book.map((x) => print(x, pages[x.id])),
    ].join('\n\n') + suiteFootnote
  const chatBody =
    printChatText(range, book, pages) +
    (includeSuiteDigest && suiteDigest ? `\n\n素序本周节奏：${suiteDigest}` : '')
  const tooLong = body.length > 6000
  async function copyChatText() {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(chatBody)
    } else {
      const ta = document.createElement('textarea')
      ta.value = chatBody
      document.body.appendChild(ta)
      ta.select()
      document.execCommand('copy')
      ta.remove()
    }
    say('已复制群聊纯文本，可直接粘贴到微信 / 企微 / 飞书')
  }
  async function saveHtml() {
    const result = await send<boolean | string>('portfolioHtml', {
      range,
      pages: book.map(({ id, name }) => ({
        name,
        copy: pages[id].copy,
        items: pages[id].items.map(({ label, body }) => ({ label, body })),
      })),
    })
    if (typeof result !== 'string') {
      say(result ? '已保存 HTML 汇报单' : '已取消保存')
      return
    }
    const url = URL.createObjectURL(
      new Blob([result], { type: 'text/html;charset=utf-8' }),
    )
    const link = document.createElement('a')
    link.href = url
    link.download = '七日作品集-' + range.replace(/\s+/g, '') + '.html'
    link.click()
    setTimeout(() => URL.revokeObjectURL(url), 30000)
    say('已请求下载，请在下载目录确认文件')
  }
  const selection = {
    project: p.id,
    extras: [],
    only: page.items.flatMap((i) => (i.entry ? [i.entry.id] : [])),
  }
  const rows = (notes.view?.items ?? []).filter((x) => x.kind === 'note')
  const assets = (media.view?.items ?? []).map((asset): Piece => ({
    asset,
    label: '成果',
    body: asset.name,
    id: 'a' + asset.id,
  }))
  function change(id: string, next: Page) {
    save((prev) => ({ ...prev, [id]: next }))
    confirm(undefined)
    say('')
  }
  function flip(n: number) {
    go(n)
    confirm(undefined)
    say('')
    move(0)
    find('')
  }
  function clear() {
    if (!source) return
    const id = source.id
    change(p.id, { items: page.items.filter((i) => i.id !== id) })
    show(undefined)
    refresh((n) => n + 1)
    if (page.items.some((i) => i.id === id))
      say('更改原件后，请重新勾选以保证内容最新。')
  }
  async function run(fn: () => Promise<void>) {
    lock(true)
    say('')
    try {
      await fn()
    } catch (e) {
      say(String(e))
    } finally {
      lock(false)
    }
  }
  async function polish() {
    if (!proof) {
      confirm(await send<Input>('preview', { selection, period }))
      return
    }
    if (proof.project !== p.id) {
      confirm(undefined)
      throw Error('项目已切换，请重新检查内容')
    }
    const id = await send<string>('create', { period, projects: [p.id] })
    await send('generate', { id, selection, ticket: proof.ticket })
    const report = await send<Report>('read', { id })
    const part = report.parts[0]
    if (!part.body) throw Error(part.issue || '未生成，可单独重试')
    change(p.id, { ...page, copy: part.body })
  }
  function section(title: string, items: Piece[], gallery = false) {
    if (!items.length) return null
    return (
      <section>
        <h3>{title}</h3>
        <div className={gallery ? 'folio-art' : ''}>
          {items.map((i) => {
            const selected = page.items.find((x) => x.id === i.id)
            return (
              <div className="folio-line" key={i.id}>
                <input
                  aria-label={'收录' + i.body}
                  type="checkbox"
                  checked={!!selected}
                  onChange={() =>
                    change(p.id, {
                      items: selected
                        ? page.items.filter((x) => x.id !== i.id)
                        : [...page.items, i],
                    })
                  }
                />
                <button title="查看原件" onClick={() => show(i)}>
                  {i.asset && <Thumbnail item={i.asset} />}
                  <span>{i.body}</span>
                </button>
              </div>
            )
          })}
        </div>
      </section>
    )
  }
  return (
    <Modal
      title={'七日作品集　' + range}
      style="folio"
      close={() => {
        if (!busy) close()
      }}
    >
      <div inert={busy} className="sheet-body" key={preview ? 'preview' : p.id}>
        {preview ? (
          <>
            {tooLong && <p>正文超过墨写直送上限，请导出 Markdown 保留全文。</p>}
            <p>只导出下方文字。素材仅列名称，勾选内容仅在本次翻阅保留。</p>
            {suiteDigest && (
              <label
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  fontSize: 12.5,
                  marginBottom: 10,
                }}
              >
                <input
                  type="checkbox"
                  checked={includeSuiteDigest}
                  onChange={(e) => setIncludeSuiteDigest(e.target.checked)}
                />
                <span>附带本机素序节奏摘要：{suiteDigest}</span>
              </label>
            )}
            {book.map((x) => (
              <article key={x.id}>
                <h2>{x.name}</h2>
                {pages[x.id].copy && <p>{pages[x.id].copy}</p>}
                {pages[x.id].copy && (
                  <button
                    onClick={() => change(x.id, { items: pages[x.id].items })}
                  >
                    去掉润色
                  </button>
                )}
                {pages[x.id].items.map((i) => (
                  <button
                    className="exclude"
                    key={i.id}
                    onClick={() =>
                      change(x.id, {
                        items: pages[x.id].items.filter((y) => y.id !== i.id),
                      })
                    }
                  >
                    <small>{i.label}</small> <span>{i.body}</span> <em>移除</em>
                  </button>
                ))}
              </article>
            ))}
            <details>
              <summary>核对 Markdown 原文</summary>
              <pre>{body}</pre>
            </details>
          </>
        ) : proof ? (
          <>
            <h2>
              {p.name} · {providers[proof.service]} {proof.model}
            </h2>
            <p>
              仅发送以下脱敏摘要条目，本地原文件与未勾选素材不会离开你的电脑。确认后生成并保存本项目报告。
            </p>
            <ul style={{ margin: '10px 0', paddingLeft: 18, lineHeight: 1.7 }}>
              {(Array.isArray(proof.facts) ? proof.facts : [proof.facts]).map(
                (item, i) => (
                  <li key={i}>
                    {typeof item === 'string'
                      ? item
                      : Object.values(item as Record<string, unknown>)
                          .filter(Boolean)
                          .join(' · ')}
                  </li>
                ),
              )}
            </ul>
            <details>
              <summary>查看原始核对明细（可选）</summary>
              <pre>{JSON.stringify(proof.facts, null, 2)}</pre>
            </details>
          </>
        ) : (
          <>
            <header>
              <div>
                <small>
                  第 {index + 1} 页　/　共 {projects.length} 个项目
                </small>
                <h2>{p.name}</h2>
              </div>
              <svg
                width="140"
                height="66"
                viewBox="0 0 140 66"
                aria-hidden="true"
              >
                <circle cx="95" cy="22" r="16" fill="#db895d" />
                <path
                  d="M0 64 48 13 90 55 113 30 140 57V66H0Z"
                  fill="#bdcfc2"
                />
                <path d="M0 66 32 37 56 54 88 24 140 66" fill="#48766a" />
                <path d="M0 65Q50 40 78 56T140 51V66Z" fill="#204a45" />
              </svg>
            </header>
            <p>勾选要留下的片段。点击文字或缩略图查看原件。</p>
            {section(
              '做过的决定',
              rows.filter((r) => r.title === '决定').map(excerpt),
            )}
            {section('成果', assets, true)}
            <div className="inline">
              <input
                type="search"
                value={search}
                placeholder="搜索项目素材 · 默认近七天"
                onChange={(e) => {
                  find(e.target.value)
                  move(0)
                }}
              />
              {offset > 0 && (
                <button onClick={() => move(offset - 6)}>上一组</button>
              )}
              {(media.view?.matches ?? 0) > offset + 6 && (
                <button onClick={() => move(offset + 6)}>下一组</button>
              )}
            </div>
            {section(
              '下一步',
              rows.filter((r) => r.title === '待办' && !r.done).map(excerpt),
            )}
            {section(
              '随手记下的事',
              rows
                .filter(
                  (r) => r.title !== '决定' && (r.title !== '待办' || r.done),
                )
                .map(excerpt),
            )}
            {section(
              '最近的工作记录',
              (recent.view?.items ?? [])
                .filter((r) => r.kind !== 'note')
                .map(excerpt),
            )}
            {notes.view &&
              recent.view &&
              !recent.view.total &&
              !assets.length && (
                <p>这七天没有记录。可按名称找回此前的项目素材。</p>
              )}
            <small>
              本机摘录 · 最近 100 条笔记与 40
              条动态，按发现时间计算。更改勾选后需重新润色。
            </small>
            {page.copy && <blockquote>{page.copy}</blockquote>}
            {selection.only.length > 0 && (
              <button
                className="link"
                disabled={busy}
                onClick={() => run(polish)}
              >
                按项目授权润色 · 先检查内容
              </button>
            )}
          </>
        )}
        <p role="status">
          {status || notes.error || recent.error || media.error}
        </p>
      </div>
      <div className="sheet-actions">
        {proof ? (
          <>
            <button disabled={busy} onClick={() => confirm(undefined)}>
              返回
            </button>
            <button
              className="primary"
              disabled={busy}
              onClick={() => run(polish)}
            >
              {busy ? '生成中…' : '确认生成'}
            </button>
          </>
        ) : preview ? (
          <>
            <button disabled={busy} onClick={() => review(false)}>
              继续编辑
            </button>
            <button
              disabled={busy || !book.length || tooLong}
              title="将当前作品集正文直接送到素序「墨写 MarkWrite」继续排版与导出"
              onClick={() =>
                run(async () => {
                  await invoke('open_suite_url', {
                    url: `markwrite://append?text=${encodeURIComponent(body)}&source=${encodeURIComponent('素序工作台')}`,
                  })
                  say('已请求在墨写中打开，请在墨写中确认')
                })
              }
            >
              送到墨写润色
            </button>
            <button
              disabled={busy || !book.length}
              title="无 Markdown 符号，直接粘贴到微信、企业微信、飞书或钉钉群聊"
              onClick={() => run(copyChatText)}
            >
              复制群聊纯文本
            </button>
            <button
              disabled={busy || !book.length}
              onClick={() => run(saveHtml)}
            >
              导出 HTML 汇报单
            </button>
            <button
              className="primary"
              disabled={busy || !book.length}
              onClick={() =>
                run(async () => {
                  say(
                    (await send<boolean>('portfolio', { body }))
                      ? '已导出 Markdown'
                      : '已取消保存',
                  )
                })
              }
            >
              导出 Markdown
            </button>
          </>
        ) : (
          <>
            <button
              aria-label="上个项目"
              disabled={!index || busy}
              onClick={() => flip(index - 1)}
            >
              <ChevronLeft size={15} />
            </button>
            <button
              aria-label="下个项目"
              disabled={index >= projects.length - 1 || busy}
              onClick={() => flip(index + 1)}
            >
              <ChevronRight size={15} />
            </button>
            <small className="grow">本页 {page.items.length} 项</small>
            <button
              disabled={!book.length || busy}
              className="primary proof"
              onClick={() => {
                say('')
                review(true)
              }}
            >
              预览 · {book.length} 个项目
            </button>
          </>
        )}
      </div>
      {source?.asset && (
        <Preview
          projects={projects}
          a={a}
          tick={tick}
          id={source.asset.id}
          changed={clear}
          close={() => show(undefined)}
        />
      )}
      {source?.entry && (
        <Detail
          projects={projects}
          row={source.entry}
          changed={clear}
          close={() => show(undefined)}
        />
      )}
    </Modal>
  )
}
