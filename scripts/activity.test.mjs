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
