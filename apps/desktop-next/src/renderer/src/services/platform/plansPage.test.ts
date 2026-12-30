import { Gateway } from '@shared/gateway'
import { PlanToken } from '@shared/planToken'
import { afterEach, expect, it, vi } from 'vitest'
import { plansPage } from './plansPage'

const TOKEN = `sk-ant-oat01-${'x'.repeat(40)}`
type Answer = (body: unknown) => [number, unknown]

/** A page at a server that answers by method and path. `calls`: what it got. */
function page(answers: Record<string, Answer>, who: string | null = 'u_ana') {
  const kept = new Map<string, PlanToken>()
  const keep = { keepPlan: async (of: string, token: PlanToken) => void kept.set(of, token), keptPlan: async (of: string) => kept.get(of), hasPlan: async (of: string) => kept.has(of), dropPlan: async (of: string) => void kept.delete(of) }
  const calls: { call: string; body: unknown }[] = []
  vi.stubGlobal('fetch', async (url: string, init: RequestInit = {}) => {
    const call = `${init.method ?? 'GET'} ${new URL(url).pathname}`
    const body = init.body ? JSON.parse(String(init.body)) : undefined
    calls.push({ call, body })
    const [status, answer] = answers[call]?.(body) ?? [404, {}]
    return new Response(status === 204 ? null : JSON.stringify(answer), { status, headers: { 'content-type': 'application/json' } })
  })
  const seen: string[] = []
  const plans = plansPage(new Gateway({ base: 'https://nexus.example', token: null, client: 'web/test', byCookie: true }), () => who ?? undefined, keep, async () => void seen.push(JSON.stringify(plans.approving())), 5)
  return { plans, calls, seen, kept, now: () => plans.approving()[0] }
}
const refused = (status: number, code: string, message = 'no'): Answer => () => [status, { error: { code, message } }]
afterEach(() => vi.unstubAllGlobals())

