// Synthetic IPC fixture used only by journey_macos.swift.
window.errors = []
window.onerror = (msg, src, l, c, e) => errors.push(msg + ':' + e?.stack)
window.onunhandledrejection = (e) => errors.push(String(e.reason))
const ts = Math.floor(Date.now() / 1000)
const ids = ['05', '07', '09', '06']
const projects = [
  '山海旅行手册',
  '一间小店 · 品牌设计',
  '个人工作台',
  '每周创作笔记',
].map((name, i) => {
  const target = { kind: 'root', app: '/Example/Sketch.app', path: '' }
  return {
    id: ids[i],
    revision: 1,
    name,
    title: ['插画与排版', '视觉设计', '日常开发', '写作'][i],
    labels: [
      ['Sketch', '插画', '参考图'],
      ['画板', '字体'],
      ['VS Code', '终端'],
      ['备忘录'],
    ][i],
    plans: [],
    at: ts - 1650 - i * 2500,
    applications: i ? [] : ['Sketch', 'Safari', '备忘录', '终端', '预览'],
    details: {
      config: {
        name,
        root: '/Example/' + name,
        resources: [],
        plans: [],
        next: null,
        mode: 'follow',
      },
      last: { at: ts - 1650, target },
      run: null,
    },
  }
})
let space = { active: '05', previous: '07', projects }
let moved = false
const files = ['群山分层.sketch', '湖畔草稿.pdf', '行程.md']
const entries = [
  '确认封面配色，下一步细化路线图',
  '增加深色版的店招图标',
  '修复项目切换时的焦点丢失',
].map((detail, i) => ({
  id: i + '',
  kind: i === 2 ? 'git' : 'note',
  title: ['待办', '笔记', '提交'][i],
  source: i === 2 ? 'live' : 'manual',
  detail,
  observed: ts - 2000 - i * 10000,
  project: ids[i],
}))
if (['folio', 'proof', 'longfolio'].includes(TEST))
  entries.push({
    ...entries[0],
    id: 'd',
    title: '决定',
    detail: '用靛青色印封面，山脊留白。',
  })
if (TEST === 'longfolio')
  entries[entries.length - 1].detail = '长文'.repeat(3100) + '末尾原文'
if (TEST === 'small')
  projects[1].name = '一间小店 · 品牌设计以及移动端产品工作流方案'.repeat(5)
if (TEST === 'empty') {
  space = { active: null, projects: [] }
  entries.length = files.length = 0
}
let tasks = [
  '校对旅行手册里的站点名称',
  '确认橱窗贴纸的打样尺寸',
  '完成跨项目切换测试',
  '和印厂核对用纸',
  '整理湖畔插画的分层文件',
  '交付深色版图标',
].map((detail, i) => ({
  entry: {
    ...entries[0],
    project: ids[i % 3],
    id: 'plan-' + i,
    detail,
    revision: 1,
    done: i === 5,
  },
  position: i < 3 ? null : i,
  planned: i === 3 ? ts - 90000 : ts,
  completed: i === 5 ? ts : null,
  pins: i === 4 ? 2 : 0,
}))
let seq = 0,
  calls = []
