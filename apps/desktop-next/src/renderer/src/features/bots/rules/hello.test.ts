import { expect, it } from 'vitest'
import { asksForJob, examplesFor, greetingOf, isJob, waitsForTrigger } from './hello'

it('greets with its name, in what the server keeps', () => {
  expect(greetingOf(' Changelog ')).toBe("Hey, I'm Changelog. What do you want me to do?")
  expect(greetingOf('x'.repeat(40)).length).toBeLessThanOrEqual(280)
})
it('never offers what needs an account that is not connected', () => {
  expect(examplesFor([]).map(({ line }) => line).join()).not.toMatch(/Slack|Linear|pull request/)
  expect(examplesFor([{ connector: 'slack', status: 'needs_reconnect' }]).map(({ line }) => line).join()).not.toContain('Slack')
  expect(examplesFor([{ connector: 'slack', status: 'active' }])[0]!.line).toContain('Slack')
  expect(examplesFor([])).toHaveLength(3)
})
it('takes the first real answer as the instructions, once', () => {
  expect(asksForJob({ greeting: 'Hey', job: '' })).toBe(true)
  expect(asksForJob({ greeting: 'Hey', job: 'Sort issues' })).toBe(false)
  // A bot from before, or one made elsewhere, asked nothing.
  expect(asksForJob({ job: '' })).toBe(false)
  expect([isJob('hi there'), isJob('Sort new issues')]).toEqual([false, true])
})
it('says that nothing starts it yet, under the answer to its question', () => {
  const bot = { greeting: 'Hey', job: 'Write it every Friday' }
  const runs = [{ id: 'a', message: 'hi', status: 'done' }, { id: 'b', message: 'Write it every Friday ', status: 'done' }] as const
  expect(waitsForTrigger(bot, runs, [])).toBe('b')
  expect(waitsForTrigger(bot, runs, [{ kind: 'time' }])).toBeUndefined()
  // Not known yet, still at work, or a bot that never asked.
  expect(waitsForTrigger(bot, runs, undefined)).toBeUndefined()
  expect(waitsForTrigger(bot, [{ ...runs[1], status: 'running' }], [])).toBeUndefined()
  expect(waitsForTrigger({ job: bot.job }, runs, [])).toBeUndefined()
})
