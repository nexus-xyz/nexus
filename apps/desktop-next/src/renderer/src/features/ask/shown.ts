import { useNavigation } from '@/models/navigation'
import { kept } from '@/models/kept'
import { onScopeReset } from '@/models/scope'

// Which session the app's window shows, for Ask Nexus's "Move here". Only its id is kept: the panel looks it up in
// its own lists, so a session of another account or organization is never offered.

const useNow = kept<string>('shown', { stays: true, was: { now: 'shownSession' } })

/** Run in the app's window. A window that gets the focus says its session again. */
export function noteShown() {
  const note = () => {
    const { route } = useNavigation.getState()
    const now = route.name === 'session' ? (route.params as { session: string }).session : undefined
    if (useNow.getState().now !== now) useNow.put('now', now)
  }
  note()
  useNavigation.subscribe((now, was) => void (now.route !== was.route && note()))
  window.addEventListener('focus', note)
  onScopeReset(note)
}

/** Read in the panel. */
export const useShown = () => useNow((all) => all.now)
