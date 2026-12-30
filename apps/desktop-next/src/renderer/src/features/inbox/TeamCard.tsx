import { useQueryClient } from '@tanstack/react-query'
import { BellDot, CreditCard, KeyRound, type LucideIcon, Sparkles } from 'lucide-react'
import { useState } from 'react'
import { ActionRequest } from '@/features/agent-actions'
import { PersonAvatar } from '@/features/faces'
import { PageCover, useLibrary } from '@/features/library'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Icon } from '@/ui'
import { ServiceMark } from '@/ui/ServiceMark'
import { isActionRequest } from '@shared/rest/agentActionsWords'
import { NeedCard, Plain } from './Needs'
import type { PutNotes, TeamAsk } from './team'
import { useNames } from './team'
import { useGo } from './useGo'

const ICONS: Record<string, LucideIcon> = { 'usage.hard_stop_reached': CreditCard, 'billing.payment_failed': CreditCard, 'integrations.provider_key_rejected': KeyRound, 'requests.skill_promotion_requested': Sparkles }

/** Something that a teammate, or the organization's account, waits for. */
export function TeamCard({ ask, put }: { ask: TeamAsk; put: PutNotes }) {
  return ask.kind === 'access' ? <Access ask={ask} put={put} /> : ask.kind === 'connector' ? <Wanted ask={ask} put={put} /> : <Notice ask={ask} put={put} />
}

type Of<K extends TeamAsk['kind']> = { ask: Extract<TeamAsk, { kind: K }>; put: PutNotes }

/** Sends one answer, whatever is pressed next. */
function useOnce() {
  const [busy, setBusy] = useState(false)
  const client = useQueryClient()
  const run = async (what: string, send: () => Promise<unknown>, said: string, about: string[]) => {
    setBusy(true)
    try {
      await send()
      notify(said, { tone: 'success' })
    } catch (error) {
      failed(what)(error)
      setBusy(false)
    }
    await client.invalidateQueries({ queryKey: about })
  }
  return { busy, run }
}

function Access({ ask: { artifact, reader, notes }, put }: Of<'access'>) {
  const { busy, run } = useOnce()
  const library = useLibrary()
  const names = useNames(true)
  const { email, message } = reader
  const row = library.data && [...library.data.byMe.rows, ...library.data.pages.rows, ...library.data.withMe.rows].find((one) => one.id === artifact)
  const name = names.person(email) ?? email
  const title = row?.title ? `“${row.title}”` : 'your artifact'
  const answer = (word: 'grant' | 'deny') =>
    void run("Couldn't change who has access", () => call('share.answer', { id: artifact, email, answer: word }).then(() => put(notes)), word === 'grant' ? `${name} can open ${title}` : `Declined access for ${name}`, ['share-readers', artifact])
  return (
    <NeedCard>
      <div className="flex min-h-0 flex-1 gap-4">
        <div className="flex min-w-0 flex-1 flex-col gap-3">
          <Plain
            mark={<PersonAvatar person={email} name={name} size={32} />}
            title={`${name} wants to open ${title}`}
            actions={
              <>
                <Button size="sm" disabled={busy} onClick={() => answer('grant')}>
                  Give access
                </Button>
                <Button size="sm" variant="ghost" disabled={busy} onClick={() => answer('deny')}>
                  Decline
                </Button>
              </>
            }
          >
            {message && <p className="mt-0.5 line-clamp-3 text-sm break-words text-muted-foreground">“{message}”</p>}
          </Plain>
        </div>
        {row?.pageId && (
          <button type="button" aria-label={`Open ${title}`} onClick={() => navigate('library', { open: row.key })} className="focus-ring hidden aspect-[16/10] w-28 shrink-0 self-start overflow-hidden rounded-sm shadow-panel @3xl:block">
            <PageCover id={row.pageId} title={row.title} />
          </button>
        )}
      </div>
    </NeedCard>
  )
}

function Wanted({ ask: { request, notes }, put }: Of<'connector'>) {
  const { busy, run } = useOnce()
  const names = useNames(true)
  const connector = names.connector(request.connector)
  const name = connector?.name ?? request.connector
  const who = names.person(request.requestedBy) ?? 'A teammate'
  const decide = (approve: boolean) => void run("Couldn't answer the request", () => call('connections.decide', { id: request.id, approve }).then(() => put(notes)), approve ? `${name} is on for ${request.team ?? 'everyone'}` : `Declined ${name}`, ['connections'])
  return (
    <NeedCard>
      <Plain
        mark={<ServiceMark id={request.connector} name={name} drawn={connector?.drawn} />}
        title={`${who} wants to use ${name}`}
        actions={
          <>
            <Button size="sm" disabled={busy} onClick={() => decide(true)}>
              {request.team ? `Turn on for ${request.team}` : 'Turn on for everyone'}
            </Button>
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => decide(false)}>
              Decline
            </Button>
          </>
        }
      >
        {request.note && <p className="mt-0.5 line-clamp-3 text-sm break-words text-muted-foreground">“{request.note}”</p>}
      </Plain>
    </NeedCard>
  )
}

function Notice({ ask, put }: Of<'notice'>) {
  const relay = !!useAccess().features.actionRelay
  return relay && isActionRequest(ask.approval) ? <Asks ask={ask} put={put} /> : <Told ask={ask} put={put} />
}

/** The Done of a notice: it puts the card away. */
function Done({ notes, put }: { notes: readonly string[]; put: PutNotes }) {
  const [busy, setBusy] = useState(false)
  return (
    <Button size="sm" variant="ghost" disabled={busy} onClick={() => (setBusy(true), void put(notes).catch(failed("Couldn't save the change")).finally(() => setBusy(false)))}>
      Done
    </Button>
  )
}

/** A bot's or a cloud session's request to change the app: Approve and Deny on the card, and what became of it. */
function Asks({ ask: { title, approval, notes }, put }: Of<'notice'>) {
  return (
    <NeedCard end={<Done notes={notes} put={put} />}>
      <div className="flex items-start gap-3">
        <span aria-hidden className="flex size-8 shrink-0 items-center justify-center rounded-control bg-control text-icon shadow-raised">
          <Icon icon={BellDot} size={18} />
        </span>
        <ActionRequest id={approval!} fallback={title} context="Requests and approvals" />
      </div>
    </NeedCard>
  )
}

function Told({ ask: { what, title, button, target, notes }, put }: Of<'notice'>) {
  const go = useGo()
  return (
    <NeedCard>
      <Plain
        mark={
          <span aria-hidden className="flex size-8 shrink-0 items-center justify-center rounded-control bg-control text-icon shadow-raised">
            <Icon icon={ICONS[what] ?? BellDot} size={18} />
          </span>
        }
        title={title}
        actions={
          <>
            {target && (
              <Button size="sm" onClick={() => go(target)}>
                {button}
              </Button>
            )}
            <Done notes={notes} put={put} />
          </>
        }
      />
    </NeedCard>
  )
}
