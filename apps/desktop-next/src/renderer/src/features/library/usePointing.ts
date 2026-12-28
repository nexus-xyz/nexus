import { useEffect, useEffectEvent, useState } from 'react'
import { platform } from '@/services/platform'

/** Picking a part of the open page to comment on. Alt+C turns it on and off, and Escape off, while the cursor is in the app. */
export function usePointing(may: boolean, onStart: () => void) {
  const [on, setOn] = useState(false)
  const set = (next: boolean) => {
    if (next) onStart()
    setOn(next)
  }
  const pressed = useEffectEvent((event: KeyboardEvent) => {
    if (event.defaultPrevented || event.repeat) return
    // The key by its place: Alt with a letter types another sign on a Mac.
    if (event.code === 'KeyC' && event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey) set(!on)
    else if (event.key === 'Escape' && on && !(event.target as Element).closest?.('textarea, input, [role=dialog], [role=menu]')) set(false)
    else return
    event.preventDefault()
  })
  useEffect(() => {
    if (!may || !platform().has.pointing) return
    const hear = (event: KeyboardEvent) => pressed(event)
    window.addEventListener('keydown', hear, true)
    return () => window.removeEventListener('keydown', hear, true)
  }, [may])
  return [on, set] as const
}
