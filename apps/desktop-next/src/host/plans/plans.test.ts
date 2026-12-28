import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { inspect } from 'node:util'
import { afterAll, beforeEach, expect, it, vi } from 'vitest'
import type { PlansView } from '@shared/contract'
import type { HostToMain } from '@shared/ipc'

// Connecting a Claude plan, and that its token shows up nowhere.

const home = mkdtempSync(join(tmpdir(), 'nexus-plans-'))
for (const name of ['HOME', 'APPDATA', 'XDG_CONFIG_HOME', 'NEXUS_DESKTOP_DATA_DIR']) vi.stubEnv(name, home)
afterAll(() => rmSync(home, { recursive: true, force: true }))

const said: HostToMain[] = []
const { Plans } = await import('./index')
const { memoryKeychain, keychain } = await import('./keychain')
const { PlanToken, tokenIn, withoutTokens } = await import('@shared/planToken')
const { approvalEnv, approve, dropApprovals, howItEnded, linkIn, plain, terminal } = await import('./approval')
const { configDir } = await import('../paths')
const { log } = await import('../log')
;(process as { parentPort?: unknown }).parentPort = { postMessage: (message: HostToMain) => said.push(message) }

// In parts, so that no scanner takes this file for a leak.
const SECRET = ['sk-ant', 'oat01', 'test'.repeat(12)].join('-')
const token = () => PlanToken.of(SECRET)!
const ana = { gateway: 'https://a.test', user: 'u_ana' } as never
const bo = { gateway: 'https://a.test', user: 'u_bo' } as never
const someone = (account: unknown = ana) => ({ account, gateway: { get: () => Promise.reject(new Error('offline')), delete: async () => {} } }) as { account: never; gateway: never }

let views: PlansView[]
beforeEach(() => {
  views = []
  said.length = 0
  rmSync(join(configDir(), 'plans.json'), { force: true })
})
const program = (name: string, body: string) => {
  const path = join(home, name)
  writeFileSync(path, `#!/bin/sh\n${body}\n`)
  chmodSync(path, 0o755)
  return path
}
const approved = { ended: Promise.resolve({ kind: 'approved' as const, token: token() }), cancel() {} }
const make = (auth = someone(), more: object = {}, keys = memoryKeychain()) => ({ keys, plans: new Plans(auth, (view) => views.push(structuredClone(view)), { keys, program: async () => '/claude', approve: () => approved, ...more }) })
const settled = (plans: InstanceType<typeof Plans>) => vi.waitFor(() => expect(plans.view.approving.some(({ state }) => state !== 'failed')).toBe(false))
const MAX = { agent: 'claude', account: '', email: 'ana@acme.test', plan: 'Claude Max' }

it('a token shows itself in nothing that prints it', () => {
  const one = token()
  for (const shown of [String(one), `${one}`, JSON.stringify({ one }), inspect({ one }, { showHidden: true, depth: 9 }), String(new Error(String(one)))]) expect(shown).not.toContain('test')
  expect(withoutTokens(`a ${SECRET} b ${SECRET.slice(0, 14)}`)).toBe('a [plan token] b [plan token]')
  log('error', `oh ${SECRET}`)
  expect(JSON.stringify(said)).not.toContain(SECRET)
})

it('only the places in the README ask for the text of a token', () => {
  const files = (dir: string): string[] => readdirSync(dir, { withFileTypes: true }).flatMap((one) => (one.isDirectory() ? files(join(dir, one.name)) : [join(dir, one.name)]))
  const src = resolve('src')
  const callers = files(src).filter((path) => /\.tsx?$/.test(path) && !path.endsWith('.test.ts') && readFileSync(path, 'utf8').includes('.reveal()'))
  expect(callers.map((path) => path.slice(src.length + 1)).sort()).toEqual(['host/plans/approval.ts', 'host/plans/keychain.ts', 'host/plans/machine.ts', 'renderer/src/services/platform/planKeep.ts', 'shared/planMachine.ts'])
})

