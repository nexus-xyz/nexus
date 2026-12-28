import { expect, test, vi } from 'vitest'
import type { Account } from '@shared/contract'
import { GatewayError } from '@shared/gateway'
import { SiteSession } from './siteSession'

const sam = { gateway: 'https://nexus.test', user: 'u_sam', org: 'org_acme' } as Account
const refusal = (status: number, code: string | null = null) => new GatewayError('no', status, code, null)

function setUp(...answers: (Account | GatewayError)[]) {
  const [tell, startOver] = [vi.fn(), vi.fn()]
  const account = vi.fn(async () => {
    const next = answers.length > 1 ? answers.shift()! : answers[0]!
    if (next instanceof GatewayError) throw next
    return next
  })
  return { tell, startOver, account, session: new SiteSession({ account }, { whose: { person: 'p_sam', org: 'acme' }, startOver, ui: 'https://nexus.test/app', tell, wait: 1 }) }
}

test('a Nexus that is down is not a person who is signed out', async () => {
  const { session, account } = setUp(refusal(0), refusal(503), sam)
  expect(await session.read()).toEqual({ status: 'signed-in', account: { ...sam, ui: 'https://nexus.test/app' } })
  expect(account).toHaveBeenCalledTimes(3)
})

test('a sign-in that ended while the page was open is said once, and one that came back too', async () => {
  const { session, tell } = setUp(sam, refusal(401), sam)
  await session.read()
  session.check()
  session.check()
  await vi.waitFor(() => expect(tell.mock.calls).toEqual([[{ status: 'signed-out', expired: true }]]))
  session.check()
  session.retry()
  await vi.waitFor(() => expect(tell).toHaveBeenLastCalledWith(expect.objectContaining({ status: 'signed-in' })))
  expect(tell).toHaveBeenCalledTimes(2)
})

test('one refused call signs nobody out while the sign-in is good', async () => {
  const { session, tell, account } = setUp(sam)
  await session.read()
  session.check()
  await vi.waitFor(() => expect(account).toHaveBeenCalledTimes(2))
  await new Promise((resolve) => setTimeout(resolve, 5))
  expect(tell).not.toHaveBeenCalled()
})

test('someone who was taken out of the organization reads that, not "sign in"', async () => {
  const { session } = setUp(refusal(403, 'not_a_member'))
  expect(await session.read()).toEqual({ status: 'signed-out', noAccess: true })
})

test('a live connection that is refused asks who it is', async () => {
  const { session, account } = setUp(sam)
  await session.read()
  class Socket {
    onopen = null
    onmessage = null
    onclose: ((event: { code: number }) => void) | null = null
    constructor() {
      queueMicrotask(() => this.onclose?.({ code: 1008 }))
    }
  }
  const closed = vi.fn()
  session.core('wss://nexus.test/core', Socket as never).open({ open() {}, text() {}, closed })
  await vi.waitFor(() => expect(account).toHaveBeenCalledTimes(2))
  // The sign-in is good, so it is a dropped line: the client connects again (patient.ts).
  await vi.waitFor(() => expect(closed).toHaveBeenCalledWith(undefined))
})

test('the greeting says whose page it is, and only the greeting', async () => {
  const { session } = setUp(sam)
  const sent: string[] = []
  class Socket {
    onopen: (() => void) | null = null
    constructor() {
      queueMicrotask(() => this.onopen?.())
    }
    send = (text: string) => sent.push(text)
  }
  const socket = session.core('wss://nexus.test/core', Socket as never).open({
    open() {
      socket.send('{"hello":{"protocol":1}}')
      socket.send('{"id":1}')
    },
    text() {},
    closed() {},
  })
  await vi.waitFor(() => expect(sent).toHaveLength(2))
  expect(sent.map((one) => JSON.parse(one) as unknown)).toEqual([{ hello: { protocol: 1, person: 'p_sam', org: 'acme' } }, { id: 1 }])
})

test('a page of somebody else starts over, whether a call or the live connection says it', async () => {
  const { session, startOver, account } = setUp(sam)
  await session.read()
  session.check('another_person')
  expect(startOver).toHaveBeenCalledTimes(1)
  class Socket {
    onclose: ((event: { code: number }) => void) | null = null
    constructor() {
      queueMicrotask(() => this.onclose?.({ code: 4003 }))
    }
  }
  const closed = vi.fn()
  session.core('wss://nexus.test/core', Socket as never).open({ open() {}, text() {}, closed })
  await vi.waitFor(() => expect(startOver).toHaveBeenCalledTimes(2))
  // The client would try again, and nobody is asked who it is: the page is on its way out.
  expect(closed).not.toHaveBeenCalled()
  expect(account).toHaveBeenCalledTimes(1)
})

test('a tab that comes back asks until Nexus answers', async () => {
  const { session, tell } = setUp(sam, refusal(503), refusal(0), sam)
  await session.read()
  session.leave()
  session.back()
  await vi.waitFor(() => expect(tell).toHaveBeenLastCalledWith(expect.objectContaining({ status: 'signed-in' })))
})

test('a person who signed out is not back because someone looks at the tab', async () => {
  const { session, tell, account } = setUp(sam)
  await session.read()
  session.leave()
  expect(tell).toHaveBeenLastCalledWith({ status: 'signed-out', leaves: true })
  session.retry()
  session.check()
  expect(account).toHaveBeenCalledTimes(1)
  session.back()
  await vi.waitFor(() => expect(tell).toHaveBeenLastCalledWith(expect.objectContaining({ status: 'signed-in' })))
})

test('an organization that has the app no more: the page leaves for the website, and nobody is signed out', async () => {
  const { session: _, ...rest } = setUp(sam)
  const appOff = vi.fn()
  const session = new SiteSession({ account: rest.account }, { whose: { person: 'p_sam', org: 'acme' }, startOver: rest.startOver, appOff, ui: 'https://nexus.test/app', tell: rest.tell })
  await session.read()
  session.check('app_off')
  expect(appOff).toHaveBeenCalledTimes(1)
  expect([rest.tell, rest.startOver].map(({ mock }) => mock.calls.length)).toEqual([0, 0])
})

test('while Nexus is away the screen says so, waits as long as the server says, and goes on by itself', async () => {
  const slow = new GatewayError('busy', 429, 'rate_limited', null, 500)
  const { session, tell, account } = setUp(slow, sam)
  const started = Date.now()
  const read = session.read()
  await vi.waitFor(() => expect(tell).toHaveBeenCalledWith(expect.objectContaining({ status: 'checking', away: 'busy' })))
  // Pressed early, it does not knock before the server's time.
  session.again()
  expect(account).toHaveBeenCalledTimes(1)
  expect(await read).toMatchObject({ status: 'signed-in' })
  expect(Date.now() - started).toBeGreaterThanOrEqual(499)
})
