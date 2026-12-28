import { Lead, Loaded, Row, Section } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { Badge, Button } from '@/ui'
import { useBots } from './api'
import { CompanyBots } from './CompanyBots'
import { BotMark } from './Facet'
import { listed } from './rules/bots'

/** Settings, Shared work: every bot the person can see. What a bot has to set is on its own page. */
export function Bots() {
  const bots = useBots()
  return (
    <>
      <Lead>A bot does one job on its own. Open one to see its instructions, triggers and billing.</Lead>
      <Loaded query={bots} what="the bots">
        {(all) => (
          <Section title="Bots" action={<Button size="sm" onClick={() => openOverlay('new-bot')}>New bot</Button>}>
            {listed(all).map((bot) => (
              <Row key={bot.id} lead={<BotMark bot={bot} size={20} className="text-icon" />} label={bot.name} hint={bot.job} open={() => navigate('bot', { bot: bot.id })}>
                <Badge>{bot.owner === 'company' ? 'Company' : 'Yours'}</Badge>
              </Row>
            ))}
            {all.length === 0 && <Row label="No bots yet" />}
          </Section>
        )}
      </Loaded>
      <CompanyBots />
    </>
  )
}
