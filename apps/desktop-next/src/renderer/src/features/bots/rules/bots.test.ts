import { describe, expect, it } from 'vitest'
import { readBot, readRun } from '@shared/rest/bots/calls'
import { canChange, deleteText, groupOf, listed, loudest, menuOf, newName, refusalLine, resumeBlocked, rowStatus, statusOf } from './bots'

const NOW = Date.parse('2026-12-24T10:00:00Z')
const bot = (over: object = {}) => readBot({ id: 'b', name: 'Fix CI', kind: 'custom', ownerKind: 'person', ...over })!
const run = (status: string, over: object = {}) => readRun({ id: 'r', status, queuedAt: '2026-12-24T09:59:30Z', ...over })!
const paused = (pausedReason?: string) => bot({ paused: true, pausedReason })

describe('the list', () => {
  it('has the person’s bots by name, then the company’s, and not their Nexus', () => {
    const all = [bot({ id: '1', name: 'alpha', ownerKind: 'company' }), bot({ id: '3', name: 'Zed' }), bot({ id: '2', name: 'zed' }), bot({ id: '4', name: 'Beta' }), bot({ id: 'n', kind: 'nexus' })]
    expect(listed(all).map(({ id }) => id)).toEqual(['4', '2', '3', '1'])
  })
})

describe('the group in the sidebar', () => {
  const many = Array.from({ length: 8 }, (_, n) => bot({ id: `${n}`, name: `Bot ${n}` }))
  const nexus = bot({ id: 'n', kind: 'nexus' })
  it('counts Nexus neither in its six rows nor in “All bots”', () => {
    expect(groupOf([nexus, ...many], false, true)).toMatchObject({ shown: many.slice(0, 6), more: 2, rows: 8 })
    expect(groupOf([nexus, ...many], true, true)).toMatchObject({ shown: many, more: 2, rows: 10 })
    expect(groupOf([nexus, ...many], false, false).rows).toBe(7)
  })
  it('offers a new bot under Nexus when there is no other, and not where bots are off', () => {
    expect(groupOf([nexus], false, true)).toEqual({ shown: [], more: 0, fresh: true, rows: 2 })
    expect(groupOf(undefined, false, true)).toEqual({ shown: [], more: 0, fresh: false, rows: 1 })
  })
})

describe('how a bot is', () => {
  it('follows its newest run, a run that works, and first of all its pause', () => {
    expect(statusOf(bot(), undefined, NOW)).toBe('idle')
    expect(statusOf(bot(), [run('queued')], NOW)).toBe('running')
    expect(statusOf(bot(), [run('queued', { queuedAt: '2026-12-24T09:50:00Z' })], NOW)).toBe('idle')
    expect(statusOf(bot(), [run('queued', { queuedAt: '2026-12-24T09:50:00Z' }), run('running')], NOW)).toBe('running')
    expect(statusOf(bot(), [run('needs_decision')], NOW)).toBe('you')
    expect(statusOf(bot(), [run('done'), run('failed')], NOW)).toBe('idle')
    expect(statusOf(bot(), [run('failed')], NOW)).toBe('failed')
    expect(statusOf(paused('owner'), [run('running')], NOW)).toBe('paused')
  })
  it('shows what the host watches until the row reads its own runs, and a pause before either', () => {
    expect(rowStatus(bot(), undefined, 'you', NOW)).toBe('you')
    expect(rowStatus(bot(), [run('done')], 'you', NOW)).toBe('idle')
    expect(rowStatus(paused('owner'), undefined, 'you', NOW)).toBe('paused')
  })
  it('shows on a folded group what asks the most', () => {
    expect(loudest(['running', 'failed', 'you'])).toBe('you')
    expect(loudest(['idle', 'running', 'failed'])).toBe('failed')
    expect(loudest(['paused', 'idle'])).toBe('idle')
  })
})

