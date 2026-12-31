import type { IncomingHttpHeaders } from 'node:http'
import { afterAll, beforeEach, expect, it, vi } from 'vitest'
import { type WebSocket, WebSocketServer } from 'ws'
import { Gateway, GatewayError } from '@shared/gateway'
import { readMachines } from '@shared/rest/cloud'
import { carryTo, carryTrust, dialGateway } from './cloudTrust'
import { projectHandlers } from './rpc/project'

// Trust carried to a cloud copy (cloudTrust.ts): a machine that is up takes Trust for each of its projects with no
// answer, through Gateway's relay. A sleeping one is not reached, and an answer the machine has stays.

/** A cloud machine's engine: its sessions' projects, its setup's project, and each project's answer. */
interface Engine {
  threads: { projectId: string }[]
  setup: string | null
  trust: Record<string, boolean | null>
}
let engines: Record<string, Engine>
/** What each machine was asked, in order. */
const asked: { machine: string; call: string; args: Record<string, unknown> }[] = []
const dialed: { path: string; headers: IncomingHttpHeaders; hello: unknown }[] = []

function answer(engine: Engine, call: string, args: Record<string, unknown>): unknown {
  const id = String(args.projectId)
  if (call === 'wb_threads') return engine.threads
  if (call === 'wb_cloud_setup') return engine.setup ? { state: 'ready', project: { id: engine.setup } } : { state: 'idle', project: null }
  if (call === 'wb_project_claude_trust') return { trusted: engine.trust[id] ?? null }
  if (call === 'wb_project_claude_trust_set') return (engine.trust[id] = args.trusted as boolean), { trusted: args.trusted }
  throw new Error(`unknown call ${call}`)
}

/** Gateway's relay with each machine's engine behind it. */
const relay = new WebSocketServer({ port: 0, host: '127.0.0.1' })
await new Promise((resolve) => relay.once('listening', resolve))
relay.on('connection', (socket: WebSocket, request) => {
  const machine = decodeURIComponent(/\/v1\/cloud\/machines\/([^/]+)\/connect/.exec(request.url!)![1]!)
  socket.on('message', (data) => {
    const frame = JSON.parse(String(data)) as { hello?: unknown; id: number; call: string; args: Record<string, unknown> }
    if (frame.hello) {
      dialed.push({ path: request.url!, headers: request.headers, hello: frame.hello })
      return socket.send(JSON.stringify({ hello: { version: 'x' } }))
    }
    asked.push({ machine, call: frame.call, args: frame.args })
    try {
      socket.send(JSON.stringify({ id: frame.id, ok: answer(engines[machine]!, frame.call, frame.args) }))
    } catch (error) {
      socket.send(JSON.stringify({ id: frame.id, error: (error as Error).message }))
    }
  })
})
const base = `http://127.0.0.1:${(relay.address() as { port: number }).port}`
afterAll(() => relay.close())

const gateway = () => new Gateway({ base, token: 'nexus-token', client: 'test/1' })
const up = (id: string, session: string) => ({ id, sessionId: session, state: 'ready', hostOnline: true })

beforeEach(() => {
  asked.length = dialed.length = 0
  engines = {
    cm_1: { threads: [{ projectId: 'p_app' }, { projectId: 'p_app' }], setup: 'p_app', trust: {} },
    cm_2: { threads: [{ projectId: 'p_two' }], setup: null, trust: { p_two: true } },
  }
})

it('writes Trust to each project of a machine that is up, read first, through the relay as the person', async () => {
  const found = await carryTrust(['cs_1'], readMachines({ machines: [up('cm_1', 'cs_1')] }), dialGateway(gateway()))
  expect(found).toEqual({ cs_1: 'settled' })
  expect(asked.map(({ call }) => call)).toEqual(['wb_threads', 'wb_cloud_setup', 'wb_project_claude_trust', 'wb_project_claude_trust_set'])
  expect(asked.at(-1)!.args).toEqual({ projectId: 'p_app', trusted: true })
  expect(engines.cm_1!.trust).toEqual({ p_app: true })
  expect(dialed).toEqual([{ path: '/v1/cloud/machines/cm_1/connect', headers: expect.objectContaining({ authorization: 'Bearer nexus-token', 'x-nexus-client': 'test/1' }), hello: { token: '', protocol: 1 } }])
})

