import { useQuery } from '@tanstack/react-query'
import { Loaded, Section, Table } from '@/features/settings'
import { folded } from '@/lib/folded'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Badge } from '@/ui'

const money = (usd: number) => `$${usd.toFixed(2)}`
const day = (at: string) => new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short' })

/** What the organization's bots spend, private ones included. For those who see everybody's spend. */
export function CompanyBots() {
  const access = useAccess()
  if (access.personal || !access.can('spend.read_all')) return null
  return <Spend />
}

function Spend() {
  const bots = useQuery({ queryKey: ['bots', 'org'], queryFn: () => call('bots.org'), retry: false })
  const members = useQuery({ queryKey: ['members', 'list'], queryFn: () => call('members.list'), retry: false })
  const who = (userId: string) => {
    const one = members.data?.find((member) => member.userId === userId)
    return one?.name || one?.email || (members.data ? 'Someone who left' : '…')
  }
  if (bots.data === null) return null
  return (
    <Section title="Company bots: spend" anchor="company-bots">
      <Loaded query={bots} what="the company bots">
        {(all) => (
          <Table
            label="Company bots: spend"
            empty="No company bots yet."
            rows={all ?? []}
            rowKey={(bot) => bot.id}
            columns={[
              {
                head: 'Bot',
                grow: true,
                cell: (bot) => (
                  <>
                    <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
                      <button type="button" className="text-left font-medium hover:underline" onClick={() => navigate('bot', { bot: bot.id })}>
                        {bot.name}
                      </button>
                      {bot.idle && <Badge tone="warning">{bot.idleSince ? `Idle since ${day(bot.idleSince)}` : 'Idle'}</Badge>}
                    </span>
                    <span className="hidden text-xs text-muted-foreground @max-xl:block">{folded([['Made by', who(bot.createdBy)], ['All time', money(bot.spentTotalUsd)]])}</span>
                  </>
                ),
              },
              { head: 'Made by', wide: true, cell: (bot) => who(bot.createdBy) },
              { head: '30 days', end: true, cell: (bot) => <span className="tabular-nums">{money(bot.spentUsd)}</span> },
              { head: 'All time', end: true, wide: true, cell: (bot) => <span className="tabular-nums">{money(bot.spentTotalUsd)}</span> },
              { head: 'Last run', cell: (bot) => <span className="whitespace-nowrap">{bot.lastRunAt ? day(bot.lastRunAt) : 'Never'}</span> },
            ]}
          />
        )}
      </Loaded>
    </Section>
  )
}
