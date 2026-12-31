import { useEffect, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Check, Folder, ScrollText } from 'lucide-react'
import type { Bot, Proposal } from '@shared/rest/bots'
import { showHidden } from '@shared/links'
import { ConnectLine } from '@/features/session'
import { focusDraft } from '@/models/drafts'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { Button, Icon } from '@/ui'
import { useAim } from '@/ui/aim'
import { useAdmin } from '../api'
import { canChange } from '../rules/bots'
import { localZone } from '../rules/cron'
import { linesOf, type PreviewWords, previewWords, type SetupLine, undoable } from '../rules/setup'
import { useProjectNames } from './projectNames'
import { decide, usePreview } from './setup'
import { SourceIcon } from './Turns'
import { triggersQuery, useKnown } from './triggers'

const ENDED = { rejected: 'Declined', undone: 'Undone', unknown: 'Update Nexus to see what became of this.' } as const

/** What the bot understood, for the person's yes. They can also answer in words, and it proposes again. A change that
 * it applied by itself says so, and can be undone for a while. */
export function SetupCard({ bot, proposal }: { bot: Bot; proposal: Proposal }) {
  const { change, state, outdated } = proposal
  const mine = canChange(bot, useAdmin())
  const before = useQuery({ ...triggersQuery(bot.id), enabled: change.remove.length > 0 }).data
  const gone = (before ?? []).filter(({ id }) => change.remove.includes(id))
  const zone = localZone()
  const lines = linesOf(change, gone, useKnown([], [...change.add, ...gone]), useProjectNames(), zone)
  const preview = usePreview(bot, proposal)
  const [busy, setBusy] = useState<'accept' | 'reject' | 'undo'>()
  // What the lines say is what a press allows: when they change, it waits again.
  const aim = useAim(proposal.id + JSON.stringify(lines))
  const canUndo = useWhile(undoable(proposal, now()) ? proposal.undoUntil : undefined)
  if (state === 'replaced') return <p className="pt-2.5 text-sm text-muted-foreground">Replaced by a newer proposal.</p>
  const why = change.more ? 'Update Nexus to see all of this change.' : outdated ? `The setup of ${bot.name} changed since. Ask it again.` : !mine ? `Only the owner of ${bot.name} can accept this.` : undefined
  const press = async (what: 'accept' | 'reject' | 'undo') => {
    setBusy(what)
    await decide(bot, proposal, what)
    setBusy(undefined)
  }
  const at = now()
  // In force: a yes set it up, or the bot did by itself. It can be undone for a while.
  const inForce = state === 'accepted' || state === 'applied'
  return (
    <div className="flex flex-col gap-1 pt-3.5">
      <section aria-label={`Setup of ${bot.name}`} className="flex flex-col gap-2.5 rounded-md bg-card pt-3 pr-1.5 pb-1.5 pl-3 text-sm ring-1 ring-ring-panel">
        {lines.map((line, i) => (
          <LineView key={i} line={line} preview={inForce || (state === 'open' && !outdated) ? previewWords(preview, line.added, zone, at, line.perDay) : undefined} />
        ))}
        {change.instructions && (
          <div className="flex items-start gap-2.5 pr-1.5">
            <span className="flex h-5 shrink-0 items-center">
              <Icon icon={ScrollText} size={14} className="text-icon" />
            </span>
            <p aria-label="Instructions" className="selectable min-w-0 flex-1 break-words whitespace-pre-wrap text-secondary">{showHidden(change.instructions)}</p>
          </div>
        )}
        <div className="flex min-h-7 items-center justify-end gap-2.5">
          {inForce ? (
            <>
              <span role="status" className="flex items-center gap-1.5 pr-1.5 text-muted-foreground">
                <Icon icon={Check} size={14} /> Done
              </span>
              {canUndo && mine && (
                <Button size="sm" variant="ghost" loading={busy === 'undo'} onClick={() => void press('undo')}>
                  Undo
                </Button>
              )}
            </>
          ) : state !== 'open' ? (
            <span role="status" className="pr-1.5 text-muted-foreground">
              {ENDED[state]}
            </span>
          ) : why ? (
            <span className="pr-1.5 text-muted-foreground">{why}</span>
          ) : (
            <>
              {/* A change is a message to the bot: the press puts the cursor in its box. */}
              <Button size="sm" variant="ghost" className="text-muted-foreground" title={`Tell ${bot.name} what to change`} onClick={() => focusDraft(`bot:${bot.id}`)}>
                Change…
              </Button>
              <span className="flex-1" />
              <Button size="sm" variant="ghost" loading={busy === 'reject'} disabled={!!busy} onClick={() => void press('reject')}>
                Decline
              </Button>
              <Button size="sm" variant="primary" loading={busy === 'accept'} disabled={!!busy} {...aim(() => void press('accept'))}>
                Set it up
              </Button>
            </>
          )}
        </div>
      </section>
      {state === 'open' && <Missing bot={bot} connect={change.connect} />}
    </div>
  )
}

/** True until `until`, and drawn again when it ends. */
function useWhile(until: number | undefined): boolean {
  const [, tick] = useState(0)
  const left = until === undefined ? 0 : until - now()
  const on = left > 0
  useEffect(() => {
    if (!on || until === undefined) return
    // A timer holds at most about 24 days.
    const timer = setTimeout(() => tick((n) => n + 1), Math.min(until - now() + 50, 2 ** 31 - 1))
    return () => clearTimeout(timer)
  }, [until, on])
  return on
}

/** One trigger or the projects, and when it would fire. */
export function LineView({ line: { kind, words, detail, gone: stops }, preview }: { line: SetupLine; preview?: PreviewWords }) {
  return (
    <div className="flex items-start gap-2.5 pr-1.5">
      <span className="flex h-5 shrink-0 items-center">{kind === 'projects' ? <Icon icon={Folder} size={14} className="text-icon" /> : <SourceIcon source={kind} />}</span>
      <div className="selectable min-w-0 flex-1 break-words">
        <p className="text-foreground">{showHidden(stops ? `Stop: ${words}` : words)}</p>
        {detail && <p className="text-muted-foreground">{showHidden(detail)}</p>}
        {preview && <PreviewView preview={preview} />}
      </div>
    </div>
  )
}

function PreviewView({ preview: { next, recent, none, perDay } }: { preview: PreviewWords }) {
  return (
    <div aria-label="Preview" className="flex flex-col pt-1 text-xs text-muted-foreground">
      {next.length > 0 && <p>Next: {[...next, ...(perDay ? [`${perDay} runs a day`] : [])].join(' · ')}</p>}
      {recent.length > 0 && (
        <>
          <p>It would have run for:</p>
          <ul className="flex flex-col">
            {recent.map(({ when, summary }, i) => (
              <li key={i}>
                {showHidden(summary)} <span className="text-faint">· {when}</span>
              </li>
            ))}
          </ul>
        </>
      )}
      {none && <p>{none}</p>}
    </div>
  )
}

/** The services it needs that are not connected. */
function Missing({ bot, connect }: { bot: Bot; connect: readonly string[] }) {
  const catalog = useQuery({ queryKey: ['connections', 'catalog'], queryFn: () => call('connections.catalog'), enabled: connect.length > 0 }).data
  return connect.map((connector) => <ConnectLine key={connector} connector={connector} label={catalog?.find(({ id }) => id === connector)?.name ?? connector} line={`${bot.name} needs it for this.`} />)
}