it("never changes an answer the machine has: Trust stays, and Don't trust stays", async () => {
  engines.cm_1!.trust = { p_app: false }
  await carryTrust(['cs_1', 'cs_2'], readMachines({ machines: [up('cm_1', 'cs_1'), up('cm_2', 'cs_2')] }), dialGateway(gateway()))
  expect(asked.filter(({ call }) => call === 'wb_project_claude_trust_set')).toEqual([])
  expect(engines.cm_1!.trust).toEqual({ p_app: false })
  expect(engines.cm_2!.trust).toEqual({ p_two: true })
})

it('reaches no machine that sleeps or is not up yet, and tries it again later; one that is gone is settled', async () => {
  const machines = readMachines({
    machines: [
      { id: 'cm_1', sessionId: 'cs_1', state: 'sleeping', hostOnline: false },
      { id: 'cm_2', sessionId: 'cs_2', state: 'ready', hostOnline: false },
      { id: 'cm_3', sessionId: 'cs_3', state: 'gone' },
    ],
  })
  const dial = vi.fn(dialGateway(gateway()))
  expect(await carryTrust(['cs_1', 'cs_2', 'cs_3', 'cs_4'], machines, dial)).toEqual({ cs_1: 'again', cs_2: 'again', cs_3: 'settled', cs_4: 'again' })
  expect(dial).not.toHaveBeenCalled()
})

it('a machine that fails a call is tried again, and the others still get their answer', async () => {
  engines.cm_2!.threads = [{ projectId: 'p_broken' }]
  const ask = { wb_project_claude_trust: 'The store is read-only.' }
  const dial = dialGateway(gateway())
  const failing = async (machine: string) => {
    const link = await dial(machine)
    return { ...link, ask: async (call: string, args: Record<string, unknown>) => (machine === 'cm_2' && call in ask ? Promise.reject(new Error(ask[call as keyof typeof ask])) : link.ask(call, args)) }
  }
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
  const found = await carryTrust(['cs_1', 'cs_2'], readMachines({ machines: [up('cm_1', 'cs_1'), up('cm_2', 'cs_2')] }), failing)
  expect(found).toEqual({ cs_1: 'settled', cs_2: 'again' })
  expect(engines.cm_1!.trust).toEqual({ p_app: true })
  expect(warn).toHaveBeenCalledWith(expect.stringContaining('The store is read-only.'))
  warn.mockRestore()
})

it('the setup project counts too, before any session ran there', async () => {
  const trust: Record<string, boolean | null> = {}
  await carryTo(async (call, args) => answer({ threads: [], setup: 'p_fresh', trust }, call, args))
  expect(trust).toEqual({ p_fresh: true })
})

it('the host handler reads the machines from Gateway and finds none when cloud machines are off', async () => {
  const off = gateway()
  off.get = (async () => {
    throw new GatewayError('Cloud machines are off.', 404, null, null)
  }) as never
  expect(await projectHandlers['project.carryTrust']({ sessions: ['cs_1'] }, { auth: { gateway: off } } as never)).toEqual({ cs_1: 'settled' })
  expect(asked).toEqual([])
  const on = gateway()
  on.get = (async () => ({ machines: [up('cm_1', 'cs_1')] })) as never
  expect(await projectHandlers['project.carryTrust']({ sessions: ['cs_1'] }, { auth: { gateway: on } } as never)).toEqual({ cs_1: 'settled' })
  expect(engines.cm_1!.trust).toEqual({ p_app: true })
})
