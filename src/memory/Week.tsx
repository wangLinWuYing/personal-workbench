import { useEffect, useState } from 'react'
import { ChartNoAxesColumn } from 'lucide-react'
import { onResume } from '../resume'
import { localDate, nextChange, weekEnding } from './calendar'
import { useWeek } from './model'

export function useLocalClock() {
  const [now, set] = useState(() => new Date())
  useEffect(() => {
    let timer: number | undefined
    const sync = () => {
      window.clearTimeout(timer)
      const time = new Date()
      set(time)
      if (!document.hidden)
        timer = window.setTimeout(sync, nextChange(time) + 50)
    }
    sync()
    const stop = onResume(sync)
    document.addEventListener('visibilitychange', sync)
    window.addEventListener('focus', sync)
    return () => {
      window.clearTimeout(timer)
      stop()
      window.removeEventListener('focus', sync)
      document.removeEventListener('visibilitychange', sync)
    }
  }, [])
  return now
}

const sum = (v: number[]) => v.reduce((a, b) => a + b, 0)
export function Week({
  now,
  scope,
  selected,
  browse,
  choose,
}: {
  now: Date
  scope: string | null
  selected?: string
  browse?: () => void
  choose: (date: string) => void
}) {
  const { days, edges } = weekEnding(now)
  const { view, error } = useWeek(scope, edges)
  const peak = Math.max(1, ...(view ?? []))
  return (
    <section
      className="week"
      aria-label={scope ? '项目七日足迹' : '全部项目七日足迹'}
    >
      <div
        title={error || '按发现时间统计，每格两小时。选择日期查看当天记录。'}
      >
        {browse ? (
          <button
            style={{ padding: 0, color: 'var(--accent)', fontWeight: 600 }}
            className="browse-week"
            title="七日足迹 · 翻看作品集"
            onClick={browse}
          >
            七日作品集 ↗
          </button>
        ) : (
          <b>
            <ChartNoAxesColumn size={15} />
            七日足迹
          </b>
        )}
        <small>
          {error
            ? '读取失败'
            : view
              ? (scope ? '本项目' : '全部') + ' · ' + sum(view) + ' 条'
              : '读取中…'}
        </small>
      </div>
      {days.map((d, i) => {
        const key = localDate(d)
        const slots = view?.slice(i * 12, i * 12 + 12)
        const count = slots ? sum(slots) : undefined
        const label =
          i === 6
            ? '今天'
            : i === 5
              ? '昨天'
              : '周' + '日一二三四五六'[d.getDay()]
        const caption =
          key +
          ' · ' +
          label +
          (count !== undefined ? ' · ' + count + ' 条记录' : '') +
          ' · 查看当天时间线'
        return (
          <button
            key={key}
            title={caption}
            aria-label={caption}
            className={i === 6 ? 'today' : ''}
            aria-pressed={selected === undefined ? undefined : key === selected}
            onClick={() => choose(key)}
          >
            <span>
              {label}
              <small>{count !== undefined ? count + ' 条' : '–'}</small>
            </span>
            <span className="bars" aria-hidden="true">
              {slots?.map((n, j) => (
                <i
                  key={j}
                  style={
                    n
                      ? {
                          height:
                            4 +
                            Math.round((13 * Math.log1p(n)) / Math.log1p(peak)),
                          background: 'currentColor',
                        }
                      : undefined
                  }
                />
              ))}
            </span>
          </button>
        )
      })}
    </section>
  )
}
