import { useQuery } from '@tanstack/react-query'
import { useLive, useWhole } from '@/models/sessions'
import { call } from '@/services/platform'
import { textOnShells } from '@/models/workbench/shellText'
import { addressesIn, serversIn } from './servers'

/** The servers of this session that answer now: what the agent named, and what a shell of the person's printed. */
export function useServers(session: string, on: boolean) {
  useWhole(session, on)
  // A string stays the same between two draws, a new list would not.
  const named = useLive(session, (s) => (on ? serversIn(s.settled).join('\n') : ''))
  const { data } = useQuery({
    queryKey: ['browser.servers', session, named],
    queryFn: () => {
      const urls = [...new Set([...addressesIn(textOnShells(session)).reverse(), ...named.split('\n').filter(Boolean)])].slice(0, 8)
      return urls.length ? call('app.web.servers', { urls }) : []
    },
    enabled: on,
    refetchInterval: 4_000,
  })
  return data ?? []
}
