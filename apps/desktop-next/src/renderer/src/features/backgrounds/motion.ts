import { useSyncExternalStore } from 'react'
import { useSettings } from '@/models/settings'

const query = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : undefined
const onQuery = (tell: () => void) => {
  query?.addEventListener('change', tell)
  return () => query?.removeEventListener('change', tell)
}
/** Less motion, by the system's setting or by ours. */
export function useReduced(): boolean {
  const system = useSyncExternalStore(onQuery, () => !!query?.matches)
  return useSettings((s) => s.reduceMotion) || system
}

const EVENTS = ['focus', 'blur'] as const
const onLook = (tell: () => void) => {
  for (const name of EVENTS) window.addEventListener(name, tell)
  document.addEventListener('visibilitychange', tell)
  return () => {
    for (const name of EVENTS) window.removeEventListener(name, tell)
    document.removeEventListener('visibilitychange', tell)
  }
}
/** The person works in this window: nothing moves in one behind another. */
export const useLookedAt = () => useSyncExternalStore(onLook, () => !document.hidden && document.hasFocus())
