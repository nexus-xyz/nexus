import { Suspense, useEffect } from 'react'
import { openTool } from '@/models/pane'
import { part } from '@/models/registry'
import { useWeb } from '@/models/web'
import { platform } from '@/services/platform'

const Ask = part(() => import('./Ask').then((m) => m.Ask))

/** The agent wants to use the browser, or wants to buy something. It waits until the person answers. */
export function AskCard({ session }: { session: string }) {
  const web = useWeb(session)
  const ask = web?.agent.ask
  const buys = ask?.kind === 'purchase'
  // A purchase shows its page: the person sees what they pay for.
  useEffect(() => {
    if (buys && web?.holder !== 'detached') openTool(session, 'browser')
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [buys, session])
  if (!platform().has.desktop || !ask) return null
  return (
    <Suspense>
      <Ask session={session} ask={ask} />
    </Suspense>
  )
}
