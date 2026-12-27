import { type ErrorSeen, keyOf, tellNow } from '@shared/errorReport'
import { sendAll } from './windows'

// What broke in main or in the host waits here for a window, which knows whether it may be sent (models/errors).

const MOST = 20
let waiting: ErrorSeen[] = []
let told: Record<string, number> = {}

export function noteError(seen: ErrorSeen | undefined) {
  const next = seen && tellNow(told, keyOf(seen), Date.now())
  if (!next) return
  told = next
  waiting = [...waiting, seen].slice(-MOST)
  sendAll('app.errorSeen', null)
}

export function takeErrors(): ErrorSeen[] {
  const taken = waiting
  waiting = []
  return taken
}