window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} }
window.__TAURI_INTERNALS__ = {
  metadata: {
    currentWindow: { label: 'main' },
    currentWebview: { label: 'main' },
  },
  transformCallback: () => ++seq,
  invoke: async (cmd, args = {}) => {
    calls.push([cmd, args])
    switch (cmd) {
      case 'consume_suite_route':
        return null
      case 'read_suite_digest':
        return {}
      case 'day_recap': {
        const q = args.query
        return tasks
          .filter(
            (t) =>
              (!q.project || t.entry.project === q.project) &&
              t.entry.detail.includes(q.search) &&
              t.position != null,
          )
          .map((t) => ({
            project: projects.find((p) => p.id === t.entry.project).name,
            detail: t.entry.detail,
            done: t.entry.done,
          }))
      }
      case 'day_plan': {
        const q = args.query
        const filtered = tasks.filter(
          (x) =>
            (!q.project || q.project === x.entry.project) &&
            x.entry.detail.includes(q.search),
        )
        const lane = (items) => ({ items, total: items.length, offset: 0 })
        return {
          inbox: lane(
            filtered.filter((x) => x.position == null && !x.entry.done),
          ),
          today: lane(
            filtered
              .filter((x) => x.position != null && !x.entry.done)
              .sort((a, b) => a.position - b.position),
          ),
          finished: lane(filtered.filter((x) => x.entry.done)),
        }
      }
      case 'arrange': {
        const c = args.change
        if (c.type === 'add') {
          if (
            calls.filter(([k, a]) => k === 'arrange' && a.change.type === 'add')
              .length === 1
          )
            throw Error('模拟保存失败')
          tasks.push({
            entry: {
              ...tasks[0].entry,
              project: c.project,
              detail: c.detail,
              id: 'fresh',
            },
            planned: ts,
            position: 55,
            pins: 0,
          })
        } else {
          tasks = tasks.map((t) =>
            t.entry.id === c.note
              ? {
                  ...t,
                  planned: ts,
                  position:
                    c.destination === 'inbox'
                      ? null
                      : c.destination === 'first'
                        ? -1
                        : 50,
                }
              : t,
          )
        }
        return
      }
      case 'ticket':
        if (TEST === 'handover') {
          return {
            options: [],
            messages: [],
            note: args.request.note,
            detail: '整理湖畔插画的分层文件',
            pins: [{ name: '湖畔分层.sketch', state: '可补开', key: 'cover' }],
          }
        }
        if (TEST === 'trips') {
          const old = args.request.note === 'before'
          return {
            options: [],
            messages: [],
            note: old ? 'before' : 'current',
            detail: old ? '画第一版' : '交付终稿',
            older: old ? null : 'before',
            newer: old ? 'current' : null,
            pins: [
              {
                name: old ? '草稿.pdf' : '终稿.pdf',
                state: '可补开',
                key: old ? 'a' : 'b',
              },
            ],
          }
        }
        if (TEST === 'reconnect') {
          const connected = calls.some(
            ([cmd, a]) => cmd === 'ticket' && a.request.type === 'reconnect',
          )
          return {
            options: [],
            note: 'todo',
            detail: '封面配色再校一遍。',
            messages: ['位置已更新'],
            pins: connected
              ? [
                  {
                    name: '暮色.pdf',
                    state: '可补开',
                    key: 'new',
                    changed: true,
                  },
                ]
              : [
                  {
                    name: '暮色.pdf',
                    state: '已移动',
                    key: 'old',
                    proposal: { path: '/旅途/终稿/暮色.pdf', key: 'new' },
                  },
                ],
          }
        }
        return {
          options: [{ name: '路线图.pdf', source: '项目素材', key: 'route' }],
          pins:
            TEST === 'ticket'
              ? [
                  { key: 'layout', name: '手册.indd', state: '已打开' },
                  { key: 'image', name: '小站.jpg', state: '离线或不可用' },
                  {
                    key: 'route',
                    name: '路线图.pdf',
                    state: '可补开',
                    changed: true,
                  },
                ]
              : [],
          note: TEST === 'ticket' ? 'abc' : null,
          detail: '先画第 12 页，再确认路线图。',
          messages: ['已打开'],
        }
      case 'read_drafts':
        return TEST === 'packed'
          ? [
              {
                project: '05',
                ticket: true,
                title: '待办',
                detail: '明早接着画',
                keys: ['route', 'expired'],
              },
            ]
          : []
      case 'write_draft':
        return null
      case 'focus_session': {
        const r = args.request
        const prev = space.focus
        if (r.type === 'fromTodo') {
          const item = tasks.find((t) => t.entry.id === r.note)?.entry
          if (
            !item ||
            item.project !== r.project ||
            item.revision !== r.revision
          )
            throw Error('wrong focus owner')
          space = {
            ...space,
            focus: {
              token: 'todo',
              project: r.project,
              task: item.detail,
              remaining: 1500,
              since: ts,
            },
          }
          return
        }
        if (r.type !== 'start' && (!prev || prev.token !== r.token))
          throw Error('stale timer')
        const focus =
          r.type === 'start'
            ? {
                token: 'running',
                project: r.project,
                task: r.task,
                remaining: 1500,
                since: ts - 40,
              }
            : r.type === 'pause'
              ? { ...prev, token: 'paused', remaining: 1453, since: null }
              : r.type === 'resume'
                ? { ...prev, token: 'completed', since: ts - 1500 }
                : undefined
        space = { ...space, focus }
        return
      }
      case 'snapshot':
        return {
          history: [],
          shortcut: true,
          windows: ['main'],
          workspace: space,
        }
      case 'desk_layout':
        return {
          mode: 'global',
          tiles: ['recent', 'memory', 'apps', 'assets', 'services']
            .filter((kind) => TEST !== 'hidden' || kind !== 'memory')
            .map((kind) => ({ kind, wide: kind === 'apps' })),
        }
      case 'center_read':
        return args.query.type === 'apps'
          ? []
          : {
              at: ts,
              items: [
                {
                  id: 'a',
                  name: '本地预览',
                  available: true,
                  live: true,
                  bytes: 49221632,
                  alerts: [],
                },
              ],
              cpu: 6.8,
              used: 6450000000,
              capacity: 16000000000,
            }
      case 'memory_week':
        assert(args.edges.length === 85, 'wrong week bounds')
        return Array.from({ length: 84 }, (_, i) =>
          i % 12 < 3 || i % 5 === 0 || i % 12 > 10 || i > 81
            ? 0
            : i >= 72
              ? i === 76 || i === 78 || i === 81
                ? 1
                : 0
              : Math.floor((((i + 3) * 23) % 19) / 2),
        )
      case 'memory_card':
        return {
          pending: 1,
          items: entries.filter(
            (e) => !args.project || e.project === args.project,
          ),
        }
      case 'memory_edit':
        if (calls.filter(([c]) => c === 'memory_edit').length === 1)
          throw Error('模拟写入失败')
        return null
      case 'memory_view':
        return {
          pending: 1,
          states: [],
          total: entries.filter(
            (e) => !args.query.project || e.project === args.query.project,
          ).length,
          items: entries
            .filter(
              (e) => !args.query.project || e.project === args.query.project,
            )
            .map((e) => ({ ...e, observed: args.query.from + 46000 })),
        }
      case 'open_suite_url':
        if (TEST !== 'suite') throw Error('unexpected external launch')
        if (calls.filter(([k]) => k === 'open_suite_url').length === 1)
          throw Error('没有安装日历')
        return
      case 'compare_backup': {
        if (calls.filter(([k]) => k === 'compare_backup').length === 1)
          throw Error('备份不完整')
        const current = {
          projects: 4,
          notes: 20,
          pending: 5,
          reports: 2,
          drafts: 3,
          scheduled: 2,
          focus: true,
        }
        return {
          current,
          saved: {
            ...current,
            scheduled: 0,
            drafts: 0,
            focus: false,
            notes: 12,
            pending: 4,
          },
          removed: 1,
          added: 1,
          examples: [projects[0].name],
        }
      }
      case 'backups':
        if (TEST === 'restore')
          return {
            items: [{ id: 'v7', kind: 'manual', at: ts, bytes: 69000 }],
            version: 7,
          }
        return { items: [], pending: null, version: 7 }
      case 'reports':
        if (args.command.type === 'portfolioHtml') return false
        if (args.command.type !== 'portfolio') throw Error('unexpected report')
        return true
      case 'placement': {
        const { action } = args.request
        if (action === 'apply' || action === 'undo') moved = action === 'apply'
        return {
          trusted: TEST !== 'denied',
          message: moved ? '已恢复，可在退出前撤销' : '已撤销',
          rows: ['手册.indd', '湖畔草稿.pdf', '地图'].map((name, i) => ({
            key: String(i),
            revision: '1',
            source: '日常排版',
            name,
            undo: moved && i < 2,
            frame:
              i === 2
                ? null
                : { x: i * 0.64, y: 0, w: i ? 0.36 : 0.64, h: 1, screen: 'A' },
          })),
        }
      }
      case 'media_item':
        return {
          id: args.id,
          projects: ['05', '07'],
          name: files[0],
          path: '/旅途/' + files[0],
          kind: 'SKETCH',
          modified: ts * 1000,
          bytes: 250000,
        }
      case 'media_usage':
        return [
          {
            id: '1',
            project: '05',
            ticket: true,
            detail: '第十二页还缺一段山路。',
          },
          {
            id: '2',
            project: '07',
            selected: !!args.mark,
            detail: '沿用手册里的群山轮廓。',
          },
        ]
      case 'media_views':
        return [
          [
            '最近的参考稿',
            {
              project: '05',
              smart: 'week',
              search: '稿',
              group: null,
              by: 'kind',
            },
          ],
        ]
      case 'media_view':
        return {
          matches: files.length,
          sources: [{ id: 'a', path: '/旅途', count: 3 }],
          groups: [
            {
              key: 'a',
              name: '参考稿',
              count: 3,
              bytes: 311100000,
              offline: 0,
            },
          ],
          items: files.map((name, i) => ({
            id: i + '',
            bytes: 30000,
            name,
            kind: ['SKETCH', 'PDF', 'MD'][i],
            projects: [],
          })),
          totals: { count: 123, bytes: 311100000 },
        }
      case 'select_project': {
        const prev = space.active
        space = { ...space, active: args.id, previous: prev }
        return prev
      }
      case 'plugin:event|listen':
        return ++seq
      case 'plugin:event|unlisten':
      case 'media_change':
      case 'app_icon':
      case 'media_file':
        return cmd === 'media_file' && args.action === 'preview'
          ? 'error:请在原应用内查看'
          : ''
      default:
        throw Error('unexpected ' + cmd)
    }
  },
}
const pause = (ms) => new Promise((r) => setTimeout(r, ms))
const find = (s) => document.querySelector(s)
const assert = (v, message) => {
  if (!v) throw Error(message)
}
async function ready() {
  for (let n = 0; n < 45 && !find('.landscape'); n++) await pause(20)
  const sel = find('.light-switch select')
  sel.value = SCENE
  sel.dispatchEvent(new Event('change', { bubbles: true }))
  await pause(120)
  assert(find('.landscape.' + SCENE), 'scene not applied')
  if (['focus', 'timer'].includes(TEST)) {
    const click = async (selector, text = '') => {
      const b = [...document.querySelectorAll(selector)].find((b) =>
        b.textContent.includes(text),
      )
      if (!b) throw Error('missing timer ' + selector + ' ' + text)
      b.click()
      await pause(120)
    }
    const modal = '.focus-dialog button'
    await click('.focus-trigger')
    const input = find('.focus-dialog input')
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      'value',
    ).set.call(input, '校对湖畔一章')
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await pause(50)
    await click(modal, '开始 25')
    await click(modal, '暂停计时')
    await click(modal, '收起')
    await click('.projects-nav button', projects[1].name)
    await click('.focus-trigger')
    assert(
      space.active === '07' &&
        find('.focus-owner').textContent.includes(projects[0].name) &&
        find('.minute-dial').textContent.includes('24:13') &&
        find('.focus-task').textContent === '校对湖畔一章',
      'lost focus owner',
    )
    assert(
      find('main>header').scrollWidth <= find('main>header').clientWidth + 1,
      'header overflow',
    )
    if (TEST === 'focus') {
      await click(modal, '回到项目')
      assert(space.active === '05', 'return to focus owner')
      await click('.focus-trigger')
      await click(modal, '放弃本次')
      await click(modal, '返回')
      await click(modal, '继续计时')
      await click(modal, '记入工作记忆')
      assert(
        !space.focus &&
          !find('.focus-dialog') &&
          calls
            .filter(([k]) => k === 'focus_session')
            .map(([, a]) => a.request.type)
            .join() === 'start,pause,resume,record',
        'incorrect timer controls',
      )
    }
    assert(
      !calls.some(([k]) => k === 'open_suite_url' || k === 'launch_project'),
      'timer external side effect',
    )
  }
  if (TEST === 'handover') {
    find('.today article:nth-child(2) .plan-focus').click()
    await pause(200)
    assert(
      space.active === '05' &&
        space.focus?.project === '07' &&
        space.focus.task.includes('插画') &&
        find('.plan-feedback').textContent.includes('已开始'),
      'focus must keep its owner without switching projects',
    )
    find('[title="打开这张车票"]').click()
    await pause(420)
    const read = calls.find(
      ([cmd, a]) => cmd === 'ticket' && a.request.type === 'read',
    )
    assert(
      space.active === '07' &&
        read?.[1].project === '07' &&
        read[1].request.note === 'plan-4' &&
        find('.saved-trip').innerText.includes('湖畔分层.sketch') &&
        !calls.some(
          ([k, a]) =>
            k === 'launch_project' ||
            (k === 'ticket' && a.request.type === 'open'),
        ),
      'did not open exact ticket safely',
    )
  }
  if (TEST === 'recap') {
    find('.plan-recap').click()
    await pause(120)
    const text = find('.recap textarea').value
    assert(
      text.includes('交付深色版图标') &&
        text.includes('印厂') &&
        !text.includes('站点名称') &&
        !text.includes('/Example/'),
      'recap scope',
    )
    assert(
      !calls.some(([k]) => k === 'open_suite_url'),
      'sent recap automatically',
    )
  }
  if (TEST === 'ink') {
    document.documentElement.dataset.theme = 'dark'
    document.documentElement.setAttribute('data-ink', '')
    await pause(50)
    assert(
      getComputedStyle(find('main>header h1')).color !== 'rgb(31, 48, 47)',
      'dark title contrast',
    )
  }
  if (TEST === 'compact') {
    find('.plan-tabs button').click()
    await pause(100)
    assert(
      getComputedStyle(find('.plan-lane.today')).display === 'none',
      'hidden column',
    )
    find('.plan-tabs button:nth-child(2)').click()
  }
  if (TEST === 'arrange') {
    const click = async (sel) => {
      find(sel).click()
      await pause(145)
    }
    await click('.inbox .plan-line button:last-child')
    assert(
      find('.today .lane-head small').textContent === '3',
      'schedule failed',
    )
    await click('.today article:nth-child(2) [title="排到最前"]')
    assert(find('.today .plan-text').innerText.includes('插画'), 'priority')
    await click('.today [title="移回待安排"]')
    await click('.plan-add')
    const el = find('.plan-compose textarea')
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      'value',
    ).set.call(el, '清点打样册')
    el.dispatchEvent(new Event('input', { bubbles: true }))
    await pause(40)
    await click('.plan-compose .primary')
    assert(
      el.value === '清点打样册' && find('.plan-compose [role=alert]'),
      'lost draft',
    )
    await click('.plan-compose .primary')
    assert(find('.today .lane-body').innerText.includes('清点打样册'), 'retry')
    await click('.plan-fold')
    assert(!find('.plan-columns'), 'collapse')
    await click('.plan-fold')
    const scope = find('.plan-tools select')
    scope.value = '07'
    scope.dispatchEvent(new Event('change', { bubbles: true }))
    await pause(140)
    assert(
      !find('.plan-columns').innerText.includes('清点打样册'),
      'leaked task',
    )
  }
  if (TEST === 'trips') {
    const click = async (sel, text = '') => {
      const button = [...document.querySelectorAll(sel)].find((b) =>
        b.textContent.includes(text),
      )
      if (!button || button.disabled) throw Error('missing trip ' + text)
      button.click()
      await pause(120)
    }
    await click('.ticket-link')
    await click('.saved-trip button', '更早一张')
    assert(
      find('.saved-trip').innerText.includes('草稿.pdf'),
      'wrong older trip',
    )
    await click('.fill-missing')
    const req = calls.find(
      ([k, a]) => k === 'ticket' && a.request.type === 'open',
    )[1].request
    assert(
      req.note === 'before' &&
        req.keys.join() === 'a' &&
        find('.saved-trip').innerText.includes('画第一版'),
      'lost selected trip',
    )
    await click('.saved-trip button', '更近一张')
    assert(
      find('.saved-trip').innerText.includes('终稿.pdf'),
      'wrong recent trip',
    )
  }
  if (TEST === 'restore') {
    ;[...document.querySelectorAll('.tools-nav button')]
      .find((b) => b.textContent.includes('窗口与权限'))
      .click()
    await pause(150)
    const click = async (label) => {
      const b = [...document.querySelectorAll('.backup-card button')].find(
        (b) => b.textContent.trim() === label,
      )
      if (!b) throw Error('no backup button ' + label)
      b.click()
      await pause(100)
    }
    await click('恢复')
    assert(
      find('.backup-confirm').innerText.includes('备份不完整') &&
        !find('.backup-confirm').innerText.includes('退出并在下次打开时恢复'),
      'failed preview still actionable',
    )
    await click('重新对比')
    assert(
      find('.backup-loss').innerText.includes(projects[0].name) &&
        find('.backup-confirm').innerText.includes(
          '3 份本机草稿和当前专注计时',
        ) &&
        find('.backup-totals').innerText.includes('12') &&
        find('.backup-totals tbody tr:first-child td:nth-child(5)')
          .textContent === '2' &&
        find('.backup-totals tbody tr:last-child td:nth-child(5)')
          .textContent === '0',
      'missing backup warning',
    )
    await click('取消')
    assert(
      !find('.backup-confirm') &&
        !calls.some(
          ([k, a]) => k === 'backups' && a.command.type === 'restore',
        ),
      'restored on cancel',
    )
    await click('恢复')
  }
  if (TEST === 'suite') {
    const sent = () =>
      calls.filter(([k]) => k === 'open_suite_url').map(([, a]) => a.url)
    const cal = 'calendartodo://today',
      clip = 'clipstack://pause?minutes=25'
    ;[...document.querySelectorAll('.tools-nav button')]
      .find((b) => b.textContent.includes('窗口与权限'))
      .click()
    await pause(140)
    assert(!sent().length, 'unrequested suite launch')
    find('.start-suite').click()
    await pause(120)
    assert(
      sent().join() === [cal, clip].join() &&
        find('.suite-results').innerText.includes('没有安装日历'),
      'partial failure',
    )
    find('.suite-results button').click()
    await pause(100)
    assert(
      sent().join() === [cal, clip, cal].join() &&
        !find('.suite-results button') &&
        find('.suite-results').children.length === 2,
      'duplicate retry',
    )
  }
  if (['folio', 'proof', 'longfolio'].includes(TEST)) {
    find('.browse-week').click()
    await pause(250)
    find('.folio-line input').click()
    find('.folio-art input').click()
    await pause(50)
    if (TEST === 'longfolio') {
      find('.proof').click()
      await pause(80)
      const direct = [...document.querySelectorAll('.folio button')].find((b) =>
        b.textContent.includes('送到墨写'),
      )
      assert(
        direct.disabled && document.body.innerText.includes('保留全文'),
        'silent truncation',
      )
      find('.folio .primary').click()
      await pause(100)
      assert(
        calls
          .filter(([k]) => k === 'reports')
          .at(-1)[1]
          .command.body.includes('末尾原文'),
        'missing tail',
      )
    }
    if (TEST === 'proof') {
      find('[aria-label="下个项目"]').click()
      await pause(230)
      find('.folio-art input').click()
      await pause(50)
      find('.proof').click()
      await pause(80)
      find('.exclude').click()
      await pause(80)
      const htmlButton = [...document.querySelectorAll('.folio button')].find(
        (b) => b.textContent.includes('导出 HTML'),
      )
      htmlButton.click()
      await pause(100)
      const html = calls.filter(([k]) => k === 'reports').at(-1)[1].command
      assert(
        html.type === 'portfolioHtml' &&
          html.pages.length === 2 &&
          html.pages.every(
            (p) =>
              p.items.length === 1 &&
              !('id' in p) &&
              Object.keys(p.items[0]).sort().join() === 'body,label',
          ) &&
          !/靛青|路线图|Example/.test(JSON.stringify(html.pages)),
        'unexpected HTML content',
      )
      assert(
        document.body.innerText.includes('已取消保存'),
        'missing cancellation',
      )
      find('.folio .primary').click()
      await pause(120)
      const body = calls.filter(([key]) => key === 'reports').at(-1)[1]
        .command.body
      assert(
        body.includes(projects[0].name) &&
          body.includes(projects[1].name) &&
          !body.includes('靛青') &&
          !body.includes('路线图') &&
          !body.includes('/Example/'),
        'scope leak',
      )
    }
  }
  if (TEST === 'place' || TEST === 'denied') {
    assert(
      !calls.some(([cmd]) => cmd === 'placement'),
      'layout read on startup',
    )
    find('.open-layout').click()
    await pause(150)
    assert(
      document.querySelectorAll('.place-map i').length === 2,
      'missing preview',
    )
    if (TEST === 'denied')
      assert(find('.restore-place').disabled, 'unexpected access')
    else {
      find('.restore-place').click()
      await pause(150)
      assert(moved && find('.undo-place'), 'undo missing')
      find('.undo-place').click()
      await pause(150)
      assert(!moved && !find('.undo-place'), 'undo failed')
      find('.restore-place').click()
      await pause(100)
      assert(
        calls
          .filter(([cmd]) => cmd === 'placement')
          .every(([, args]) => args.project === ids[0]),
        'wrong project',
      )
    }
  }
  if (TEST === 'views') {
    const library = Array.from(document.querySelectorAll('nav button')).find(
      (b) => b.textContent.includes('素材库'),
    )
    library.click()
    await pause(250)
    find('.media-views span button').click()
    await pause(320)
    const q = calls.filter(([cmd]) => cmd === 'media_view').at(-1)[1].query
    assert(
      q.project === '05' &&
        q.search === '稿' &&
        q.by === 'kind' &&
        q.smart === 'week',
      'lost view scope',
    )
  }
  if (TEST === 'art') {
    find('.media-tile').click()
    await pause(200)
    find('.usage details summary').click()
    find('.usage input').click()
    await pause(150)
    assert(
      document.querySelectorAll('.usage article').length === 2 &&
        find('.usage').innerText.includes('决定沿用'),
      'missing reference',
    )
    find('.usage details summary').click()
    find('.usage').scrollIntoView({ block: 'nearest' })
  }
  if (TEST === 'empty' || TEST === 'hidden') {
    assert(
      !find('.week') && !calls.some((x) => x[0] === 'memory_week'),
      'hidden history read',
    )
  }
  if (TEST === 'reconnect') {
    find('.ticket-link').click()
    await pause(160)
    assert(
      find('.reconnect').innerText.includes('终稿') && !find('.fill-missing'),
      'implicit reconnect',
    )
    find('.reconnect button').click()
    await pause(200)
    const req = calls.filter(([c]) => c === 'ticket').map(([, a]) => a.request)
    assert(
      req.some(
        (r) =>
          r.type === 'reconnect' &&
          r.key === 'old' &&
          r.note === 'todo' &&
          r.replacement === 'new',
      ) && !req.some((r) => r.type === 'open'),
      'unexpected launch',
    )
    assert(find('.fill-missing') && !find('.reconnect'), 'stale proposal')
  }
  if (TEST === 'packed') {
    const click = async (selector) => {
      find(selector).click()
      await pause(100)
    }
    await click('.ticket-link')
    assert(
      find('dialog textarea').value === '明早接着画' &&
        find('.carry [role=alert]'),
      'rehydrate stale draft',
    )
    await click('.carry [role=alert] button')
    await click('.carry summary')
    assert(find('.carry-list input').checked, 'lost valid selection')
    await click('dialog .sheet-title button')
    await click('.projects-nav button:nth-child(2)')
    await click('.ticket-link')
    await click('.carry summary')
    assert(
      !find('.carry-list input').checked && !find('dialog textarea').value,
      'leaked choices',
    )
    await click('.carry-list input')
    const saved = calls.filter(([c]) => c === 'write_draft').at(-1)[1].draft
    assert(
      saved.project === '07' && !saved.detail && saved.keys.join() === 'route',
      'attachment-only persistence',
    )
    await click('.carry-list input')
    await click('dialog .sheet-title button')
    await click('.projects-nav button')
    await click('.ticket-link')
    await click('.carry summary')
    assert(
      find('.carry-list input').checked && !find('.carry [role=alert]'),
      'lost choice on return',
    )
    await click('dialog .primary')
    const submitted = calls
      .filter(([c, args]) => c === 'ticket' && args.request.type === 'save')
      .at(-1)[1]
    assert(
      submitted.project === '05' && submitted.request.keys.join() === 'route',
      'stale choice submitted',
    )
    await click('.ticket-link')
    assert(
      !find('.carry-list input').checked && !find('dialog textarea').value,
      'submitted choices retained',
    )
  }
  if (TEST === 'ticket' || TEST === 'draft') {
    const click = async (s) => {
      find(s).click()
      await pause(48)
    }
    const type = async (text) => {
      const el = find('dialog textarea')
      Object.getOwnPropertyDescriptor(
        HTMLTextAreaElement.prototype,
        'value',
      ).set.call(el, text)
      el.dispatchEvent(new Event('input', { bubbles: true }))
      await pause(20)
    }
    const close = 'dialog .sheet-title button'
    await click('.note-trigger')
    await type('独立笔记')
    await click(close)
    await click('.ticket-link')
    assert(
      find('dialog textarea').value === '',
      'quick note leaked into ticket',
    )
    const task = '从第 12 页接着画，补上湖边的小站和指路牌。'
    await type(task)
    if (TEST === 'draft') {
      await click(close)
      await click('.projects-nav button:nth-child(2)')
      await click('.ticket-link')
      assert(find('dialog textarea').value === '', 'A leaked into B')
      await type('项目二')
      await click(close)
      await click('.projects-nav button')
      await click('.ticket-link')
      assert(find('dialog textarea').value === task, 'lost A')
      await click('dialog .primary')
      assert(
        find('dialog [role="alert"]') && find('dialog textarea').value === task,
        'lost failed write',
      )
      await click('dialog .primary')
      const edits = calls.filter(([c]) => c === 'memory_edit')
      assert(
        !find('dialog') &&
          edits.length === 2 &&
          edits.every(
            ([, a]) =>
              a.edit.project === '05' &&
              a.edit.title === '待办' &&
              a.edit.detail === task,
          ),
        'wrong save',
      )
      await click('.note-trigger')
      assert(find('dialog textarea').value === '独立笔记', 'lost note')
      await click(close)
      await click('.ticket-link')
      assert(find('dialog textarea').value === '', 'saved draft not cleared')
      await click(close)
      await click('.projects-nav button:nth-child(2)')
      await click('.ticket-link')
      assert(find('dialog textarea').value === '项目二', 'lost B')
      assert(
        getComputedStyle(find('.ticket .primary')).color ===
          'rgb(255, 255, 255)',
        'night text contrast',
      )
    }
  }
  if (TEST === 'small' || TEST === 'switch') {
    find('.projects-nav button:nth-child(2)').click()
    await pause(100)
    assert(find('.journey-title h1').textContent === projects[1].name, 'scope')
  }
  if (TEST === 'switch' || TEST === 'memory') {
    const day = find('.week button:nth-child(4)')
    const key = day.title.split(' ')[0]
    day.click()
    await pause(180)
    const q = calls.filter((x) => x[0] === 'memory_view').at(-1)[1].query
    assert(q.project === (TEST === 'switch' ? '07' : null), 'wrong scope')
    assert(
      q.from === Date.parse(key + 'T00:00:00') / 1000 && q.until > q.from,
      'wrong day',
    )
    assert(find('.week [aria-pressed="true"]').title.startsWith(key), 'active')
    find('.week > button:last-child').click()
    await pause(110)
    assert(
      find('.memo-day input').value ===
        find('.week > button:last-child').title.split(' ')[0],
      'next date',
    )
    assert(
      find('.week [aria-pressed="true"]').title.startsWith(
        find('.memo-day input').value,
      ),
      'mismatch',
    )
    if (TEST === 'switch') {
      find('.return-project').click()
      await pause(130)
      assert(
        find('.journey-title h1').textContent === projects[1].name,
        'return',
      )
      assert(!calls.some((x) => x[0] === 'launch_project'), 'launched')
    }
  }
  assert(
    find('.content').scrollWidth <= find('.content').clientWidth + 1,
    'overflow',
  )
  window.testStatus = 'ok'
}
addEventListener('load', ready)
