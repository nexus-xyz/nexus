import { expect, test } from 'vitest'
import type { World } from './world'
import { four, off } from './accounts'
import { Plans } from './plans'

// The worlds with accounts answer as a real engine does: payers for each agent, and an account that a session keeps.

const start = (agent: string) => ({ id: 1, ok: { start: { agent: { value: agent }, provider: { value: null as string | null, from: 'default' } }, choices: { provider: [] as { value: string }[] } } })
const resolve = (world: World, agent: string, provider?: string) => new Plans(world).onto(start(agent), 'resolveSessionStart', { provider })

test('each agent has its own payers, and refuses the others', () => {
  expect(resolve(four, 'claude').ok.choices.provider.map(({ value }) => value)).toEqual(['nexus', 'subscription:claude:own'])
  expect(resolve(four, 'claude').ok.start.provider.value).toBe('subscription:claude:own')
  expect(resolve(four, 'opencode').ok.choices.provider.map(({ value }) => value)).toEqual(['nexus'])
  expect(resolve(four, 'codex', 'subscription:claude:own')).toMatchObject({ error: { param: 'provider' } })
  expect(resolve(off, 'claude').ok.start.provider.value).toBe('nexus')
})

test('Claude moves to another account, and Codex does not', () => {
  const plans = new Plans(four)
  const move = (session: string) => plans.asked({ id: 1, call: 'configureSession', args: { session, account: 'a_2' } })
  expect(move('cs_codex')).toMatchObject({ error: { param: 'account' } })
  expect(move('cs_plan')).toMatchObject({ args: { session: 'cs_plan' } })
  expect(plans.onto({ ok: { row: { id: 'cs_plan', title: 'Tidy', details: {} } } })).toEqual({ ok: { row: { id: 'cs_plan', title: 'Tidy', details: { account: 'a_2' } } } })
})