it.skipIf(!terminal())('approves through a real terminal, and the token is only in the keychain after', async () => {
  const { plans, keys } = make(someone(), { program: async () => resolve('dev/fake/claude.sh'), approve })
  await plans.approve(MAX)
  await vi.waitFor(() => expect(plans.view.approvals).toHaveLength(1), 15_000)
  const [one] = plans.view.approvals
  expect(one).toMatchObject(MAX)
  expect(views.some(({ approving }) => approving[0]?.state === 'waiting' && approving[0].link?.startsWith('https://claude.com/'))).toBe(true)
  expect(await keys.get(one!.id)).toBeDefined()
  const seen = JSON.stringify([views, said, plans.view]) + readFileSync(join(configDir(), 'plans.json'), 'utf8')
  expect(seen).not.toMatch(/sk-ant|oat01/)
}, 20_000)

it.skipIf(!terminal())('a program that ends badly, also with a token in its words, says why without it', async () => {
  const bad = program('bad', `echo 'broken sk-ant-oat01-short'; exit 1`)
  const { plans } = make(someone(), { program: async () => bad, approve })
  await plans.approve(MAX)
  await settled(plans)
  expect(plans.view.approving).toMatchObject([{ state: 'failed', why: expect.stringContaining('broken [plan token]') }])
  expect(plans.view.approvals).toEqual([])
}, 20_000)

it.skipIf(!terminal())('a cancelled approval ends its program and keeps nothing', async () => {
  const slow = program('slow', `echo $$ > ${join(home, 'pid')}; sleep 30`)
  const running = approve(slow, () => {})
  await vi.waitFor(() => expect(Number(readFileSync(join(home, 'pid'), 'utf8'))).toBeGreaterThan(0), 5_000)
  running.cancel()
  expect(await running.ended).toEqual({ kind: 'cancelled' })
  const pid = Number(readFileSync(join(home, 'pid'), 'utf8'))
  await vi.waitFor(() => expect(() => process.kill(pid, 0)).toThrow(), 5_000)
}, 20_000)

it.skipIf(!terminal())('an approval works in a private folder of the app, and leaves nothing there', async () => {
  const approvals = join(configDir(), 'approvals')
  mkdirSync(approvals, { recursive: true, mode: 0o755 })
  const running = approve(program('tells', `echo "$CLAUDE_CONFIG_DIR" > ${join(home, 'where')}; sleep 30`), () => {})
  await vi.waitFor(() => expect(readFileSync(join(home, 'where'), 'utf8')).toMatch(/\n$/), 5_000)
  expect(readFileSync(join(home, 'where'), 'utf8').startsWith(join(approvals, 'nexus-approval-'))).toBe(true)
  expect(statSync(approvals).mode & 0o777).toBe(0o700)
  running.cancel()
  await running.ended
  expect(readdirSync(approvals)).toEqual([])
  // What a crash left goes at the next start.
  mkdirSync(join(approvals, 'nexus-approval-old'))
  dropApprovals()
  expect(existsSync(approvals)).toBe(false)
}, 20_000)

it('an approval that nobody waits for any more is not kept', async () => {
  let end = (_: unknown) => {}
  const auth = someone()
  const { plans } = make(auth, { approve: () => ({ ended: new Promise((resolve) => (end = resolve)), cancel() {} }) })
  await plans.approve(MAX)
  auth.account = bo
  end({ kind: 'approved', token: token() })
  await settled(plans)
  expect(plans.view.approvals).toEqual([])
  await plans.approve(MAX)
  plans.cancel('claude')
  end({ kind: 'approved', token: token() })
  await plans.settle()
  expect(plans.view).toMatchObject({ approvals: [], approving: [] })
})

it('two windows that tell of the same sign-in begin one approval, and a new try begins another', async () => {
  let begun = 0
  let ended = 0
  const { plans } = make(someone(), { approve: () => (begun++, { ended: new Promise(() => {}), cancel: () => ended++ }) })
  await Promise.all([plans.approve({ ...MAX, after: 's_1' }), plans.approve({ ...MAX, after: 's_1' })])
  await vi.waitFor(() => expect(begun).toBe(1))
  // Also once the first is under way.
  await plans.approve({ ...MAX, after: 's_1' })
  expect([begun, ended]).toEqual([1, 0])
  // "Try again" follows no sign-in.
  await plans.approve(MAX)
  expect([begun, ended]).toEqual([2, 1])
  await plans.approve({ ...MAX, after: 's_2' })
  expect(begun).toBe(3)
})