it('keeps the pasted token in this browser, sends it to no server, and shows it nowhere', async () => {
  const { plans, calls, seen, now, kept } = page({})
  plans.approve({ agent: 'claude', account: '' })
  expect(now()).toMatchObject({ byCopy: true })
  await plans.paste('something else')
  expect(now()?.why).toMatch(/isn't a token/)
  expect(await plans.kept()).toEqual([])
  await plans.paste(` ${TOKEN}\n`)
  expect(kept.get('u_ana')?.reveal()).toBe(TOKEN)
  expect(await plans.kept()).toEqual([{ id: 'c_browser', agent: 'claude', kept: 'computer' }])
  expect([calls, now()]).toEqual([[], undefined])
  expect(seen.join()).not.toContain('sk-ant')
  // Its machines drop it too. This server knows no such login, which is no error.
  await plans.forget()
  expect(kept.size).toBe(0)
  expect(calls).toEqual([{ call: 'DELETE /v1/plan-logins/device', body: undefined }])
})

it('a disconnect that the server did not hear of leaves the plan in the list, to disconnect once more', async () => {
  let away = true
  const { plans, kept } = page({ 'DELETE /v1/plan-logins/device': () => (away ? [503, { error: { code: 'not_configured', message: 'no' } }] : [204, null]) })
  plans.approve({ agent: 'claude', account: '' })
  await plans.paste(TOKEN)
  await expect(plans.forget()).rejects.toThrow()
  expect(await plans.kept()).toHaveLength(1)
  away = false
  await plans.forget()
  expect([await plans.kept(), kept.size]).toEqual([[], 0])
})

it('keeps nothing for somebody it does not know, and says why', async () => {
  const { plans, now, kept } = page({}, null)
  plans.approve({ agent: 'claude', account: '' })
  await plans.paste(TOKEN)
  expect(now()).toMatchObject({ state: 'failed', why: expect.stringContaining('who is signed in') })
  expect(kept.size).toBe(0)
})

const MACHINE = { 'GET /v1/cloud/machines': (): [number, unknown] => [200, { machines: [{ id: 'cm_1', sessionId: 'cs_1', state: 'ready', hostOnline: true }] }], 'GET /v1/sessions/cs_1/plan-login': (): [number, unknown] => [200, { loginId: 'device', canChange: false }] }
const AT = '/v1/sessions/cs_1/plan-login/machine'
/** Bob's public half in RFC 7748, section 6.1: no secret. */
const RFC_7748_BOB = '3p7bfXt9wbTTW2HC7OQ1' + 'Nz-DQ8hbeGdNrfx-FG-IK08'
it('gives a machine that waits the token, sealed, and one that has it nothing', async () => {
  let wanted = true
  const { plans, calls, kept } = page({ ...MACHINE, [`GET ${AT}`]: () => [200, { machine: 'cm_1', key: RFC_7748_BOB, wanted }], [`POST ${AT}`]: () => ((wanted = false), [204, null]) })
  plans.give('cs_1')
  await vi.waitFor(() => expect(plans.machines().cs_1?.state).toBe('missing'))
  kept.set('u_ana', PlanToken.of(TOKEN)!)
  plans.give('cs_1')
  await vi.waitFor(() => expect(plans.machines().cs_1?.state).toBe('given'))
  const posts = () => calls.filter(({ call }) => call.startsWith('POST'))
  expect(posts()).toEqual([{ call: `POST ${AT}`, body: { sealed: expect.stringMatching(/^[\w-]+$/) } }])
  expect(JSON.stringify(calls)).not.toContain('sk-ant')
  plans.give('cs_1')
  await vi.waitFor(() => expect(calls.at(-1)?.call).toBe(`GET ${AT}`))
  expect(posts()).toHaveLength(1)
})

it('waits for a machine that a message wakes, and leaves one that only sleeps alone', async () => {
  const machine = { id: 'cm_1', sessionId: 'cs_1', state: 'sleeping', hostOnline: false }
  const { plans, calls, kept } = page({ ...MACHINE, 'GET /v1/cloud/machines': () => [200, { machines: [machine] }], [`GET ${AT}`]: () => [200, { machine: 'cm_1', key: RFC_7748_BOB, wanted: true }], [`POST ${AT}`]: () => [204, null] })
  kept.set('u_ana', PlanToken.of(TOKEN)!)
  const looks = () => calls.filter(({ call }) => call === 'GET /v1/cloud/machines').length
  plans.give('cs_1')
  await new Promise((resolve) => setTimeout(resolve, 40))
  expect(looks()).toBe(1)
  plans.give('cs_1', true)
  await vi.waitFor(() => expect(looks()).toBeGreaterThan(2))
  Object.assign(machine, { state: 'ready', hostOnline: true })
  await vi.waitFor(() => expect(plans.machines().cs_1?.state).toBe('given'))
  expect(calls.filter(({ call }) => call.startsWith('POST'))).toHaveLength(1)
})

it('says in our words why a machine may not have it, and sends nothing', async () => {
  const { plans, calls } = page({ ...MACHINE, [`GET ${AT}`]: refused(403, 'agent_subscriptions_off') })
  plans.give('cs_1')
  await vi.waitFor(() => expect(plans.machines().cs_1).toMatchObject({ state: 'failed', why: "Your organization doesn't allow personal plans." }))
  expect(calls.every(({ call }) => call.startsWith('GET'))).toBe(true)
})

it('asks nothing more about a session that runs on something else', async () => {
  const { plans, calls } = page({ 'GET /v1/sessions/cs_1/plan-login': () => [200, { loginId: null, canChange: false }] })
  plans.give('cs_1')
  await new Promise((resolve) => setTimeout(resolve, 30))
  expect([calls.length, plans.machines()]).toEqual([1, {}])
})

it('shows ChatGPT’s code until the person approved it', async () => {
  let approved = false
  const waiting = { id: 'pla_1', state: 'waiting', url: 'https://auth.openai.com/codex/device', code: 'ABCD-1234', expiresAt: new Date(Date.now() + 60_000).toISOString() }
  const { plans, now } = page({ 'POST /v1/plan-logins/chatgpt': () => [200, waiting], 'GET /v1/plan-logins/attempts/pla_1': () => [200, approved ? { ...waiting, state: 'connected' } : waiting] })
  plans.approve({ agent: 'codex', account: '' })
  await vi.waitFor(() => expect(now()).toMatchObject({ code: 'ABCD-1234', link: waiting.url }))
  approved = true
  await vi.waitFor(() => expect(now()).toBeUndefined())
})

it('ends the attempt at the server when the person stops it', async () => {
  const { plans, calls, now } = page({ 'POST /v1/plan-logins/chatgpt': () => [200, { id: 'pla_1', state: 'waiting', url: 'https://auth.openai.com/x', code: 'A' }], 'GET /v1/plan-logins/attempts/pla_1': () => [200, { id: 'pla_1', state: 'waiting' }], 'DELETE /v1/plan-logins/attempts/pla_1': () => [204, null] })
  plans.approve({ agent: 'codex', account: '' })
  await vi.waitFor(() => expect(now()?.code).toBe('A'))
  plans.cancel('codex')
  expect(now()).toBeUndefined()
  await vi.waitFor(() => expect(calls.some(({ call }) => call === 'DELETE /v1/plan-logins/attempts/pla_1')).toBe(true))
})
