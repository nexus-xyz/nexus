import { afterEach, beforeEach, expect, test, vi } from 'vitest'

// The page on the website: a browser with its own list of addresses, as small as it can be.

const boot = { v: 1, person: 'p_sam', org: 'acme', base: '/app', gateway: '/app/api/gateway/acme', core: '/app/api/core/acme', signIn: '/app/sign-in', signOut: '/app/sign-out', owns: [{ pattern: '' }, { pattern: '/sessions/:id', not: ['cloud'] }, { pattern: '/library' }] }
const ORIGIN = 'https://nexus.test'

function browser(at: string, data: object = boot) {
  const list = [{ url: new URL(at, ORIGIN), state: null as unknown }]
  let now = 0
  let popped = () => {}
  const [assign, open] = [vi.fn(), vi.fn()]
  vi.stubGlobal('document', { getElementById: () => ({ textContent: JSON.stringify(data) }) })
  vi.stubGlobal('window', { open, addEventListener: (name: string, fn: () => void) => name === 'popstate' && (popped = fn) })
  vi.stubGlobal('location', new Proxy({ assign }, { get: (own, key) => (key === 'assign' ? own.assign : list[now]!.url[key as keyof URL]) }))
  vi.stubGlobal('history', {
    get state() {
      return list[now]!.state
    },
    pushState: (state: unknown, _: string, to: string) => void (list.splice(now + 1), list.push({ url: new URL(to, ORIGIN), state }), now++),
    replaceState: (state: unknown, _: string, to: string) => void (list[now] = { url: new URL(to, ORIGIN), state }),
    go: (steps: number) => {
      if (!list[now + steps]) return
      now += steps
      popped()
    },
  })
  return { assign, open, bar: () => `${list[now]!.url.pathname}${list[now]!.url.search}${list[now]!.url.hash}`, length: () => list.length }
}

beforeEach(() => vi.resetModules())
afterEach(() => vi.unstubAllGlobals())

test('a view has its own address, and Back and Forward go through the views', async () => {
  const { bar } = browser('/app/acme/sessions/cs_1')
  const { pathBar: addressBar } = await import('./siteBar')
  const moved = vi.fn()
  addressBar.follow(moved)
  expect(addressBar.read()).toBe('/session/cs_1')
  addressBar.say('/session/cs_1', 'same')
  addressBar.say('/library', 'new')
  expect(bar()).toBe('/app/acme/library')
  addressBar.go(-1)
  expect(moved).toHaveBeenLastCalledWith('/session/cs_1', -1)
  addressBar.go(1)
  expect(moved).toHaveBeenLastCalledWith('/library', 1)
})

test('an old address becomes the one of now, and Back does not stop at it', async () => {
  const { bar, length } = browser('/app/acme/sessions/cloud/cs_9')
  const { pathBar: addressBar } = await import('./siteBar')
  addressBar.say(addressBar.read()!, 'same')
  expect([bar(), length()]).toEqual(['/app/acme/sessions/cs_9', 1])
})

test("a page the website keeps opens in a new tab, and this one stays", async () => {
  const { assign, open, bar } = browser('/app/acme')
  const { pathBar: addressBar } = await import('./siteBar')
  expect(addressBar.enter('/session/cs_1')).toBe(true)
  expect(assign).not.toHaveBeenCalled()
  expect(addressBar.enter('/settings?section=billing')).toBe(false)
  expect(open).toHaveBeenCalledWith('/app/acme/settings/billing?view=website', '_blank', 'noopener')
  expect([addressBar.leaves('/settings?section=billing'), addressBar.leaves('/library')]).toEqual([true, false])
  expect([assign.mock.calls.length, bar()]).toEqual([0, '/app/acme'])
})

test("the person's cookie goes to no other site", async () => {
  for (const gateway of ['https://evil.test/v1', '//evil.test', '/\\evil.test']) {
    vi.resetModules()
    browser('/app/acme', { ...boot, gateway })
    await expect(import('./site')).rejects.toThrow('another site')
  }
})

test('a root workspace leaves the next organization’s address to the website', async () => {
  const { bar } = browser('/acme/sessions/cs_1', { ...boot, base: '' })
  const { orgPath } = await import('./site')
  const { pathBar } = await import('./siteBar')
  expect(pathBar.read()).toBe('/session/cs_1')
  pathBar.say('/library', 'new')
  expect(bar()).toBe('/acme/library')
  for (const org of ['beta', 'pricing', 'cloud', 'org_123']) expect(orgPath(org)).toBe(`/app/${org}`)
})

test('the public page stays on the website', async () => {
  browser('/acme', { ...boot, base: '', publicPage: '//elsewhere.test' })
  await expect(import('./site')).rejects.toThrow('another site')
})
