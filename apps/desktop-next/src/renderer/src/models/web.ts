import { useEffect } from 'react'
import type { WebState } from '@shared/contract'
import { call, on, platform } from '@/services/platform'
import { useBindings } from './bindings'
import { notify } from './notices'
import { openTool } from './pane'
import { touched } from './workbench/follow'
import { commands } from './registry'
import { surface } from './surface'
import { deviceStore, scopedStore } from './scope'

// The Browser of each session, as main has it (src/main/web). The page only mirrors it.

export const useWebs = scopedStore<Record<string, WebState | undefined>>(() => ({}))
const counts = new Map<string, number>()

/** Keeps the session's Browser up to date here while something shows it. */
export function useWeb(session: string): WebState | undefined {
  useEffect(() => {
    if (!platform().has.desktop) return
    const now = counts.get(session) ?? 0
    counts.set(session, now + 1)
    if (now === 0) void call('app.web.watch', { session, on: true }).then((state) => state && useWebs.setState({ [session]: state }), () => {})
    return () => {
      const left = (counts.get(session) ?? 1) - 1
      counts.set(session, left)
      if (left > 0) return
      counts.delete(session)
      void call('app.web.watch', { session, on: false }).catch(() => {})
      useWebs.setState({ [session]: undefined })
    }
  }, [session])
  return useWebs((all) => all[session])
}

/** When something last asked for the focus in the address field. A new tab draws its field a moment later. */
export const useAddress = deviceStore(() => ({ asked: -Infinity }))
export const focusAddress = () => useAddress.setState({ asked: performance.now() })

/**
 * The agent put something in the Browser: it started a server, or asks to use it. The pane goes there as it follows the
 * agent, so one the person hid stays hidden, with a dot.
 */
export const agentBrowses = (session: string) => touched(session, { tool: 'browser' })

export function startWeb() {
  if (!platform().has.desktop) return
  // These work also while a website has the keyboard.
  const tellKeys = () => void call('app.web.keys', { keys: surface === 'app' ? commands.every().flatMap(({ keys }) => keys ?? []) : [] })
  tellKeys()
  // The commands get their new keys right after.
  useBindings.subscribe(() => queueMicrotask(tellKeys))
  on('app.web.changed', (state) => {
    if (counts.has(state.session)) useWebs.setState({ [state.session]: state })
  })
  on('app.web.notice', ({ text }) => notify(text))
  on('app.web.wants', ({ session, what }) => {
    if (what === 'address') focusAddress()
    else if (surface !== 'app') return
    else if (what === 'agent') agentBrowses(session)
    else openTool(session, 'browser')
  })
}
