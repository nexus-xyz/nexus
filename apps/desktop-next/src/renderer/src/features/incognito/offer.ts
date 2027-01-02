import { useQuery } from '@tanstack/react-query'
import { useEffect } from 'react'
import { setIncognito, useIncognito } from '@/models/incognito'
import { core, type CoreServerName } from '@/services/core'
import { call } from '@/services/platform'
import { forced, offered } from './rules'
import { useOffered } from './turn'

/**
 * Whether New session offers incognito now. `chat`: the next send is a chat in Nexus's cloud with no project, which
 * the organization's setting rules. Otherwise the session's engine says whether it can run one.
 */
export function useOffer({ chat, server, signedIn, own }: { chat: boolean; server: CoreServerName; signedIn: boolean; /** An agent of the person's own: it runs as it likes. */ own: boolean }) {
  const policy = useQuery({ queryKey: ['incognito', 'policy'], queryFn: () => call('incognito.policy'), enabled: chat && signedIn, retry: false, staleTime: 60_000 }).data
  const engine = !own && !!core(server).hello()?.features?.includes('incognito')
  const shown = offered({ chat, policy, engine })
  const must = chat && forced(policy)
  const on = useIncognito((s) => s.on)
  // Where it is not offered it is off; where the organization requires it, it is on.
  useEffect(() => {
    useOffered.setState({ shown, must })
    if (must && !on) setIncognito(true, { turn: 'fade' })
    else if (!shown && on) setIncognito(false, { turn: 'fade' })
  }, [must, shown, on])
  // Away from New session the shortcut does nothing.
  useEffect(() => () => useOffered.setState({ shown: false, must: false }), [])
  return { shown, must, on: shown && on }
}
