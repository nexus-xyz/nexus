// This device's localStorage. It can be missing or throw, so a read falls back and a write is best effort. What belongs
// to the device itself (the look, the shortcuts) is written from here. What belongs to a person goes through
// models/kept.ts. Never a secret.

const PREFIX = 'nexus.'

/** Reads `key` as JSON. `fallback` when it is missing, unreadable, or `valid` says no. */
export function readJson<T>(key: string, fallback: T, valid?: (value: unknown) => value is T): T {
  try {
    const raw = localStorage.getItem(PREFIX + key)
    if (raw === null) return fallback
    const value: unknown = JSON.parse(raw)
    return valid && !valid(value) ? fallback : (value as T)
  } catch {
    return fallback
  }
}

let resting = false
/** The person signed out: this page writes nothing until they are back, or it would bring back what was just deleted. */
export const writeNothing = (yes: boolean) => void (resting = yes)

/** False once they signed out, for what is not written from here. */
export const mayWrite = () => !resting

/** Answers whether it is there now: the storage can be full or gone. */
export function writeJson(key: string, value: unknown): boolean {
  if (resting) return false
  try {
    localStorage.setItem(PREFIX + key, JSON.stringify(value))
    return true
  } catch {
    return false
  }
}

export function forget(key: string) {
  clearTimeout(waiting.get(key)?.timer)
  waiting.delete(key)
  try {
    localStorage.removeItem(PREFIX + key)
  } catch {
    // Nothing to forget then.
  }
}

/** Every key that starts with `prefix`, without it. */
export function keysUnder(prefix: string): string[] {
  try {
    const all = Array.from({ length: localStorage.length }, (_, at) => localStorage.key(at)!)
    return all.filter((key) => key.startsWith(PREFIX + prefix)).map((key) => key.slice(PREFIX.length + prefix.length))
  } catch {
    return []
  }
}

/** Hears what other windows write. A cleared storage says nothing: what is on the screen stays. */
export function onOtherWindow(listener: (key: string) => void) {
  if (typeof window !== 'undefined') window.addEventListener('storage', ({ key }) => key?.startsWith(PREFIX) && listener(key.slice(PREFIX.length)))
}

const waiting = new Map<string, { timer: ReturnType<typeof setTimeout>; value: unknown }>()

/** Writes the last value once changes pause, and when the window goes away. */
export const debouncedWriter =
  (key: string, ms = 400) =>
  (value: unknown) => {
    clearTimeout(waiting.get(key)?.timer)
    waiting.set(key, { value, timer: setTimeout(() => flush(key), ms) })
  }

function flush(key: string) {
  const one = waiting.get(key)
  if (!one) return
  clearTimeout(one.timer)
  waiting.delete(key)
  writeJson(key, one.value)
}
if (typeof window !== 'undefined') window.addEventListener('pagehide', () => [...waiting.keys()].forEach(flush))