describe('what a person may do', () => {
  it('lets only an owner or admin change a company bot', () => {
    const company = bot({ ownerKind: 'company' })
    expect([canChange(company, true), canChange(company, false)]).toEqual([true, false])
    expect(canChange(bot({ ownerKind: 'robot' }), true)).toBe(false)
    expect(menuOf(company, false)).toEqual([['open']])
    expect(menuOf(company, false, true)).toEqual([])
    expect(menuOf(company, true)).toEqual([['rename', 'pause'], ['delete']])
  })
  it('keeps Pause out of the head’s menu, and Nexus from a rename or a delete', () => {
    expect(menuOf(bot(), false, true)).toEqual([['rename'], ['delete']])
    expect(menuOf(bot({ kind: 'nexus' }), false)).toEqual([['pause']])
    expect(menuOf(bot({ kind: 'nexus' }), false, true)).toEqual([])
  })
  it('dims Resume when only the system can lift the pause', () => {
    expect(resumeBlocked(paused('owner').pausedReason)).toBeUndefined()
    expect(resumeBlocked(paused('admin').pausedReason)).toBeUndefined()
    for (const reason of ['quota', 'kill_switch', 'owner_left', 'source_removed']) expect(resumeBlocked(paused(reason).pausedReason)).toBeTruthy()
  })
  it('sends a trimmed name of at most 40, and nothing for an empty or the same one', () => {
    expect(newName('  Fix it  ', 'Fix CI')).toBe('Fix it')
    expect(newName(' ', 'Fix CI')).toBeUndefined()
    expect(newName(' Fix CI ', 'Fix CI')).toBeUndefined()
    expect(newName('a'.repeat(45), 'x')).toHaveLength(40)
  })
  it('says what a delete does to a run, and to whom', () => {
    expect(deleteText(bot(), undefined, 'Acme')).toBe("Its schedules and triggers stop. You can no longer open its chat, runs or memory. This can't be undone.")
    expect(deleteText(bot(), 'running', 'Acme')).toContain('the run in progress stops now.')
    expect(deleteText(bot(), 'queued', 'Acme')).toContain("the queued run won't start.")
    expect(deleteText(bot({ ownerKind: 'company' }), 'done', 'Acme')).toBe("Everyone in Acme loses this bot. Its schedules and triggers stop, and nobody can open its chat, runs or memory. This can't be undone.")
    expect(deleteText(bot({ ownerKind: 'company' }), 'running', '')).toBe("Everyone in your organization loses this bot. Its schedules and triggers stop, and the run in progress stops now. Nobody can open its chat, runs or memory. This can't be undone.")
  })
})

it('says plainly why a save was refused', () => {
  expect(refusalLine({ status: 422, code: 'agent_model_mismatch', message: 'no' }, 'claude-code', 'gpt-5')).toBe("Claude Code can't run gpt-5.")
  expect(refusalLine({ status: 400, message: 'unknown field `effort`' }, 'codex', undefined)).toBe("Nexus can't change a bot's reasoning yet.")
  expect(refusalLine({ status: 422, code: 'plan_agent_unsupported', message: 'Set pays to credits.' }, 'codex', undefined)).toBe("Your plan can't pay for this agent in the cloud. Choose who pays.")
  expect(refusalLine({ status: 409, message: 'Busy.' }, 'codex', undefined)).toBe('Busy.')
})

it("says that only owners and admins make the organization's bots, unless bots are off", () => {
  const forbidden = { status: 403, code: 'forbidden', message: 'Forbidden' }
  expect(refusalLine(forbidden, 'codex', undefined, 'Acme')).toBe("Only Acme's owners and admins can make its bots. Make it personal instead.")
  expect(refusalLine(forbidden, 'codex', undefined)).toBe('Forbidden')
  expect(refusalLine({ ...forbidden, code: 'bots_policy_off', message: 'Bots are off.' }, 'codex', undefined, 'Acme')).toBe('Bots are off.')
})
