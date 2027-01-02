import { describe, expect, it, vi } from 'vitest'
import type { BotNews, BotsNews } from '@shared/botNews'
import { USUAL } from './prefs'
import { BotMoments, botWanted, botWords } from './bot-rules'

vi.mock('electron', () => ({ app: { getPath: () => '/nowhere' } }))

const bot = (over: Partial<BotNews> = {}): BotNews => ({ id: 'a', name: 'Fix CI', avatar: '', company: false, status: 'idle', asks: [], error: null, ...over })
const list = (...bots: BotNews[]): BotsNews => ({ loaded: true, bots })
const waits = (id = 'run:r1', summary = 'Merge it?') => bot({ status: 'you', asks: [{ id, kind: 'decision', summary }] })

describe('what the bots tell', () => {
  it('tells nothing of the first list: the badge and the sidebar show what waited before', () => {
    const moments = new BotMoments()
    expect(moments.read(list(waits()), 'p')).toEqual([])
  })

  it('tells of each new question once, and of a run that newly failed', () => {
    const moments = new BotMoments()
    moments.read(list(bot({ status: 'running' })), 'p')
    expect(moments.read(list(waits()), 'p').map(({ kind }) => kind)).toEqual(['botNeedsYou'])
    expect(moments.read(list(waits()), 'p')).toEqual([])
    expect(moments.read(list(bot({ status: 'failed', error: 'boom' })), 'p').map(({ kind }) => kind)).toEqual(['botFailed'])
    expect(moments.read(list(bot({ status: 'failed', error: 'boom' })), 'p')).toEqual([])
  })

  it('tells nothing while the list is not read, and keeps what it knew', () => {
    const moments = new BotMoments()
    moments.read(list(waits()), 'p')
    expect(moments.read({ loaded: false, bots: [] }, 'p')).toEqual([])
    expect(moments.read(list(waits()), 'p')).toEqual([])
    expect(moments.waits('a', 'run:r1')).toBe(true)
  })

  it('starts over for another person', () => {
    const moments = new BotMoments()
    moments.read(list(bot()), 'p')
    expect(moments.read(list(waits()), 'q')).toEqual([])
  })

  it('knows when a question no longer waits', () => {
    const moments = new BotMoments()
    moments.read(list(waits()), 'p')
    moments.read(list(bot()), 'p')
    expect(moments.waits('a', 'run:r1')).toBe(false)
  })
})

describe('whether the person wants to hear it', () => {
  const needs = { kind: 'botNeedsYou', bot: waits(), ask: waits().asks[0]! } as const
  const failed = { kind: 'botFailed', bot: bot({ status: 'failed' }) } as const
  it('follows the bot switch, the kinds, the pause and the mute', () => {
    const prefs = USUAL.notify
    expect(botWanted(needs, prefs, 0)).toBe(true)
    expect(botWanted(needs, { ...prefs, bots: false }, 0)).toBe(false)
    expect(botWanted(needs, { ...prefs, needsYou: false }, 0)).toBe(false)
    expect(botWanted(needs, { ...prefs, pausedUntil: 10 }, 0)).toBe(false)
    // A muted bot still asks.
    expect(botWanted(needs, { ...prefs, muted: ['a'] }, 0)).toBe(true)
    expect(botWanted(failed, { ...prefs, muted: ['a'] }, 0)).toBe(false)
    expect(botWanted(failed, { ...prefs, failed: false }, 0)).toBe(false)
  })
})

describe('the words', () => {
  it('say what the bot asks, or a plain line when it says nothing', () => {
    expect(botWords({ kind: 'botNeedsYou', bot: waits(), ask: waits().asks[0]! })).toEqual({ title: 'Fix CI', body: 'Merge it?' })
    const quiet = waits('run:r1', '')
    expect(botWords({ kind: 'botNeedsYou', bot: { ...quiet, company: true }, ask: quiet.asks[0]! }).body).toBe('Needs your input\nCompany bot')
    expect(botWords({ kind: 'botFailed', bot: bot({ error: 'Tests broke' }) }).body).toBe('Stopped: Tests broke')
  })
})
