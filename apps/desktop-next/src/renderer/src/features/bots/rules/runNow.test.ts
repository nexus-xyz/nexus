import { expect, test } from 'vitest'
import type { Bot } from '@shared/rest/bots'
import { notRun } from './runNow'

const bot = { name: 'Triage', owner: 'person', runsPerHour: 5 } as Bot

test('each refusal has plain words', () => {
  expect(notRun(bot, { status: 409, code: 'bot_paused', message: 'the bot is paused: resume it first' })[1]).toBe("It's paused. Resume it, then run it.")
  expect(notRun(bot, { status: 429, code: 'bot_quota', message: 'x' })[1]).toBe('It has used its 5 runs for this hour. Try again later.')
  expect(notRun(bot, { status: 503, code: 'bot_runs_off', message: 'x' })[1]).toBe("This server doesn't start bot runs yet.")
  expect(notRun(bot, { status: 500, code: null, message: 'Nexus answered 500.' })).toEqual(["Triage didn't run", 'Nexus answered 500.'])
})

test('a lost answer is not called a failure', () => {
  expect(notRun(bot, { status: 0, message: "Couldn't reach Nexus." })[0]).toBe("Couldn't tell if Triage ran")
})
