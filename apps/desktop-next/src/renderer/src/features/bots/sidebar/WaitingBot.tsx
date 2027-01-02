import { memo } from 'react'
import type { BotNews } from '@shared/botNews'
import { navigate, useRoute } from '@/models/navigation'
import { ListRow, StatusMark } from '@/ui'
import { BotMark } from '../Facet'

/** The bots that wait on the person, under "Needs input". Each one's page says what it asks. */
export function WaitingBots({ bots }: { bots: readonly BotNews[] }) {
  return bots.map((bot) => <WaitingBot key={bot.id} bot={bot} />)
}

const WaitingBot = memo(function WaitingBot({ bot }: { bot: BotNews }) {
  const open = useRoute()
  const picked = open.name === 'bot' && open.params.bot === bot.id
  const what = bot.asks[0]?.kind === 'proposal' ? 'has a proposal' : 'needs input'
  return (
    <ListRow
      lead={<BotMark bot={bot} size={16} className={picked ? 'text-foreground' : 'text-icon'} />}
      label={bot.name}
      emphasis
      selected={picked}
      aria-label={`${bot.name}, bot, ${what}`}
      title={bot.asks[0]?.summary || undefined}
      onClick={() => navigate('bot', { bot: bot.id })}
      trailing={<StatusMark mark="you" />}
    />
  )
})
