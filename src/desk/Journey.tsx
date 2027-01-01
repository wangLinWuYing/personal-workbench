import { useEffect, useState } from 'react'
import {
  ArrowUpRight,
  ChevronDown,
  FolderOpen,
  FolderPlus,
  MoonStar,
  Sunrise,
  Sunset,
  Sun,
} from 'lucide-react'
import { ResumeButton } from '../projects/ProjectPage'
import { appName, when, type Actions, type Project } from '../projects/model'
import { Week, useLocalClock } from '../memory/Week'
import { phase, scenes, type Scene } from '../memory/calendar'
import { NextStop } from './Ticket'
import { Railway } from './Railway'

import Folio from '../memory/Folio'
let sessionScene: Scene = 'auto'
export function Journey({
  projects,
  p,
  a,
  scope,
  choose,
  showWeek,
  ticket,
  handled,
  folioTick,
}: {
  projects: Project[]
  p?: Project
  a: Actions
  scope: string | null
  choose: () => void
  showWeek: boolean
  ticket?: import('../projects/model').TicketRequest
  handled: () => void
  folioTick?: number
}) {
  const [book, open] = useState<Date>()
  useEffect(() => {
    if (folioTick && folioTick > 0) open(new Date())
  }, [folioTick])
  const now = useLocalClock()
  const [mode, set] = useState<Scene>(sessionScene)
  const scene = mode === 'auto' ? phase(now.getHours()) : mode
  const Light = { mist: Sunrise, lake: Sun, glow: Sunset, stars: MoonStar }[
    scene
  ]
  const last = p?.details.last
  const subtitle = last
    ? '上次打开  ·  ' + when(last.at) + '  ·  ' + appName(last.target)
    : p?.details.config.root
  return (
    <div className="journey">
      <div className={'landscape ' + scene}>
        <Railway key={p?.id} />
        <div className="journey-copy">
          <div className="date-line">
            {now.toLocaleDateString('zh-CN', {
              month: 'long',
              day: 'numeric',
              weekday: 'long',
            })}
            {p && (
              <>
                <i />
                {scope ? '项目首页' : '当前项目'}
              </>
            )}
          </div>
          <div className="journey-title">
            <h1 className="truncate" title={p?.name}>
              {p?.name ?? '从一个文件夹开始'}
            </h1>
            {p && (
              <>
                <button
                  onClick={() => a.launch(p, { type: 'reveal' })}
                  title={p.details.config.root}
                  aria-label="打开主文件夹"
                  disabled={p.busy}
                >
                  <FolderOpen size={16} />
                </button>
                <button onClick={() => a.switchTo(p)}>
                  项目详情 <ArrowUpRight size={13} />
                </button>
              </>
            )}
          </div>
          <small className="truncate" title={subtitle}>
            {subtitle ?? '选择或拖入主文件夹，把应用、工程和素材放在一起。'}
          </small>
          {p ? (
            <ResumeButton p={p} a={a} />
          ) : (
            <button className="primary" onClick={choose}>
              <FolderPlus size={15} />
              选择主文件夹
            </button>
          )}
        </div>
        {p && (
          <NextStop
            requested={ticket?.project === p.id}
            requestedNote={ticket?.project === p.id ? ticket.note : undefined}
            handled={handled}
            key={p.id}
            p={p}
            a={a}
            now={now}
          />
        )}
        <label className="light-switch" title="切换风景 · 仅本次运行有效">
          <Light size={15} />
          {scenes[scene]}
          <ChevronDown size={12} />
          <select
            aria-label="切换风景"
            value={mode}
            onChange={(e) => {
              sessionScene = e.target.value as Scene
              set(sessionScene)
            }}
          >
            {Object.entries(scenes).map(([key, label]) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </select>
        </label>
      </div>
      {p && showWeek && (
        <Week
          browse={() => open(now)}
          now={now}
          scope={scope}
          choose={(date) => a.memory(scope, false, date)}
        />
      )}
      {book && (
        <Folio
          key={scope ?? 'all'}
          date={book}
          projects={scope ? projects.filter((x) => x.id === scope) : projects}
          a={a}
          close={() => open(undefined)}
        />
      )}
    </div>
  )
}
