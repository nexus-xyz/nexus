import { afterEach, describe, expect, it, vi } from 'vitest'
import many from '../../../dev/fake/worlds/nexus-many'
import { Gateway } from '../gateway'
import { handlers } from './settings'
import { holdsSecret, usesOf, vaultOf } from './vault'

const { view, uses } = many.rest.nexus.vault
const card = view.card
const ask = view.asks[0]!
const login = view.logins[0]!
/** The answer of the service with a part of it changed. */
const withAsk = (more: object) => ({ ...view, asks: [{ ...ask, ...more }] })
const withLogin = (more: object) => ({ ...view, logins: [{ ...login, ...more }] })

afterEach(() => vi.unstubAllGlobals())
const answers = (status: number, body: unknown) => {
  const fetch = vi.fn(async (..._args: unknown[]) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } }))
  vi.stubGlobal('fetch', fetch)
  return fetch
}
const rest = new Gateway({ base: 'http://127.0.0.1:1', token: 'secret', client: 'test' } as never)
const run = (name: string, params?: unknown) => handlers[name as 'nexus.vault']!(params as never, rest)
const NUMBER = '4111 1111-1111 1111'

describe('a secret never comes through', () => {
  it('knows the shape of a password, a code and a card number', () => {
    for (const body of [{ password: 'x' }, { a: [{ CVC: '1' }] }, { cardNumber: '1' }, NUMBER, { a: 'pay 411111111111 now' }, 411111111111]) expect(holdsSecret(body), JSON.stringify(body)).toBe(true)
    for (const body of [{ last4: '4021' }, '2026-12-25T07:41:00Z', '123456 789012 is two  numbers'.replace(' ', '  '), 'Miles ••• 772', null, 12]) expect(holdsSecret(body), JSON.stringify(body)).toBe(false)
    let deep: unknown = 'x'
    for (let n = 0; n < 10; n++) deep = [deep]
    expect(holdsSecret(deep)).toBe(true)
  })
  it('throws the whole answer away, wherever the secret is', () => {
    expect(vaultOf(view)?.logins).toHaveLength(3)
    for (const wrong of [{ ...view, extra: { password: 'hunter2' } }, withLogin({ name: NUMBER }), withLogin({ pin: '1234' }), { ...view, card: { ...card, number: '4021' } }, withAsk({ task: `Pay with ${NUMBER}` })]) expect(vaultOf(wrong), JSON.stringify(wrong)).toBeUndefined()
    expect(usesOf({ entries: [{ ...uses[0], result: NUMBER }] })).toBeUndefined()
  })
  it('says so in words that hold nothing of the answer, also in a refusal', async () => {
    answers(200, withLogin({ password: 'hunter2' }))
    await expect(run('nexus.vault')).rejects.toThrow(/does not know/)
    await expect(run('nexus.vault')).rejects.not.toThrow(/hunter2/)
    answers(400, { error: 'bad', detail: `No card ${NUMBER}` })
    await expect(run('nexus.freezeCard', { frozen: true })).rejects.not.toThrow(/4111/)
  })
  it('the fake sends none', () => expect([holdsSecret(view), holdsSecret(uses)]).toEqual([false, false]))
})

describe('it is read whole or not at all', () => {
  it('takes nothing that it is not sure of', () => {
    const wrong = [
      withLogin({ id: '../x' }), withLogin({ grant: undefined }), withLogin({ grant: { kind: 'always' } }), withLogin({ grant: { kind: 'until', until: 'soon' } }), withLogin({ lastUsed: 'x' }), withLogin({ source: 'x' }),
      { ...view, card: { ...card, last4: '40211' } }, { ...view, card: { ...card, state: 'gone' } }, { ...view, card: { ...card, spent: '-1' } }, { ...view, card: undefined }, { ...view, applePay: undefined }, { ...view, logins: undefined },
      withAsk({ until: undefined }), withAsk({ expiresAt: null }), withAsk({ site: ' ' }), withAsk({ login: { ...ask.login, account: '12345' } }),
    ]
    for (const body of wrong) expect(vaultOf(body), JSON.stringify(body)).toBeUndefined()
    expect(vaultOf({ manager: null, logins: [], card: null, merchants: [], applePay: false, asks: [] })).toEqual({ manager: null, logins: [], card: null, merchants: [], applePay: false, asks: [] })
  })
  it('offers no request that asks for more than this app can show', () => {
    expect(vaultOf(withAsk({ alsoPays: true }))).toBeUndefined()
    expect(vaultOf(withAsk({ login: { ...ask.login, all: true } }))).toBeUndefined()
  })
  it('writes hidden characters of a request out', () => expect(vaultOf(withAsk({ site: 'blue\u202Eair.example' }))?.asks[0]!.site).toBe('blue⟨U+202E⟩air.example'))
})

describe('the calls', () => {
  it('no vault is nothing to show, and another fault is told', async () => {
    answers(503, { error: 'vault_off' })
    expect(await run('nexus.vault')).toBeNull()
    answers(404, {})
    expect(await run('nexus.vaultUses')).toBeNull()
    answers(503, { error: 'busy' })
    await expect(run('nexus.vault')).rejects.toThrow()
  })
  it('sends the least, and only what was chosen', async () => {
    const fetch = answers(200, { vault: view, stopped: 2, decided: 'approved' })
    expect(await run('nexus.limitLogin', { id: 'l_rail', to: 'none' })).toEqual({ stopped: 2 })
    await run('nexus.limitLogin', { id: 'l_rail', to: 'each' })
    expect(await run('nexus.allowLogin', { id: 'a_air', until: false })).toBe('approved')
    await run('nexus.allowLogin', { id: 'a_air', until: true })
    expect(fetch.mock.calls.map(([url, init]) => [(init as RequestInit).method, new URL(String(url)).pathname.replace(/^\/v1/, ''), JSON.parse(String((init as RequestInit).body))])).toEqual([
      ['PUT', '/agent/vault/logins/l_rail', { grant: 'none' }],
      ['PUT', '/agent/vault/logins/l_rail', { grant: 'each_use' }],
      ['POST', '/agent/vault/asks/a_air/approve', { for: 'once' }],
      ['POST', '/agent/vault/asks/a_air/approve', { for: 'until' }],
    ])
  })
  it('takes only what the service says for done', async () => {
    answers(200, { vault: view })
    await expect(run('nexus.allowLogin', { id: 'a', until: false })).rejects.toThrow()
    await expect(run('nexus.declineLogin', { id: 'a' })).rejects.toThrow()
    // The card there still works.
    await expect(run('nexus.freezeCard', { frozen: true })).rejects.toThrow()
    answers(200, { decided: 'approved' })
    await expect(run('nexus.allowLogin', { id: 'a', until: false })).rejects.toThrow()
    answers(410, { error: 'ask_gone' })
    await expect(run('nexus.allowLogin', { id: 'a', until: false })).rejects.toThrow('no longer waiting')
    answers(200, { vault: view, decided: 'confirm_on_device' })
    expect(await run('nexus.allowLogin', { id: 'a', until: false })).toBe('phone')
  })
})
