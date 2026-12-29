import type WebSocket from 'ws'
import type { ActiveSecret, ActiveSecrets } from '@shared/contract'

// The secret files that agents hold on an engine, listed and revoked over version 1 of its protocol: version 2 has no
// word for them. The engine of this computer, or the one of a cloud machine through Gateway's relay.

/** The engine's words (crates/nexus-workbench/src/secret_files/grants.rs). */
const FEATURE = 'active-secret-grants'
const SNAPSHOT = 'host_active_secrets'
const REVOKE = 'host_revoke_secrets'
const CHANGED = 'host:secrets_changed'

const ANSWER_MS = 15_000
/** How long one question waits for a change. */
const WAIT_MS = 60_000

/** A connection that has not said hello yet. */
export interface Line {
  socket: WebSocket
  token: string
}

interface Engine {
  call(call: string, args: unknown): Promise<unknown>
  /** How often the engine said that its list changed. */
  changes(): number
  /** Resolves at the next such word, or after `ms`. */
  change(ms: number): Promise<void>
}

interface Frame {
  id?: number
  ok?: unknown
  error?: string
  event?: string
  hello?: { features?: string[] }
}

/** Says hello, runs `work` if the engine has the list, and hangs up. Undefined: it has no such list. */
async function talk<T>({ socket, token }: Line, work: (engine: Engine) => Promise<T>): Promise<T | undefined> {
  const calls = new Map<number, { done(value: unknown): void; fail(error: Error): void }>()
  const waits = new Set<() => void>()
  let changes = 0
  let last = 0
  let greeted!: (features: string[]) => void
  let broke!: (error: Error) => void
  const hello = new Promise<string[]>((resolve, reject) => ((greeted = resolve), (broke = reject)))
  const over = (error: Error) => {
    broke(error)
    for (const one of calls.values()) one.fail(error)
    for (const wake of waits) wake()
  }
  const late = setTimeout(() => over(new Error('The background service did not answer.')), ANSWER_MS)
  socket.on('error', over)
  socket.on('close', () => over(new Error('The background service closed the connection.')))
  socket.on('open', () => socket.send(JSON.stringify({ hello: { token, protocol: 1, clientFeatures: [FEATURE] } })))
  socket.on('message', (data) => {
    const frame = JSON.parse(String(data)) as Frame
    if (frame.hello) return greeted(frame.hello.features ?? [])
    if (frame.event === CHANGED) {
      changes += 1
      for (const wake of waits) wake()
    } else if (frame.id !== undefined) {
      const one = calls.get(frame.id)
      if (frame.error === undefined) one?.done(frame.ok)
      else one?.fail(new Error(frame.error))
    } else if (frame.error !== undefined) over(new Error(frame.error))
  })
  try {
    const features = await hello
    clearTimeout(late)
    if (!features.includes(FEATURE)) return undefined
    return await work({
      call: (call, args) =>
        new Promise((resolve, reject) => {
          const id = ++last
          const timer = setTimeout(() => reject(new Error('The background service did not answer.')), ANSWER_MS)
          const end = () => (clearTimeout(timer), calls.delete(id))
          calls.set(id, { done: (value) => (end(), resolve(value)), fail: (error) => (end(), reject(error)) })
          socket.send(JSON.stringify({ id, call, args }))
        }),
      changes: () => changes,
      change: (ms) =>
        new Promise((resolve) => {
          const wake = () => (clearTimeout(timer), waits.delete(wake), resolve())
          const timer = setTimeout(wake, ms)
          waits.add(wake)
        }),
    })
  } finally {
    clearTimeout(late)
    socket.close()
  }
}

interface Row {
  id: string
  thread: string
  name: string
  remaining: { secs: number; nanos: number }
  removal_failed: boolean
}

/** `thread`: only what this one holds. With `seen`, the answer waits until the list is another one than that. */
export async function activeSecrets(line: Line, thread: string | undefined, seen: string | undefined, wait = WAIT_MS): Promise<ActiveSecrets> {
  const answer = await talk(line, async (engine) => {
    const until = Date.now() + wait
    for (;;) {
      const before = engine.changes()
      const rows = (await engine.call(SNAPSHOT, null)) as Row[]
      const secrets = rows
        .filter((row) => thread === undefined || row.thread === thread)
        .map((row): ActiveSecret => ({ id: row.id, thread: row.thread, name: row.name, ms: row.remaining.secs * 1000 + Math.ceil(row.remaining.nanos / 1e6), failed: row.removal_failed }))
      const now = JSON.stringify(secrets.map((one) => [one.id, one.failed]))
      const left = until - Date.now()
      if (now !== seen || left <= 0) return { secrets, seen: now }
      if (engine.changes() === before) await engine.change(left)
    }
  })
  return answer ?? { secrets: [] }
}

export async function revokeSecrets(line: Line, secrets: Pick<ActiveSecret, 'id' | 'thread'>[]): Promise<void> {
  const done = await talk(line, async (engine) => {
    for (const thread of new Set(secrets.map((one) => one.thread))) await engine.call(REVOKE, { thread, ids: secrets.filter((one) => one.thread === thread).map((one) => one.id) })
    return true
  })
  if (!done) throw new Error('This computer cannot revoke secrets.')
}
