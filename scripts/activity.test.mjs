import assert from 'node:assert/strict'
import test from 'node:test'
import { ScanSchedule } from '../src/desk/scanSchedule.ts'
import { onResume, presented } from '../src/resume.ts'

test('24h hidden, native show before visibility, then 1,000 focus signals', () => {
  const schedule = new ScanSchedule(0)
  assert.deepEqual(schedule.step(0, true), { scan: false, delay: 700 })
  assert.equal(schedule.step(700, true).scan, true)
  for (let t = 1000; t <= 86400000; t += 1000)
    assert.deepEqual(schedule.step(t, false), { scan: false })
  assert.deepEqual(schedule.step(86400000, false, true), {
    scan: true,
    delay: undefined,
  })
  for (let t = 0; t < 1000; t++)
    assert.deepEqual(schedule.step(86400000 + t, true, true), {
      scan: false,
      delay: 60000 - t,
    })
  assert.equal(schedule.step(86460000, true).scan, true)
})

test('pause suppresses even native shows; explicit resume catches up once', () => {
  const schedule = new ScanSchedule(0)
  schedule.toggle(100)
  for (let t = 1000; t < 3600000; t += 1000)
    assert.deepEqual(schedule.step(t, true, true), { scan: false })
  schedule.toggle(3600000)
  assert.deepEqual(schedule.step(3600000, true), { scan: true, delay: 60000 })
  assert.equal(schedule.step(3600001, true).scan, false)
  // Wall clock adjustment must not postpone a scan indefinitely.
  assert.deepEqual(schedule.step(500, true), { scan: true, delay: 60000 })
})

test('a destroyed reader receives no more native resume signals', () => {
  let calls = 0
  for (let i = 0; i < 10000; i++) {
    const stop = onResume(() => calls++)
    presented()
    stop()
  }
  presented()
  assert.equal(calls, 10000)
})

import {
  localDate,
  weekEnding,
  nextChange,
  phase,
} from '../src/memory/calendar.ts'

test('local calendar crosses DST, leap days and New Year without leaking records', () => {
  const tz = process.env.TZ
  try {
    process.env.TZ = 'America/New_York'
    for (const [day, hours] of [
      ['2026-03-09', 23],
      ['2026-11-02', 25],
      ['2024-03-01', 24],
    ]) {
      const { days, edges } = weekEnding(new Date(day + 'T22:20:00'))
      assert.equal(edges.length, 85)
      assert.equal(edges[72] - edges[60], hours * 3600)
      assert.equal(localDate(days[6]), day)
      if (day === '2024-03-01') assert.equal(localDate(days[5]), '2024-02-29')
      days.forEach((d, i) => assert.equal(d.getTime() / 1000, edges[i * 12]))
      assert.ok(edges.every((v, i) => !i || v > edges[i - 1]))
    }
    process.env.TZ = 'Asia/Shanghai'
    const now = new Date('2027-01-01T00:10:00')
    assert.equal(localDate(weekEnding(now).days[5]), '2026-12-31')
    assert.equal(nextChange(now), 290 * 60000)
    assert.equal(nextChange(new Date('2026-12-31T23:59:59')), 1000)
    assert.deepEqual([4, 5, 10, 17, 20].map(phase), [
      'stars',
      'mist',
      'lake',
      'glow',
      'stars',
    ])
  } finally {
    if (tz === undefined) delete process.env.TZ
    else process.env.TZ = tz
  }
})
