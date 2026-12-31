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
if (TEST === 'folio' || TEST === 'proof')
  entries.push({
    ...entries[0],
    id: 'd',
    title: '决定',
    detail: '用靛青色印封面，山脊留白。',
  })
if (TEST === 'small')
  projects[1].name = '一间小店 · 品牌设计以及移动端产品工作流方案'.repeat(5)
if (TEST === 'empty') {
  space = { active: null, projects: [] }
  entries.length = files.length = 0
}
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
      case 'ticket':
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
        return []
      case 'write_draft':
        return null
      case 'snapshot':
        return { shortcut: true, windows: ['main'], workspace: space }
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
      case 'reports':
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
  if (TEST === 'folio' || TEST === 'proof') {
    find('.browse-week').click()
    await pause(250)
    find('.folio-line input').click()
    find('.folio-art input').click()
    await pause(50)
    if (TEST === 'proof') {
      find('[aria-label="下个项目"]').click()
      await pause(230)
      find('.folio-art input').click()
      await pause(50)
      find('.proof').click()
      await pause(80)
      find('.exclude').click()
      await pause(80)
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
