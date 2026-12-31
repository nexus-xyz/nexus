import WebSocket from 'ws'
import type { Gateway } from '@shared/gateway'
import type { CloudMachine } from '@shared/rest/cloud'
import { seg } from '@shared/rest/read'

// Trust carried to a cloud copy, as the GPUI app does (apps/desktop/src/workspace/trust_carry.rs). A cloud machine that
// Gateway started for a session of a Gateway project clones the project, and that clone starts with no answer, so its
// sessions start no other session (crates/nexus-workbench/src/linked/caller_trust.rs). When the person trusted the
// project's own folders on this computer, the renderer names that project's cloud sessions (features/projects/trust.ts)
// and the host writes Trust to the projects their machines run them in.
//
// It goes through Gateway's relay, as a plan's token does (./plans/machine.ts). Only a machine that is up is reached:
// the relay wakes no machine, and a sleeping one is tried again later. The machine's answer is read first, and only a
// project with no answer gets Trust: Don't trust, or Trust already there, stays as it is.

export type Ask = (call: string, args: Record<string, unknown>) => Promise<unknown>
/** One connection to a machine's engine. */
export interface Link {
  ask: Ask
  close(): void
}
export type Dial = (machine: string) => Promise<Link>

/** What one session's check found. `settled`: nothing more to do until the person trusts again. `again`: try later. */
export type Carried = 'settled' | 'again'

/** Machines that will not come back: their sessions have nothing left to trust. */
const GONE = ['failed', 'gone']
/** A connection that takes longer than this has another problem. */
const WAIT_MS = 20_000

/** The projects of the machine's sessions, and the project its own setup cloned. */
async function projectsOn(ask: Ask): Promise<string[]> {
  const threads = (await ask('wb_threads', {})) as { projectId?: unknown }[] | null
  const setup = (await ask('wb_cloud_setup', {}).catch(() => null)) as { project?: { id?: unknown } | null } | null
  const ids = [...(threads ?? []).map(({ projectId }) => projectId), setup?.project?.id]
  return [...new Set(ids.filter((id): id is string => typeof id === 'string' && !!id))]
}

/** Writes Trust to each project of the machine that has no answer. */
export async function carryTo(ask: Ask): Promise<void> {
  for (const projectId of await projectsOn(ask)) {
    const { trusted } = ((await ask('wb_project_claude_trust', { projectId })) ?? {}) as { trusted?: boolean | null }
    if (trusted === null || trusted === undefined) await ask('wb_project_claude_trust_set', { projectId, trusted: true })
  }
}

/** Carries Trust to the machine of each session. Answers, by session, what it found. */
export async function carryTrust(sessions: readonly string[], machines: readonly CloudMachine[], dial: Dial): Promise<Record<string, Carried>> {
  const found: Record<string, Carried> = {}
  await Promise.all(
    sessions.map(async (session) => {
      const machine = machines.find((one) => one.session === session)
      if (!machine || GONE.includes(machine.state)) return void (found[session] = machine ? 'settled' : 'again')
      if (machine.state !== 'ready' || machine.online !== true) return void (found[session] = 'again')
      let link: Link | undefined
      try {
        link = await dial(machine.id)
        await carryTo(link.ask)
        found[session] = 'settled'
      } catch (error) {
        console.warn(`Couldn't carry trust to the cloud machine ${machine.id}: ${(error as Error).message}`)
        found[session] = 'again'
      } finally {
        link?.close()
      }
    }),
  )
  return found
}

/** A connection to the engine of `machine`, through Gateway's relay. Gateway knows the person, so the machine asks for no token. */
export function dialGateway(gateway: Gateway): Dial {
  return (machine) => {
    const safe = gateway.forSecret()
    if (!safe) return Promise.reject(new Error("The connection to this Nexus server isn't encrypted."))
    const socket = new WebSocket(`${safe.base.replace(/^http/, 'ws').replace(/\/+$/, '')}/v1/cloud/machines/${seg(machine)}/connect`, {
      headers: { ...(safe.token && { authorization: `Bearer ${safe.token}` }), 'x-nexus-client': safe.client },
      handshakeTimeout: WAIT_MS,
      perMessageDeflate: false,
    })
    return linkOver(socket)
  }
}

/** Says hello on `socket`, then asks one call at a time. */
export function linkOver(socket: WebSocket, wait = WAIT_MS): Promise<Link> {
  const waiting = new Map<number, { resolve(value: unknown): void; reject(error: Error): void; timer: ReturnType<typeof setTimeout> }>()
  let last = 0
  let ended: Error | undefined
  const end = (error: Error) => {
    ended ??= error
    for (const { reject, timer } of waiting.values()) {
      clearTimeout(timer)
      reject(error)
    }
    waiting.clear()
  }
  const close = () => {
    end(new Error('The connection to the machine was closed.'))
    socket.removeAllListeners('message')
    socket.on('error', () => {})
    socket.close()
  }
  const ask: Ask = (call, args) => {
    if (ended) return Promise.reject(ended)
    const id = ++last
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        waiting.delete(id)
        reject(new Error("The machine didn't answer."))
      }, wait)
      waiting.set(id, { resolve, reject, timer })
      socket.send(JSON.stringify({ id, call, args }))
    })
  }
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => fail(new Error("The machine didn't answer.")), wait)
    const fail = (error: Error) => {
      clearTimeout(timer)
      end(error)
      reject(error)
      socket.removeAllListeners('message')
      socket.on('error', () => {})
      socket.terminate()
    }
    socket.on('error', (error) => fail(error))
    socket.on('close', () => fail(new Error('The machine closed the connection.')))
    socket.on('open', () => socket.send(JSON.stringify({ hello: { token: '', protocol: 1 } })))
    socket.on('message', (data) => {
      const frame = JSON.parse(String(data)) as { id?: number; ok?: unknown; error?: string; hello?: unknown }
      if (frame.hello) {
        clearTimeout(timer)
        socket.removeAllListeners('error')
        socket.removeAllListeners('close')
        socket.on('error', (error) => end(error))
        socket.on('close', () => end(new Error('The machine closed the connection.')))
        return resolve({ ask, close })
      }
      if (frame.id === undefined) {
        if (frame.error !== undefined) fail(new Error(frame.error))
        return
      }
      const one = waiting.get(frame.id)
      if (!one) return
      waiting.delete(frame.id)
      clearTimeout(one.timer)
      if (frame.error !== undefined) one.reject(new Error(frame.error))
      else one.resolve(frame.ok)
    })
  })
}
