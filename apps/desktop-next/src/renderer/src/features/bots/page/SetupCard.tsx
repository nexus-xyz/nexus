import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Check, Folder, ScrollText } from 'lucide-react'
import type { Bot, Proposal } from '@shared/rest/bots'
import { showHidden } from '@shared/links'
import { ConnectLine } from '@/features/session'
import { call } from '@/services/platform'
import { Button, Icon } from '@/ui'
import { useAim } from '@/ui/aim'
import { useAdmin } from '../api'
import { canChange } from '../rules/bots'
import { localZone } from '../rules/cron'
import { linesOf } from '../rules/setup'
import { useProjectNames } from './projectNames'
import { accept } from './setup'
import { SourceIcon } from './Turns'
import { triggersQuery, useKnown } from './triggers'

/** What the bot understood, for the person's yes. They can also answer in words, and it proposes again. */
export function SetupCard({ bot, proposal }: { bot: Bot; proposal: Proposal }) {
  const { change, state, outdated } = proposal
  const mine = canChange(bot, useAdmin())
  const before = useQuery({ ...triggersQuery(bot.id), enabled: change.remove.length > 0 })
  const gone = (before.data ?? []).filter(({ id }) => change.remove.includes(id))
  const lines = linesOf(change, gone, useKnown([], [...change.add, ...gone]), useProjectNames(), localZone())
  const [busy, setBusy] = useState(false)
  // What the lines say is what a press allows: when they change, it waits again.
  const aim = useAim(proposal.id + JSON.stringify(lines))
  if (state === 'replaced' || state === 'unknown') return <p className="pt-2.5 text-sm text-muted-foreground">{state === 'replaced' ? 'Replaced by a newer proposal.' : 'Update Nexus to see this proposal.'}</p>
  const why = change.more ? 'Update Nexus to see all of this change.' : outdated ? `${bot.name} changed since. Ask it again.` : !mine ? `Only the owner of ${bot.name} can accept this.` : undefined
  const press = async () => {
    setBusy(true)
    await accept(bot, proposal)
    setBusy(false)
  }
  return (
    <div className="flex flex-col gap-1 pt-3.5">
      <section aria-label={`Setup of ${bot.name}`} className="flex flex-col gap-2.5 rounded-md bg-card pt-3 pr-1.5 pb-1.5 pl-3 text-sm ring-1 ring-ring-panel">
        {lines.map(({ kind, words, detail, gone: stops }, i) => (
          <div key={i} className="flex items-start gap-2.5 pr-1.5">
            <span className="flex h-5 shrink-0 items-center">{kind === 'projects' ? <Icon icon={Folder} size={14} className="text-icon" /> : <SourceIcon source={kind} />}</span>
            <div className="selectable min-w-0 flex-1 break-words">
              <p className="text-foreground">{showHidden(stops ? `Stop: ${words}` : words)}</p>
              {detail && <p className="text-muted-foreground">{showHidden(detail)}</p>}
            </div>
          </div>
        ))}
        {change.instructions && (
          <div className="flex items-start gap-2.5 pr-1.5">
            <span className="flex h-5 shrink-0 items-center">
              <Icon icon={ScrollText} size={14} className="text-icon" />
            </span>
            <p aria-label="Instructions" className="selectable scroll-y max-h-60 min-w-0 flex-1 break-words whitespace-pre-wrap text-secondary">{showHidden(change.instructions)}</p>
          </div>
        )}
        <div className="flex min-h-7 items-center justify-end gap-2.5">
          {state === 'accepted' ? (
            <span role="status" className="flex items-center gap-1.5 pr-1.5 text-muted-foreground">
              <Icon icon={Check} size={14} /> Set up
            </span>
          ) : why ? (
            <span className="pr-1.5 text-muted-foreground">{why}</span>
          ) : (
            <>
              <span className="min-w-0 flex-1 text-muted-foreground">Or tell {bot.name} what to change.</span>
              <Button size="sm" variant="primary" loading={busy} {...aim(() => void press())}>
                Yes, set it up
              </Button>
            </>
          )}
        </div>
      </section>
      <Missing bot={bot} connect={change.connect} />
    </div>
  )
}

/** The services it needs that are not connected. */
function Missing({ bot, connect }: { bot: Bot; connect: readonly string[] }) {
  const catalog = useQuery({ queryKey: ['connections', 'catalog'], queryFn: () => call('connections.catalog'), enabled: connect.length > 0 }).data
  return connect.map((connector) => <ConnectLine key={connector} connector={connector} label={catalog?.find(({ id }) => id === connector)?.name ?? connector} line={`${bot.name} needs it for this.`} />)
}
