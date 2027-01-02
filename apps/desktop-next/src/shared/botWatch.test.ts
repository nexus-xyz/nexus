import { describe, expect, it, vi } from 'vitest'
import type { BotsNews } from '@shared/botNews'
import { readBot, readRun } from '@shared/rest/bots/calls'
import type { Bot, NewBotProposal, Proposal, Run } from '@shared/rest/bots'
import { BotWatch, type BotReads, IDLE_MS, MADE_MS, QUIET_MS, READS_PER_LOOK, REST_MS, TICK_MS, WAIT_MS } from './botWatch'

const bot = (id: string, over: object = {}) => readBot({ id, name: `Bot ${id}`, kind: 'custom', ownerKind: 'person', ...over })!
const run = (id: string, status: string, over: object = {}) => readRun({ id, status, ...over })!
const refused = (status: number) => Object.assign(new Error('no'), { status })

/** A clock that moves by hand. `waits`: what the watch asked to be woken after. */
function clock() {
  const state = { at: 1_000_000, waits: [] as number[] }
  return { state, clock: { now: () => state.at, later: (_run: () => void, ms: number) => (state.waits.push(ms), () => {}) } }
}

function watch(reads: Partial<BotReads> & Pick<BotReads, 'list'>) {
  const told: BotsNews[] = []
  const { state, clock: time } = clock()
  const full: BotReads = { runs: async () => [], proposals: async () => [], newProposals: async () => [], ...reads }
  const one = new BotWatch((news) => told.push(news), undefined, time)
  one.turnTo(full)
  return { one, told, state, reads: full }
}

