import { useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ArrowUpRight, BookOpen, Timer } from 'lucide-react'
import { Card, Row } from './ui'
import './suite.css'

type Step = { name: string; url: string }
type Receipt = Step & { error?: string; pending?: boolean }
const apps = [
  { name: 'ClipStack', url: 'clipstack://open' },
  { name: 'CalendarTodo', url: 'calendartodo://today' },
  { name: '墨写 MarkWrite', url: 'markwrite://focus?enabled=0' },
  { name: '素时账本', url: 'activitylogger://dashboard' },
]
const focus = [
  { name: '查看今日日程', url: 'calendartodo://today' },
  { name: '暂停剪贴板 25 分钟', url: 'clipstack://pause?minutes=25' },
]
const presets = [
  { name: '写作者', url: 'activitylogger://preset?mode=writer' },
  { name: '上班族', url: 'activitylogger://preset?mode=office' },
  { name: '安静单品', url: 'activitylogger://preset?mode=quiet' },
]

export function Suite({ project }: { project: string }) {
  const [results, setResults] = useState<Receipt[]>([])
  const busy = results.some((r) => r.pending)
  async function run(steps: Step[], retry = false) {
    if (busy) return
    const urls = steps.map((s) => s.url)
    setResults(
      (retry ? results : steps).map((s) =>
        urls.includes(s.url) ? { ...s, pending: true, error: undefined } : s,
      ),
    )
    for (const step of steps) {
      let error: string | undefined
      try {
        await invoke('open_suite_url', { url: step.url })
      } catch (e) {
        error = String(e) || '无法打开应用'
      }
      setResults((prev) =>
        prev.map((s) => (s.url === step.url ? { ...step, error } : s)),
      )
    }
  }
  return (
    <Card title="素序联动" style="suite">
      <div className="buttons">
        {apps.map((step) => (
          <button key={step.url} disabled={busy} onClick={() => run([step])}>
            {step.name}
            <ArrowUpRight size={13} />
          </button>
        ))}
      </div>
      <Row
        icon={Timer}
        title="专注 25 分钟"
        desc="打开今日日程，请 ClipStack 暂停记录剪贴板。"
        extra={
          <button
            className="primary start-suite"
            disabled={busy}
            onClick={() => run(focus)}
          >
            联动两项
          </button>
        }
      />
      <Row
        icon={BookOpen}
        title="手动记时"
        desc={'只将项目名「' + project + '」和时长发给素时账本。'}
        extra={
          <button
            disabled={busy}
            onClick={() =>
              run([
                {
                  name: '素时账本 · ' + project + ' · 25 分钟',
                  url:
                    'activitylogger://log?project=' +
                    encodeURIComponent(project) +
                    '&minutes=25',
                },
              ])
            }
          >
            记 25 分钟
          </button>
        }
      />
      <div className="buttons">
        <small>通过素时账本切换场景</small>
        {presets.map((step) => (
          <button key={step.url} disabled={busy} onClick={() => run([step])}>
            {step.name}
          </button>
        ))}
      </div>
      <div role="status" className="suite-results">
        {results.map((r) => (
          <div key={r.url}>
            <span>{r.name}</span>
            {r.error ? (
              <>
                <small className="danger">{r.error}</small>
                <button
                  disabled={busy}
                  aria-label={'重试' + r.name}
                  onClick={() => run([r], true)}
                >
                  重试
                </button>
              </>
            ) : (
              <small>{r.pending ? '正在请求…' : '已交给系统打开'}</small>
            )}
          </div>
        ))}
      </div>
      <p className="hint">请在对应应用中确认结果。联动应用需单独安装。</p>
    </Card>
  )
}
