import { readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { app } from 'electron'
import type { ErrorSeen } from '@shared/errorReport'
import { redact } from '@shared/redact'
import type { CrashSeen, Resumable } from '@shared/contract'
import { log } from './log'

// What one run of the app leaves for the next: the crash it saw, and the agents an update stopped.

const at = (name: string) => join(app.getPath('userData'), name)
const write = (name: string, value: unknown) => {
  try {
    writeFileSync(at(name), JSON.stringify(value))
  } catch (error) {
    log('warn', `${name} wasn't saved: ${(error as Error).message}`)
  }
}
function take<T>(name: string): T | null {
  try {
    const value = JSON.parse(readFileSync(at(name), 'utf8')) as T
    rmSync(at(name), { force: true })
    return value
  } catch {
    return null
  }
}

let kept = false
/** Only the first crash of a run is kept. No content: a name, and one line with what could name a thing taken out. */
export function rememberCrash(name: string, message: string, seen?: ErrorSeen) {
  if (kept) return
  kept = true
  write('last-crash.json', { name: redact(name), message: redact(message), occurredAt: new Date().toISOString(), appVersion: app.getVersion(), ...(seen && { seen: { ...seen, version: app.getVersion() } }) } satisfies CrashSeen)
}
export const takeCrash = () => take<CrashSeen>('last-crash.json')

export function rememberAgents(sessions: Resumable['sessions']) {
  if (sessions.length) write('restart.json', { version: app.getVersion(), sessions } satisfies Resumable)
}
/** The host looks for agents of the app whose place this one took. The first start brings its sessions first. */
const LOOKS_MS = 120_000
let found = () => {}
let looking: Promise<unknown> | undefined
export const expectAgents = () => void (looking = Promise.race([new Promise<void>((resolve) => (found = resolve)), new Promise((resolve) => setTimeout(resolve, LOOKS_MS).unref())]))
export function leaveAgents(sessions: Resumable['sessions']) {
  if (sessions.length) write('restart.json', { version: 'older', sessions } satisfies Resumable)
  found()
}

/** Only once the update is in: the same version means the restart did not happen yet. */
export async function takeAgents(): Promise<Resumable | null> {
  await looking
  const left = take<Resumable>('restart.json')
  return left && left.version !== app.getVersion() ? left : null
}
