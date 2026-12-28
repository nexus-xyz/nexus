import { useQuery } from '@tanstack/react-query'
import { useSignedIn } from '@/models/account'
import { useRoute } from '@/models/navigation'
import { useOrgs } from '@/models/orgs'
import { knownSession } from '@/models/sessions'
import { call } from '@/services/platform'

/**
 * How often the team is read, and the person said to be here. The server shows a person as here for two minutes after
 * they said so, and answers that call without the team: so it takes two calls, and once a minute is enough.
 */
const EVERY = 60_000

/** Only an organization has a team. */
function useScope() {
  const account = useSignedIn()
  const org = useOrgs().data?.find(({ id }) => id === account?.org)
  return org && !org.personal ? account : null
}

export function useTeam() {
  const account = useScope()
  const route = useRoute()
  // The server's word for a session with no project.
  const chatting = route.name === 'session' && knownSession(route.params.session)?.row.kind === 'chat'
  const read = useQuery({
    queryKey: ['team', account?.gateway, account?.org],
    enabled: !!account,
    // A hidden window does not poll, so the person shows as gone.
    refetchInterval: EVERY,
    retry: false,
    queryFn: async () => {
      await call('team.beat', { activity: chatting ? 'chatting' : 'idle' })
      return call('team.presence')
    },
  })
  return { account, ...read }
}