describe('the watch of the bots', () => {
  it('says which bots wait on the person, and what their newest run asks', async () => {
    const runs: Record<string, Run[]> = { a: [run('r1', 'needs_decision', { outcomeLine: 'Merge the fix?' })], b: [run('r2', 'failed', { outcomeLine: 'Tests broke' })], c: [run('r3', 'done')] }
    const { one } = watch({ list: async () => [bot('a'), bot('b', { ownerKind: 'company' }), bot('c')], runs: async (id) => runs[id]! })
    await one.look()
    expect(one.now()).toEqual({
      loaded: true,
      bots: [
        { id: 'a', name: 'Bot a', avatar: '', company: false, status: 'you', asks: [{ id: 'run:r1', kind: 'decision', summary: 'Merge the fix?' }], error: null },
        { id: 'b', name: 'Bot b', avatar: '', company: true, status: 'failed', asks: [], error: 'Tests broke' },
        { id: 'c', name: 'Bot c', avatar: '', company: false, status: 'idle', asks: [], error: null },
      ],
    })
  })

  it('asks for open setup proposals and for new bots that a bot proposed', async () => {
    const setup = [{ id: 'p1', state: 'open', outdated: false }, { id: 'p2', state: 'open', outdated: true }, { id: 'p3', state: 'accepted', outdated: false }] as Proposal[]
    const made = [{ id: 'n1', from: 'a', state: 'open', name: 'Triage' }, { id: 'n2', from: 'a', state: 'rejected', name: 'Old' }] as NewBotProposal[]
    const { one } = watch({ list: async () => [bot('a')], proposals: async () => setup, newProposals: async () => made })
    await one.look()
    expect(one.now().bots[0]!.asks.map(({ id }) => id)).toEqual(['setup:p1', 'new:n1'])
  })

  it('keeps what it knew of a bot when a read fails, so a question does not come and go', async () => {
    let broken = false
    const { one, state } = watch({
      list: async () => [bot('a')],
      runs: async () => {
        if (broken) throw refused(502)
        return [run('r1', 'needs_decision')]
      },
      newProposals: async () => {
        if (broken) throw refused(502)
        return [{ id: 'n1', from: 'a', state: 'open', name: 'Triage' }] as NewBotProposal[]
      },
    })
    await one.look()
    broken = true
    state.at += MADE_MS
    await one.look()
    expect(one.now().bots[0]!.asks.map(({ id }) => id)).toEqual(['run:r1', 'new:n1'])
  })

  it('looks often only while a bot works, and reads the list and the new bots seldom while none does', async () => {
    let status = 'done'
    const list = vi.fn(async () => [bot('a')])
    const newProposals = vi.fn(async () => [])
    const { one, state } = watch({ list, runs: async () => [run('r1', status)], newProposals })
    await one.look()
    expect(state.waits.at(-1)).toBe(IDLE_MS)
    state.at += IDLE_MS - 1
    await one.look()
    expect([list.mock.calls.length, newProposals.mock.calls.length]).toEqual([1, 1])
    status = 'needs_decision'
    state.at += QUIET_MS
    await one.look()
    expect(state.waits.at(-1)).toBe(WAIT_MS)
    status = 'running'
    state.at += WAIT_MS
    await one.look()
    expect(state.waits.at(-1)).toBe(TICK_MS)
    state.at += TICK_MS
    await one.look()
    expect(newProposals).toHaveBeenCalledTimes(2)
  })

  it('takes what a window read in place of its own read, and tells it at once', async () => {
    const list = vi.fn(async () => [bot('a')])
    const runs = vi.fn(async () => [run('r1', 'done')])
    const { one, state, told } = watch({ list, runs })
    await one.look()
    state.at += IDLE_MS
    one.heard('bots.list', undefined, [bot('a'), bot('b')])
    one.heard('bots.runs', { bot: 'b', limit: 5 }, { runs: [run('r2', 'needs_decision', { outcomeLine: 'Ship it?' })] })
    one.heard('bots.runs', { bot: 'a', limit: 5, before: 'x' }, { runs: [run('old', 'needs_decision')] })
    expect(told.at(-1)!.bots.map(({ id, status }) => `${id} ${status}`)).toEqual(['a idle', 'b you'])
    list.mockClear()
    runs.mockClear()
    await one.look()
    expect([list.mock.calls.length, runs.mock.calls.length]).toEqual([0, 0])
  })

  it('reads a bot that works or waits each time, and a quiet one seldom', async () => {
    const runs = vi.fn(async (id: string) => (id === 'busy' ? [run('r1', 'running')] : [run('r2', 'done')]))
    const { one, state } = watch({ list: async () => [bot('busy'), bot('quiet')], runs })
    await one.look()
    runs.mockClear()
    state.at += TICK_MS
    await one.look()
    expect(runs.mock.calls.map(([id]) => id)).toEqual(['busy'])
    runs.mockClear()
    state.at += QUIET_MS
    await one.look()
    expect(runs.mock.calls.map(([id]) => id).sort()).toEqual(['busy', 'quiet'])
  })

  it('reads many bots in turns, the longest unread first', async () => {
    const many = Array.from({ length: READS_PER_LOOK + 3 }, (_, n) => bot(`${n}`))
    const runs = vi.fn(async (_id: string) => [run('r', 'running')])
    const { one, state } = watch({ list: async () => many, runs })
    await one.look()
    expect(runs).toHaveBeenCalledTimes(READS_PER_LOOK)
    runs.mockClear()
    state.at += TICK_MS
    await one.look()
    expect(runs.mock.calls.slice(0, 3).map(([id]) => id)).toEqual(['12', '13', '14'])
  })

  it('waits longer after each failed look, and long where bots are off', async () => {
    let answer: Error | undefined = refused(503)
    const { one, state, told } = watch({ list: async () => (answer ? Promise.reject(answer) : [bot('a')]) })
    await one.look()
    await one.look()
    expect(state.waits.slice(-2)).toEqual([TICK_MS * 2, TICK_MS * 4])
    expect(told.at(-1)).toEqual({ loaded: false, bots: [] })
    answer = refused(404)
    await one.look()
    expect(state.waits.at(-1)).toBe(REST_MS)
    expect(told.at(-1)).toEqual({ loaded: true, bots: [] })
    answer = undefined
    await one.look()
    expect(state.waits.at(-1)).toBe(IDLE_MS)
  })

  it('forgets the person before at once, and tells nothing of a look that was theirs', async () => {
    let answer!: (bots: Bot[]) => void
    const { one, told } = watch({ list: () => new Promise((resolve) => (answer = resolve)) })
    const looking = one.look()
    one.turnTo(undefined)
    answer([bot('a')])
    await looking
    expect(told.at(-1)).toEqual({ loaded: false, bots: [] })
    expect(one.now().loaded).toBe(false)
  })

  it('tells only what changed', async () => {
    const { one, told } = watch({ list: async () => [bot('a')] })
    await one.look()
    const before = told.length
    await one.look()
    expect(told).toHaveLength(before)
  })
})
