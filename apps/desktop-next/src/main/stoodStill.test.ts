import { describe, expect, it, vi } from 'vitest'
import { type Late, readLate, startClock } from '@shared/stoodStill'
import { busyIn, excused, lineOf } from './stoodStill'

vi.mock('electron', () => ({ ipcMain: {}, powerMonitor: {} }))
vi.mock('./security', () => ({ surfaceOf: () => 'app' }))

const late: Late = { who: 'page', ms: 22_024, until: 100_000, worked: 300, doing: 'scrolling' }

describe('a process that stood still', () => {
  it('is noticed by a clock that comes over 2 s late, once', () => {
    vi.useFakeTimers()
    let now = 0
    let worked = 0
    vi.spyOn(performance, 'now').mockImplementation(() => now)
    const seen: (number | null)[][] = []
    const again = startClock({ worked: () => worked, late: (ms, _until, worked) => seen.push([ms, worked]) })
    const tick = (ms: number) => {
      now += ms
      worked += 10
      vi.advanceTimersByTime(500)
    }
    tick(500)
    tick(2_400)
    expect(seen).toEqual([])
    tick(22_524)
    tick(500)
    expect(seen).toEqual([[22_024, 10]])
    // A time that does not count, such as a hidden page's.
    now += 60_000
    again()
    tick(500)
    expect(seen).toHaveLength(1)
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('gets a line that says how long, which one, on what, and whether it worked or waited', () => {
    expect(lineOf(late, 0.99)).toBe('the page stood still for over 22.0 s while the person scrolled; it had the processor for 0.3 s of it; the computer was 99% busy')
    expect(lineOf({ who: 'page', ms: 3_000, until: 1, worked: 2_900, doing: 'session', code: { script: 2_500, layout: 400, cause: 'message', place: 'index-Ab_1.js:120' } }, null)).toBe(
      'the page stood still for over 3.0 s as a session opened; it had the processor for 2.9 s of it; its code took 2.5 s and layout 0.4 s, the longest piece by messages from the engine or a server (index-Ab_1.js:120)',
    )
  })

  it('is not noted when the computer slept or the system asked something', () => {
    expect(excused(late, [{ from: 90_000, to: 95_000 }])).toBe(true)
    expect(excused(late, [{ from: 70_000, to: Infinity }])).toBe(true)
    expect(excused(late, [{ from: 10_000, to: 70_000 }, { from: 100_001, to: 100_002 }])).toBe(false)
  })

  it('knows how busy the computer was around it', () => {
    const looks = [
      { at: 60_000, idle: 0, all: 0 },
      { at: 70_000, idle: 80, all: 80 },
      { at: 101_000, idle: 90, all: 180 },
    ]
    expect(busyIn(late, looks)).toBe(0.9)
    expect(busyIn(late, [])).toBeNull()
  })

  it('takes only words of our own from a page', () => {
    const code = { script: 1, layout: 1, cause: 'timer', place: 'index-a.js:1' }
    expect(readLate({ ...late, code, title: 'My plan' })).toEqual({ ...late, code })
    expect(readLate({ ...late, code: { ...code, place: '/home/ana/secret.js:1' } })?.code?.place).toBeNull()
    expect(readLate({ ...late, code: { ...code, cause: 'My plan' } })).toEqual(late)
    for (const wrong of [null, 'x', { ...late, doing: 'reading My plan' }, { ...late, doing: 'toString' }, { ...late, who: 'main' }, { ...late, ms: 'x' }, { ...late, ms: 5 }]) expect(readLate(wrong)).toBeNull()
  })
})
