import { MACHINE_GONE } from '@shared/rest/readyMachine'
import { newKey } from '@/services/core'
import { call } from '@/services/platform'
import { onScopeReset } from '../scope'

// While the person types the first message of a cloud session, the server may start its machine already. The app names the
// key that it will start the session with, and a start with that key finds the machine there. Nothing waits for it: when
// there is none, the start makes its own.

/** What a machine is made for. A start that asks for something else has a key of its own. */
export interface For {
  project?: string
  onPlan: boolean
}

/** The server ends a machine that nobody asked for again in 5 minutes. */
const LASTS = 4.5 * 60_000
/** Who types on asks for it again this often. */
const AGAIN = 2 * 60_000

let now: { of: string; key: string; at: number } | undefined
/** This server makes none: it is older, or the switch is off. */
let none = false
onScopeReset(() => {
  now = undefined
  none = false
})

const name = ({ project, onPlan }: For) => JSON.stringify([project ?? null, onPlan])

/** The person types the first message of such a session. */
export function typesFor(what: For): void {
  if (none) return
  const of = name(what)
  const lives = now && now.of === of && Date.now() - now.at < LASTS ? now : undefined
  if (lives && Date.now() - lives.at < AGAIN) return
  const mine = (now = { of, key: lives?.key ?? newKey(), at: Date.now() })
  void call('readyMachine.make', { ...what, key: mine.key }).catch((error: { status?: number }) => {
    if (error.status === 404) none = true
    if (now === mine) now = undefined
  })
}

/** The key to start such a session with, once. Undefined: any new one does. */
export function readyKey(what: For): string | undefined {
  const was = now
  now = undefined
  return was && was.of === name(what) && Date.now() - was.at < LASTS ? was.key : undefined
}

/** Starts with the key that has a machine, and with a new one when that machine is gone. */
export async function startReady<T>(what: For, start: (key?: string) => Promise<T>): Promise<T> {
  const key = readyKey(what)
  if (!key) return start()
  return start(key).catch((error: { code?: string }) => {
    if (error.code !== MACHINE_GONE) throw error
    return start()
  })
}
