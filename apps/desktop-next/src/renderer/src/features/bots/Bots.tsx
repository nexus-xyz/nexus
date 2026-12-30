import { Lead, Loaded, Row, Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { Badge, Button } from '@/ui'
import { useAdmin, useBots } from './api'
import { CompanyBots } from './CompanyBots'
import { BotMark } from './Facet'
import { listed } from './rules/bots'

/** Settings, Shared work: every bot the person can see. What a bot has to set is on its own page. */
export function Bots() {
  const bots = useBots()
  const admin = useAdmin()
  const { personal } = useAccess()
  return (
    <>
      <Lead>A bot does one job on its own. Open one to see its instructions, triggers and billing.</Lead>
      <Loaded query={bots} what="the bots">
        {(all) => (
          <Section title="Bots" action={
              <span className="flex gap-1.5">
                {/* A company bot is rare and an admin's: it is made where the company's bots are looked after. */}
                {!personal && admin && (
                  <Button size="sm" onClick={() => openOverlay('new-bot', { company: true })}>
                    New company bot
                  </Button>
                )}
                <Button size="sm" onClick={() => openOverlay('new-bot', {})}>New bot</Button>
              </span>
            }>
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
