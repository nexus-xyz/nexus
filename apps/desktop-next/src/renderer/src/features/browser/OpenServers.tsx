import { useEffect, useRef } from 'react'
import { useDesktop } from '@/models/desktop'
import { lastTool, toolShown } from '@/models/pane'
import { useLive } from '@/models/sessions'
import { isManual } from '@/models/workbench/follow'
import { agentBrowses, useWebs } from '@/models/web'
import { call } from '@/services/platform'
import { serversIn } from './servers'
import { openAddress } from './web'

/** A server says its address before it answers. */
const TRIES = 20

/** Opens the Browser on a server that the agent starts while the person watches the session (Settings > This computer). */
export function OpenServers({ session }: { session: string }) {
  const on = useDesktop((s) => s.state?.prefs.openServers ?? false)
  const loaded = useLive(session, (s) => s.loaded)
  const named = useLive(session, (s) => (on && s.loaded ? serversIn(s.settled).join('\n') : ''))
  const from = useLive(session, (s) => s.from)
  const began = useRef(from)
  const known = useRef<Set<string>>(undefined)
  useEffect(() => {
    if (!on || !loaded) return
    const all = named.split('\n').filter(Boolean)
    // What the transcript had when it opened is not news.
    if (!known.current) return void (known.current = new Set(all))
    // Nor is what an older part has.
    if (began.current !== from) {
      began.current = from
      return all.forEach((url) => known.current!.add(url))
    }
    const fresh = all.find((url) => !known.current!.has(url))
    for (const url of all) known.current.add(url)
    if (!fresh) return
    // Not over the person: they put the pane away, or went to another tool themselves.
    if ((lastTool(session) && !toolShown(session)) || isManual(session)) return
    let tries = 0
    const timer = setInterval(async () => {
      if (++tries > TRIES) return clearInterval(timer)
      const [server] = await call('app.web.servers', { urls: [fresh] }).catch(() => [])
      if (!server || tries > TRIES) return
      clearInterval(timer)
      tries = TRIES + 1
      const open = useWebs.getState()[session]?.tabs.some(({ url }) => url.startsWith(new URL(server.url).origin))
      if (!open && (await openAddress(session, server.url, true))) agentBrowses(session)
    }, 1_000)
    return () => clearInterval(timer)
  }, [on, loaded, named, session, from])
  return null
}
