import { readJson } from '@/services/persist'
import { call } from '@/services/platform'
import { scopeKey } from '../account'
import { flushKept, isWritten, kept } from '../kept'
import { onScopeReset, samePerson } from '../scope'
import type { Unsent } from '../sessions/outbox'

interface Receipt {
  session: string
  message: string
  after?: number
  project?: string
  picture: string | null
}
export interface Handoff {
  session: string
  notes: Record<string, Receipt>
}
const options = { stays: true, session: (_: string, entry: { session: string }) => entry.session }
export const receipts = kept<Receipt>('filmSent', options)
const moving = kept<Handoff>('filmSending', { ...options, words: true })

function read<T>(name: string, id: string) {
  const scope = scopeKey()
  if (!scope) return null
  return readJson<T | null>(`kept/${encodeURIComponent(scope)}/${name}/${id}`, null)
}

export function reserve(message: string, entry: Handoff) {
  moving.put(message, entry)
  flushKept()
  return isWritten('filmSending', message) && JSON.stringify(read('filmSending', message)) === JSON.stringify(entry)
}

// If the release did not stick, the verified entry on disk still needs this handoff to resume.
export function forgetHandoff(message: string) {
  flushKept()
  if (read<Unsent>('unsent', message)?.preparing) return
  moving.put(message, undefined)
  flushKept()
}

export async function durable(message: string, one: Unsent) {
  if (!isWritten('unsent', message)) return false
  await call('app.keepStorage')
  return JSON.stringify(read('unsent', message)) === JSON.stringify(one)
}

const recorded = ([id, receipt]: [string, Receipt]) => read<Receipt>('filmSent', id)?.message === receipt.message

// All pictures were published before the first receipt. A crash can leave just that one.
export function published(entry: Handoff) {
  return Object.entries(entry.notes).some(recorded)
}

export function record(entry: Handoff) {
  const missing = Object.entries(entry.notes).filter((one) => !recorded(one))
  if (!missing.length) return true
  receipts.putAll(Object.fromEntries(missing))
  if (missing.every(recorded)) return true
  receipts.putAll(Object.fromEntries(missing.map(([id]) => [id, undefined])))
  return false
}

// Recovery is rare. Do not load the sender or enumerate storage on a normal startup.
function recover() {
  const scope = scopeKey()
  if (!scope) return
  const same = samePerson()
  for (const [message, entry] of Object.entries(moving.getState())) {
    if (!entry || !navigator.locks) continue
    void navigator.locks.request(`nexus.video.${scope}.${entry.session}`, async () => {
      if (!same() || !read('filmSending', message)) return
      const one = read<Unsent>('unsent', message)
      if (one && one.session === entry.session && one.key === message) {
        if (one.preparing) {
          const { complete } = await import('./notesSend')
          if (same()) await complete(message, entry)
          return
        }
        // A previous build already published before putting the outbox entry.
        if (!record(entry)) return
      }
      forgetHandoff(message)
    }).catch(() => {})
  }
}
onScopeReset(recover)
recover()
