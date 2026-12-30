import { describe, expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import connections, { type Availability } from './connections'
import { chatPolicyOf, ruleOf, rulesOf } from './connectorRules'

const raw = (over: object = {}) => ({ name: 'github', availability: 'available', teams: ['core'], default: false, offered: true, version: '7', ...over })
const chat = (over: object = {}) => ({ enabled: true, default: false, operations: [{ connector: 'archive', operation: 'old' }, { connector: 'files', operation: 'save' }], ...over })

/** A Gateway that answers `gets` and keeps what is put. */
function gateway(gets: object, put: (body: object) => unknown) {
  const sent: { body: object; headers?: Record<string, string> }[] = []
  const rest = {
    get: async () => gets,
    put: async (_path: string, body: object, headers?: Record<string, string>) => {
      sent.push({ body, headers })
      return put(body)
    },
  } as unknown as Rest
  return { sent, run: (name: string, params: object) => connections[name]!(params, rest) }
}
const base: Availability = ruleOf(raw())
const change = { base, availability: 'enabled_for_all', teams: ['platform', 'core'] }

describe('who can use a connector', () => {
  it('is saved over the version that was read', async () => {
    const g = gateway({ connectors: [raw()] }, (body) => raw({ ...body, version: '8' }))
    await g.run('connections.setRule', change)
    expect(g.sent).toEqual([{ body: { availability: 'enabled_for_all', teams: ['platform', 'core'] }, headers: { 'if-match': '"7"' } }])
  })
  it('is not sent when it is another one by now', async () => {
    for (const now of [raw({ version: '8' }), raw({ teams: ['core', 'ops'] }), raw({ availability: 'disabled' })]) {
      const g = gateway({ connectors: [now] }, (body) => raw(body))
      await expect(g.run('connections.setRule', change)).rejects.toThrow('Someone else changed this')
      expect(g.sent).toEqual([])
    }
  })
  it('is refused when someone saved in between, and is not sent again', async () => {
    const g = gateway({ connectors: [raw()] }, () => Promise.reject(new GatewayError('stale', 412, 'version_mismatch', null)))
    await expect(g.run('connections.setRule', change)).rejects.toThrow('Someone else changed this')
    expect(g.sent).toHaveLength(1)
  })
  it('works with a Gateway that sends no version', async () => {
    const old = raw({ version: undefined })
    const g = gateway({ connectors: [old] }, (body) => ({ ...old, ...body }))
    await g.run('connections.setRule', { ...change, base: ruleOf(old) })
    expect(g.sent[0]!.headers).toBeUndefined()
  })
  it('is not called saved when the answer says something else', async () => {
    const g = gateway({ connectors: [raw()] }, () => raw({ availability: 'enabled_for_all', teams: null }))
    await expect(g.run('connections.setRule', change)).rejects.toThrow("didn't confirm")
  })
  it('knows what it can be set to, when Gateway says', () => {
    expect(ruleOf(raw({ choices: ['enabled_for_all', 'later', 'disabled'] })).choices).toEqual(['disabled', 'enabled_for_all'])
    for (const choices of [undefined, null, 'disabled']) expect(ruleOf(raw({ choices })).choices).toBeUndefined()
  })
  it('never reads teams it does not understand as every team', () => {
    expect(ruleOf(raw({ teams: null })).teams).toEqual([])
    for (const teams of [undefined, 'core', [3], ['']]) expect(() => ruleOf(raw({ teams }))).toThrow('incomplete')
    expect(() => rulesOf({ connectors: [raw(), raw()] })).toThrow('incomplete')
  })
})

describe('what Nexus may change in sessions', () => {
  const saved = chatPolicyOf(chat())
  it('keeps the list when only the switch moves', async () => {
    const g = gateway(chat(), (body) => chat(body))
    await g.run('connections.setChatWrites', { base: saved, enabled: false })
    expect(g.sent[0]!.body).toEqual({ enabled: false })
  })
  it('is not saved over a switch or a list that someone else changed', async () => {
    for (const now of [chat({ enabled: false }), chat({ operations: [] })]) {
      const g = gateway(now, (body) => chat(body))
      await expect(g.run('connections.setChatWrites', { base: saved, writes: [] })).rejects.toThrow('Someone else changed')
      expect(g.sent).toEqual([])
    }
  })
  it('is not taken with a line that cannot be read: a save would drop it', () => {
    for (const operations of [null, [{}], [{ connector: 'files', operation: ' ' }], [...chat().operations, chat().operations[0]]]) expect(() => chatPolicyOf(chat({ operations }))).toThrow('incomplete')
  })
})

describe('what a connector can change', () => {
  it('leaves out an id that is there twice, and another connector’s answer', async () => {
    const detail = { name: 'files', operations: [{ name: 'save', effect: 'read' }, { name: 'save', effect: 'mutate' }, { name: 'edit', effect: 'mutate', title: 'Edit a file' }, { name: 'look', effect: 'read', summary: 'Look.' }, { name: 'go', effect: 'execute' }] }
    const abilities = (await gateway(detail, () => null).run('connections.abilities', { connector: 'files' })) as { id: string; changes: boolean; kind: string; title: string; full: string }[]
    expect(abilities.filter((a) => a.changes).map((a) => a.id)).toEqual(['edit'])
    // Only what says that it reads is told as that.
    expect(abilities.map((a) => a.kind)).toEqual(['unknown', 'unknown', 'change', 'read', 'unknown'])
    expect([abilities[2]!.title, abilities[3]!.full, abilities[4]!.full]).toEqual(['Edit a file', 'Look.', 'go'])
    await expect(gateway(detail, () => null).run('connections.abilities', { connector: 'other' })).rejects.toThrow('another connector')
  })
})

describe('the catalog', () => {
  it("keeps a connector's own mark only when it is a path", async () => {
    const drawn = async (path: unknown) => ((await gateway({ connectors: [raw({ icon: { path } })] }, () => null).run('connections.catalog', {})) as { drawn?: string }[])[0]?.drawn
    expect(await drawn('M12 2L22 20.5h-2e1Z')).toBe('M12 2L22 20.5h-2e1Z')
    expect(await drawn('M0 0"/><script>')).toBeUndefined()
    expect(await drawn(undefined)).toBeUndefined()
  })
})

it('changes only the personal write switch and verifies the answer', async () => {
  const personal = gateway({ enabled: false }, (body) => body)
  await personal.run('connections.setAgentWrites', { enabled: true })
  expect(personal.sent.map((one) => one.body)).toEqual([{ enabled: true }])
  const stale = gateway({}, () => ({ enabled: true }))
  await expect(stale.run('connections.setAgentWrites', { enabled: false })).rejects.toThrow("didn't confirm")
  expect(await stale.run('connections.agentWrites', {})).toBeNull()
})
