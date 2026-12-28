import { expect, it } from 'vitest'
import { failureOf } from './failure'

it('blames a folder that is gone, not the agent', () => {
  expect(failureOf('Could not start /usr/bin/claude in /home/ana/shop.')?.words).toBe('The folder /home/ana/shop no longer exists. Restore it, then send your message again.')
  // With the folder there, the engine's words stand.
  expect(failureOf('Could not start /usr/bin/claude.')).toBeUndefined()
})

it('says how to sign an agent in without a button that is not there', () => {
  const engine = "Claude Code's own login is signed out. Open Settings, then Agents and plans, and select Sign in on its row. Then send your message again."
  expect(failureOf(engine)).toEqual({ words: 'Claude Code is signed out on this computer. Sign in, then send your message again.', signIn: true })
  expect(failureOf('Not logged in · Please run /login')?.signIn).toBe(true)
  expect(failureOf('Credit balance is too low')).toBeUndefined()
})

it('says the plan limit in words, without the number behind it', () => {
  expect(failureOf('Claude AI usage limit reached|1792605600')?.words).toBe('The usage limit of your Claude plan is reached.')
  expect(failureOf('Claude AI usage limit reached')?.words).toBe('The usage limit of your Claude plan is reached.')
})

it('asks for another account when the one of the session is gone', () => {
  expect(failureOf('That Claude account is no longer on this computer. Start a new session on another.')?.words).toMatch(/^The Claude account of this session .* Pick another account next to the model/)
})

it('says how to install or update an agent, not that something went wrong', () => {
  expect(failureOf('Claude Code is not installed on this machine. Install it with `curl -fsSL https://claude.ai/install.sh | bash`, then try again.')).toEqual({
    words: 'Claude Code is not installed on this computer. Open a terminal, run `curl -fsSL https://claude.ai/install.sh | bash`, then send your message again.',
    terminal: true,
  })
  expect(failureOf("Exit code 1.\n\nerror: unknown option '--include-partial-messages'")?.words).toMatch(/too old.*claude update/)
})
