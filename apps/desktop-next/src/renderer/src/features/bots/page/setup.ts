import { useQuery } from '@tanstack/react-query'
import type { Bot, NewBotProposal, Proposal } from '@shared/rest/bots'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { samePerson } from '@/models/scope'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { localZone } from '../rules/cron'
import { previewOf, setupRefusal } from '../rules/setup'
import { triggersChanged } from './triggers'

// What a bot proposes to change of itself, or a new bot that it proposes, and the person's answer. The server holds both:
// a proposal changes nothing until the yes.

const FOLLOW = 3000
const key = (bot: string) => ['bot-proposals', bot]
const NEW_BOTS = ['bot-new-proposals']

/** Undefined where the server has none. `busy`: a run is under way, and may make one. */
export function useProposals(bot: string, busy: boolean) {
  const on = !!useAccess().features.botSetup
  return useQuery({ queryKey: key(bot), queryFn: () => call('bots.proposals', { bot }), enabled: on, refetchInterval: busy ? FOLLOW : false, retry: false }).data
}

/** When the triggers of a proposal would fire: the one that came with it, or else asked for while it is open. */
export function usePreview(bot: Bot, proposal: Proposal) {
  const zone = localZone()
  const { change, preview } = previewOf(proposal, zone)
  const on = proposal.state === 'open' && !proposal.outdated && change.add.length > 0 && !preview
  return useQuery({ queryKey: ['bot-preview', bot.id, proposal.id, zone], queryFn: () => call('bots.preview', { bot: bot.id, change }), enabled: on, retry: false, staleTime: 300_000 }).data ?? preview
}

/** Says why Gateway refused, in plain words, or what failed when the reason is not one this app knows. */
const refused = (title: string, error: unknown) => {
  const why = setupRefusal(error)
  if (why) notify(title, { tone: 'error', description: why })
  else failed(title)(error)
}

const WORDS = { accept: "Couldn't set up", reject: "Couldn't turn down the setup of", undo: "Couldn't undo the setup of" } as const

/** The person's yes, no, or undo. The answer is the bot's proposals as they are now. */
export async function decide(bot: Bot, { id }: Proposal, what: keyof typeof WORDS) {
  const same = samePerson()
  try {
    const setup = await (what === 'accept' ? call('bots.acceptProposal', { bot: bot.id, id, zone: localZone() }) : call(what === 'reject' ? 'bots.rejectProposal' : 'bots.undoProposal', { bot: bot.id, id }))
    if (!same()) return
    await queryClient.cancelQueries({ queryKey: key(bot.id) })
    queryClient.setQueryData(key(bot.id), setup)
    if (what === 'reject') return
    for (const queryKey of [['bot', bot.id], ['bots']]) void queryClient.invalidateQueries({ queryKey })
    void triggersChanged(bot.id)
  } catch (error) {
    if (!same()) return
    // The bot or the proposal changed since, or the time to undo ended: the card shows it once it is read again.
    await queryClient.invalidateQueries({ queryKey: key(bot.id) })
    refused(`${WORDS[what]} ${bot.name}`, error)
  }
}
export const accept = (bot: Bot, proposal: Proposal) => decide(bot, proposal, 'accept')

/** The new bots that bots proposed. Undefined where the server has none. */
export function useNewBots(busy: boolean) {
  const on = !!useAccess().features.botSetup
  return useQuery({ queryKey: NEW_BOTS, queryFn: () => call('bots.newProposals'), enabled: on, refetchInterval: busy ? FOLLOW : false, retry: false }).data
}

const changed = (id: string, change: Partial<NewBotProposal>) => queryClient.setQueryData<NewBotProposal[]>(NEW_BOTS, (all) => all?.map((one) => (one.id === id ? { ...one, ...change } : one)))

/** Yes makes the bot and opens it; no turns it down. A proposal that was decided elsewhere shows so once it is read again. */
export async function answerNewBot({ id, name }: NewBotProposal, yes: boolean) {
  const same = samePerson()
  try {
    if (!yes) {
      await call('bots.rejectNewBot', { id })
      if (same()) changed(id, { state: 'rejected', settledAt: now() })
      return
    }
    const bot = await call('bots.acceptNewBot', { id, zone: localZone() })
    if (!same()) return
    changed(id, { state: 'accepted', bot: bot.id, settledAt: now() })
    void queryClient.invalidateQueries({ queryKey: ['bots'] })
    navigate('bot', { bot: bot.id })
  } catch (error) {
    if (!same()) return
    await queryClient.invalidateQueries({ queryKey: NEW_BOTS })
    refused(yes ? `Couldn't create ${name}` : `Couldn't turn down ${name}`, error)
  }
}
