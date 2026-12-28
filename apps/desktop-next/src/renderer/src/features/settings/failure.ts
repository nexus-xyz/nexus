import { useId, useLayoutEffect, useRef, useSyncExternalStore } from 'react'

// Parts of a page that failed for the same reason say it once, and that one Try again reads them all.

const failed = new Map<string, { reason: string; retry: () => void }>()
const listeners = new Set<() => void>()
const subscribe = (listener: () => void) => {
  listeners.add(listener)
  return () => void listeners.delete(listener)
}
const changed = () => listeners.forEach((listener) => listener())

/** `reason` is what Gateway said, or undefined while nothing failed. `said`: another part of the page says it. */
export function useFailure(reason: string | undefined, retry: () => unknown) {
  const id = useId()
  const latest = useRef(retry)
  useLayoutEffect(() => {
    latest.current = retry
  })
  useLayoutEffect(() => {
    if (reason === undefined) return
    failed.set(id, { reason, retry: () => void latest.current() })
    changed()
    return () => {
      failed.delete(id)
      changed()
    }
  }, [id, reason])
  const said = useSyncExternalStore(subscribe, () => {
    for (const [key, one] of failed) if (one.reason === reason) return key !== id
    return false
  })
  const retryAll = () => [...failed.values()].forEach((one) => one.reason === reason && one.retry())
  return { said, retryAll }
}
