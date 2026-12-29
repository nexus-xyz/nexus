import { useQuery } from '@tanstack/react-query'
import type { Bot, Proposal } from '@shared/rest/bots'
import { useAccess } from '@/models/access'
import { failed } from '@/models/notices'
import { samePerson } from '@/models/scope'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { answeredWith } from '../api'
import { localZone } from '../rules/cron'
import { triggersChanged } from './triggers'

// What a bot proposes to change of itself, and the person's yes. The server holds both: a proposal changes nothing.

const FOLLOW = 3000
const key = (bot: string) => ['bot-proposals', bot]

/** Undefined where the server has none. `busy`: a run is under way, and may make one. */
export function useProposals(bot: string, busy: boolean) {
  const on = !!useAccess().features.botSetup
  return useQuery({ queryKey: key(bot), queryFn: () => call('bots.proposals', { bot }), enabled: on, refetchInterval: busy ? FOLLOW : false, retry: false }).data
}

export async function accept(bot: Bot, { id }: Proposal) {
  const same = samePerson()
  try {
    const now = await call('bots.acceptProposal', { bot: bot.id, id, zone: localZone() })
    if (!same()) return
    await queryClient.cancelQueries({ queryKey: key(bot.id) })
    queryClient.setQueryData(key(bot.id), now)
    for (const queryKey of [['bot', bot.id], ['bots']]) void queryClient.invalidateQueries({ queryKey })
    void triggersChanged(bot.id)
  } catch (error) {
    if (!same()) return
    // The bot or the proposal changed since: the card says so once it is read again.
    await queryClient.invalidateQueries({ queryKey: key(bot.id) })
    if (answeredWith(error) !== 409) failed(`Couldn't set up ${bot.name}`)(error)
  }
}