it('keeps several accounts, and connecting one again replaces its token', async () => {
  const { plans } = make()
  for (const asked of [MAX, { agent: 'claude', account: 'a_2', email: 'ana@home.test' }, { agent: 'claude', account: 'a_9', email: 'ANA@acme.test' }]) {
    await plans.approve(asked)
    await settled(plans)
  }
  expect(plans.view.approvals.map(({ account, email }) => [account, email])).toEqual([['a_9', 'ANA@acme.test'], ['a_2', 'ana@home.test']])
  await plans.forget(plans.view.approvals[1]!.id)
  expect((await plans.look()).approvals.map(({ account }) => account)).toEqual(['a_9'])
})

it('signing out, and another person, take every token away. A sign-in that ran out does not', async () => {
  const auth = someone()
  const { plans, keys } = make(auth)
  const connect = async () => {
    await plans.approve(MAX)
    await settled(plans)
    return plans.view.approvals[0]!.id
  }
  let id = await connect()
  auth.account = null as never
  expect((await plans.look()).approvals).toEqual([])
  auth.account = ana
  expect((await plans.look()).approvals).toHaveLength(1)
  auth.account = bo
  expect((await plans.look()).approvals).toEqual([])
  expect(await keys.get(id)).toBeUndefined()
  id = await connect()
  await plans.signedOut()
  expect(await keys.get(id)).toBeUndefined()
  expect((await plans.look()).approvals).toEqual([])
})


it('without an account nothing is approved: there is no cloud to use it in', async () => {
  const program = vi.fn(async () => '/claude')
  const { plans } = make(someone(null), { program })
  await expect(plans.approve(MAX)).rejects.toThrow('Sign in to Nexus')
  expect(program).not.toHaveBeenCalled()
  expect(plans.view).toMatchObject({ approvals: [], approving: [] })
})

it('a computer without a keychain says so, and keeps no token anywhere', async () => {
  const { plans } = make(someone(), {}, keychain('none'))
  await plans.approve(MAX)
  await settled(plans)
  expect(plans.view).toMatchObject({ approvals: [], approving: [{ state: 'failed', why: expect.stringContaining('no keychain') }] })
})

it('takes a copied token only when it asked for one', async () => {
  const { plans } = make(someone(), { approve: () => ({ ended: Promise.resolve({ kind: 'no-terminal' }), cancel() {} }) })
  await plans.copied(SECRET)
  expect(plans.view.approvals).toEqual([])
  await plans.approve(MAX)
  await settled(plans)
  expect(plans.view.approving[0]?.byCopy).toBe(true)
  await plans.copied(null)
  expect(plans.view.approving[0]?.why).toContain('Copy the whole token')
  await plans.copied(SECRET)
  expect(plans.view.approvals).toHaveLength(1)
  expect(JSON.stringify(views)).not.toContain(SECRET)
})

it('where the server keeps no ChatGPT login, connecting it keeps nothing: each machine asks for a code', async () => {
  const { plans, keys } = make()
  const set = vi.spyOn(keys, 'set')
  await plans.approve({ agent: 'codex', account: '', email: 'ana@acme.test' })
  expect(plans.view).toMatchObject({ approving: [], approvals: [{ agent: 'codex', account: '', email: 'ana@acme.test', kept: 'nowhere' }] })
  expect(set).not.toHaveBeenCalled()
})

it('offers only Claude’s own page, and reads a screen with colours', () => {
  expect(linkIn('go https://claude.com/cai/oauth/authorize?x=1 now')).toBe('https://claude.com/cai/oauth/authorize?x=1')
  for (const page of ['http://claude.com/oauth', 'https://claude.com.evil.test/oauth', 'https://claude.com@evil.test/oauth', 'https://evil.test/oauth?claude.com']) expect(linkIn(`${page} now`)).toBeUndefined()
  expect(tokenIn(plain(`\u001b[33m${SECRET}\u001b[39m\r\n`))?.same(token())).toBe(true)
  expect(howItEnded('sh: permission denied').kind).toBe('failed')
  expect(howItEnded('error: access_denied').kind).toBe('declined')
  expect(approvalEnv({ PATH: '/bin', ANTHROPIC_API_KEY: 'x', CLAUDE_CONFIG_DIR: 'x', NEXUS_API_KEY: 'x', AWS_PROFILE: 'x' })).toEqual({ PATH: '/bin' })
})
