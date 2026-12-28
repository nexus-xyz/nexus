import { expect, it } from 'vitest'
import { asksForJob, examplesFor, greetingOf, isJob } from './hello'

it('greets with its name, in what the server keeps', () => {
  expect(greetingOf(' Changelog ')).toBe("Hey, I'm Changelog. What do you want me to do?")
  expect(greetingOf('x'.repeat(40)).length).toBeLessThanOrEqual(280)
})
it('never offers what needs an account that is not connected', () => {
  expect(examplesFor([]).join()).not.toMatch(/Slack|Linear|pull request/)
  expect(examplesFor([{ connector: 'slack', status: 'needs_reconnect' }]).join()).not.toContain('Slack')
  expect(examplesFor([{ connector: 'slack', status: 'active' }])[0]).toContain('Slack')
  expect(examplesFor([])).toHaveLength(3)
})
it('takes the first real answer as the instructions, once', () => {
  expect(asksForJob({ greeting: 'Hey', job: '' })).toBe(true)
  expect(asksForJob({ greeting: 'Hey', job: 'Sort issues' })).toBe(false)
  // A bot from before, or one made elsewhere, asked nothing.
  expect(asksForJob({ job: '' })).toBe(false)
  expect([isJob('hi there'), isJob('Sort new issues')]).toEqual([false, true])
})
