import { useState } from 'react'
import { Check, Hexagon } from 'lucide-react'
import type { NewBotProposal } from '@shared/rest/bots'
import { showHidden } from '@shared/links'
import { navigate } from '@/models/navigation'
import { Button, Icon } from '@/ui'
import { useAim } from '@/ui/aim'
import { localZone } from '../rules/cron'
import { linesOf } from '../rules/setup'
import { useProjectNames } from './projectNames'
import { LineView } from './SetupCard'
import { answerNewBot } from './setup'
import { useKnown } from './triggers'

const ENDED = { rejected: 'Declined', replaced: 'Replaced by a newer proposal.', unknown: 'Update Nexus to see this proposal.' } as const

/** A bot that a bot proposes to make: its name, its job, where it works and what wakes it. Yes makes it. */
export function NewBotCard({ proposal }: { proposal: NewBotProposal }) {
  const { name, job, projects, triggers, state } = proposal
  const lines = linesOf({ add: triggers, remove: [], projects }, [], useKnown(projects, triggers), useProjectNames(), localZone())
  const [busy, setBusy] = useState<'yes' | 'no'>()
  const aim = useAim(proposal.id + JSON.stringify([name, job, lines]))
  const press = async (yes: boolean) => {
    setBusy(yes ? 'yes' : 'no')
    await answerNewBot(proposal, yes)
    setBusy(undefined)
  }
  return (
    <section aria-label={`New bot: ${name}`} className="mt-3.5 flex flex-col gap-2.5 rounded-md bg-card pt-3 pr-1.5 pb-1.5 pl-3 text-sm ring-1 ring-ring-panel">
      <div className="flex items-start gap-2.5 pr-1.5">
        <span className="flex h-5 shrink-0 items-center">
          <Icon icon={Hexagon} size={14} className="text-icon" />
        </span>
        <div className="selectable min-w-0 flex-1 break-words">
          <p className="font-semibold text-foreground">{showHidden(name)}</p>
          {job && <p className="whitespace-pre-wrap text-secondary">{showHidden(job)}</p>}
        </div>
      </div>
      {lines.map((line, i) => (
        <LineView key={i} line={line} />
      ))}
      <div className="flex min-h-7 items-center justify-end gap-2.5">
        {state === 'accepted' ? (
          <>
            <span role="status" className="flex items-center gap-1.5 pr-1.5 text-muted-foreground">
              <Icon icon={Check} size={14} /> Created
            </span>
            {proposal.bot && (
              <Button size="sm" variant="ghost" onClick={() => navigate('bot', { bot: proposal.bot! })}>
                Open
              </Button>
            )}
          </>
        ) : state !== 'open' ? (
          <span role="status" className="pr-1.5 text-muted-foreground">
            {ENDED[state]}
          </span>
        ) : (
          <>
            <span className="min-w-0 flex-1 text-muted-foreground">Create this bot?</span>
            <Button size="sm" variant="ghost" loading={busy === 'no'} disabled={!!busy} onClick={() => void press(false)}>
              No
            </Button>
            <Button size="sm" variant="primary" loading={busy === 'yes'} disabled={!!busy} {...aim(() => void press(true))}>
              Yes, create it
            </Button>
          </>
        )}
      </div>
    </section>
  )
}
