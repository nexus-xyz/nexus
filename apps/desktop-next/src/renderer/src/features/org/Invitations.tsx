import { useQuery, useQueryClient } from '@tanstack/react-query'
import { X } from 'lucide-react'
import { useRef, useState } from 'react'
import { confirm, Note, Row, Section, Status, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, IconButton, Input, Select } from '@/ui'
import type { Invitation, Invited as Result, InviteAnswer, NotJoined as Person } from '@shared/rest/members'
import { day } from './format'
import { blocked, buyAction, buyBody, buyTitle, CARD_DECLINED, invitations, resultWords } from './seats'

// Invitations and the people who have not joined, as the website's Members page has them. An invitation is an email to
// a real person: it goes on a press and on nothing else, and each address says what became of it.

const ROLES = [
  { value: 'member', label: 'Member' },
  { value: 'admin', label: 'Admin' },
]

type Report = { role: string; added: number; results: Result[] } | { error: string; billing?: boolean }

const notSent = (results: Result[]) => results.filter((one) => one.status === 'failed').map((one) => one.email)

/** One send at a time: a dry run first, then the question where there is one to ask, then the send. */
function useInviting() {
  const access = useAccess()
  const client = useQueryClient()
  const granted = useQuery({ queryKey: ['members', 'granted'], queryFn: () => call('members.seatsGranted') })
  const [report, setReport] = useState<Report>()
  const [sending, setSending] = useState<readonly string[]>()
  const pressed = useRef(false)
  const canBill = access.can('org.billing')

  const finish = async (done: InviteAnswer, role: string) => {
    if (done.unsure) setReport({ error: `${done.unsure} Some invitations may have been sent. Look at the pending invitations before you send again.` })
    else if (done.refused) setReport({ error: done.refused === 'payment_failed' ? CARD_DECLINED : blocked(done.refused === 'no_free_seat' && canBill, !!granted.data), billing: done.refused === 'payment_failed' })
    else setReport({ role, added: done.seatsAdded, results: done.results })
    await client.invalidateQueries({ queryKey: ['members'] })
    return done.unsure || done.refused ? undefined : notSent(done.results)
  }

  /** `ask`: the person is asked first also when no seat is bought. `answered`: each address has its answer, and these were not sent. */
  const send = async (emails: string[], role: string, { ask = false, answered }: { ask?: boolean; answered?(left: string[]): void } = {}) => {
    if (pressed.current) return
    pressed.current = true
    setSending(emails)
    setReport(undefined)
    const go = async (body: { emails: string[]; role: string; expect: number; addSeats?: boolean }) => {
      setSending(emails)
      try {
        const left = await finish(await call('members.invite', body), role)
        if (left) answered?.(left)
      } finally {
        setSending(undefined)
      }
    }
    try {
      // Gateway says first what it would send: it sends only the count confirmed here, and whether seats are short.
      const dry = await call('members.invite', { emails, role, dryRun: true })
      if (!dry.toSend) {
        if (dry.refused) return setReport({ error: blocked(canBill, !!granted.data) })
        answered?.(notSent(dry.results))
        return setReport({ role, added: 0, results: dry.results })
      }
      const body = { emails, role, expect: dry.toSend }
      const need = dry.seats
      const who = dry.results.filter((one) => one.status === 'would_invite').map((one) => one.email)
      const many = `${dry.toSend === 1 ? '1 person gets' : `${dry.toSend} people get`} an email and ${dry.toSend === 1 ? 'joins' : 'join'} as ${role === 'admin' ? 'admin' : 'member'}${dry.toSend === 1 ? '' : 's'}.`
      if (need?.needed) {
        if (!(canBill && need.canBuy)) return setReport({ error: blocked(canBill, !!granted.data), billing: canBill && !granted.data })
        confirm({ title: buyTitle(need.needed), body: buyBody(who, role, need), action: buyAction(need.needed), run: () => go({ ...body, addSeats: true }) })
      } else if (ask) {
        confirm({ title: `Send ${invitations(dry.toSend)}?`, body: `${many} They join their teams when they accept.`, action: `Send ${invitations(dry.toSend)}`, run: () => go(body) })
      } else await go(body)
    } catch (error) {
      setReport({ error: `No invitations were sent. ${(error as Error).message}` })
    } finally {
      pressed.current = false
      setSending(undefined)
    }
  }
  return { report, sending, send }
}

/** What became of each address. What was not sent can be sent again, alone. */
function Outcome({ report, again }: { report: Report; again(emails: string[], role: string): void }) {
  if ('error' in report)
    return (
      <div role="alert" className="flex flex-wrap items-center gap-2 py-3 text-sm text-destructive">
        <span className="min-w-0 flex-1">{report.error}</span>
        {report.billing && (
          <Button size="sm" onClick={() => navigate('settings', { section: 'billing' })}>
            Open Billing
          </Button>
        )}
      </div>
    )
  const lost = report.results.filter((one) => one.status === 'failed')
  return (
    <div role="status" aria-label="Invitations sent" className="divide-y divide-border">
      {report.added > 0 && <div className="py-2.5 text-sm text-muted-foreground">{`Added ${report.added} ${report.added === 1 ? 'seat' : 'seats'}.`}</div>}
      {report.results.map((one) => (
        <Row key={one.email} label={one.email} hint={one.status === 'failed' ? one.message : undefined}>
          <Status tone={one.status === 'sent' ? 'good' : one.status === 'failed' ? 'bad' : 'quiet'}>{resultWords(one.status)}</Status>
        </Row>
      ))}
      {lost.length > 0 && (
        <Row label={lost.length === 1 ? "1 invitation wasn't sent" : `${lost.length} invitations weren't sent`}>
          <Button size="sm" onClick={() => again(lost.map((one) => one.email), report.role)}>
            Send again
          </Button>
        </Row>
      )}
    </div>
  )
}

export function Invite() {
  const [emails, setEmails] = useState('')
  const [role, setRole] = useState('member')
  const [wrong, setWrong] = useState(false)
  const { report, sending, send } = useInviting()
  const typed = emails.split(/[,;\s]+/).filter(Boolean)
  return (
    <Section title="Invite" foot="Admins manage people, keys and policy. Owners also handle billing." anchor="invite">
      <form
        className="flex flex-wrap gap-2 py-3"
        onSubmit={(e) => {
          e.preventDefault()
          const bad = !typed.every((one) => /^[^\s@]+@[^\s@.]+(\.[^\s@.]+)+$/.test(one))
          setWrong(bad)
          // What was typed stays until each address has its answer. Then only those that were not sent stay.
          if (!bad) void send(typed, role, { answered: (left) => setEmails((now) => (now === emails ? left.join(', ') : now)) })
        }}
      >
        <Input aria-label="Emails, separated by commas" placeholder="Emails, separated by commas" value={emails} onChange={(e) => setEmails(e.target.value)} className="min-w-52 flex-1" />
        <Select label="Role" value={role} onValueChange={setRole} options={ROLES} className="min-w-28" />
        <Button type="submit" variant="primary" loading={!!sending} disabled={!typed.length}>
          {typed.length > 1 ? 'Send invites' : 'Send invite'}
        </Button>
      </form>
      {wrong && (
        <div role="alert" className="py-2 text-sm text-destructive">
          Enter valid email addresses, separated by commas.
        </div>
      )}
      {report && <Outcome report={report} again={(failures, as) => void send(failures, as, { answered: (left) => setEmails(left.join(', ')) })} />}
    </Section>
  )
}

export const usePending = () => {
  const access = useAccess()
  return useQuery({ queryKey: ['members', 'invitations'], queryFn: () => call('members.invitations'), enabled: access.can('members.invite') })
}

/** A part of the page that could not be read: said, with a way to read it again. */
const Unread = ({ title, error, again }: { title: string; error: Error; again(): void }) => (
  <Section title={title}>
    <Row label={`Couldn't load ${title.toLowerCase()}`} hint={error.message}>
      <Button size="sm" onClick={again}>
        Try again
      </Button>
    </Row>
  </Section>
)

export function PendingInvitations() {
  const web = useWeb()
  const pending = usePending()
  const data = pending.data
  if (!data) return pending.isError ? <Unread title="Pending invitations" error={pending.error} again={() => void pending.refetch()} /> : null
  if (data.elsewhere)
    return (
      <Section>
        <Row label="Pending invitations" hint="This server's invitations are listed on the website." open={() => web.open('/settings/members?view=website')} away />
      </Section>
    )
  if (!data.list.length) return null
  return (
    <Section title={`Pending invitations · ${data.list.length}`} anchor="invited">
      {data.list.map((one) => (
        <Pending key={one.id} invitation={one} />
      ))}
    </Section>
  )
}

function Pending({ invitation: { id, email, role, sentAt, expired } }: { invitation: Invitation }) {
  const client = useQueryClient()
  const [busy, setBusy] = useState(false)
  const read = () => client.invalidateQueries({ queryKey: ['members', 'invitations'] })
  const resend = async () => {
    setBusy(true)
    try {
      const sent = await call('members.resendInvitation', { id })
      if (sent.status === 'failed') failed(`Couldn't send the invitation to ${email}`)(new Error(sent.message))
      else notify(`Sent a new invitation link to ${email}. The old link stops working.`, { tone: 'success' })
    } catch (error) {
      failed(`Couldn't send the invitation to ${email}`)(error)
    } finally {
      await read()
      setBusy(false)
    }
  }
  return (
    <Row label={email} hint={`${role === 'admin' ? 'Admin' : 'Member'} · ${expired ? 'Expired' : `Sent ${day(sentAt)}`}`}>
      <Button size="sm" loading={busy} aria-label={`Resend the invitation to ${email}`} onClick={() => void resend()}>
        Resend
      </Button>
      <Button
        size="sm"
        aria-label={`Revoke the invitation to ${email}`}
        onClick={() => confirm({ title: `Revoke the invitation to ${email}?`, body: 'Their link stops working. You can invite them again.', action: 'Revoke', danger: true, run: () => call('members.revokeInvitation', { id }).then(() => notify('Invitation revoked.', { tone: 'success' })) })}
      >
        Revoke
      </Button>
    </Row>
  )
}

/** People who are in teams by their email and are not in the organization. `members`: the emails that are. */
export function NotJoined({ members }: { members: ReadonlySet<string> }) {
  const access = useAccess()
  const waiting = useQuery({ queryKey: ['members', 'notJoined'], queryFn: () => call('members.notJoined') })
  const pending = usePending()
  const [role, setRole] = useState('member')
  const { report, sending, send } = useInviting()
  if (!waiting.data) return waiting.isError ? <Unread title="People who haven't joined" error={waiting.error} again={() => void waiting.refetch()} /> : null
  const invited = new Set(pending.data?.list.map((one) => one.email.toLowerCase()))
  const people = waiting.data.people.filter((one) => !members.has(one.email.toLowerCase()))
  if (!people.length) return null
  const canSend = waiting.data.canSend && access.can('members.invite')
  const left = people.filter((one) => !invited.has(one.email.toLowerCase()))
  return (
    <Section title={`Not joined yet · ${people.length}`} hint="Added to a team by email. They join it when they accept." anchor="not-joined">
      {canSend && left.length > 0 && (
        <Row label="Invite them as">
          <Select label="Invite as" value={role} onValueChange={setRole} options={ROLES} className="min-w-28" />
          <Button size="sm" loading={!!sending && sending.length > 1} disabled={!!sending} onClick={() => void send(left.map((one) => one.email), role, { ask: true })}>
            Invite all ({left.length})
          </Button>
        </Row>
      )}
      {!waiting.data.canSend && <Note>This server can&apos;t send invitations.</Note>}
      {people.map((one) => (
        <Waiting key={one.email} person={one} invited={invited.has(one.email.toLowerCase())}>
          {canSend && !invited.has(one.email.toLowerCase()) && (
            <Button size="sm" aria-label={`Invite ${one.email}`} loading={sending?.length === 1 && sending[0] === one.email} disabled={!!sending} onClick={() => void send([one.email], role)}>
              Invite
            </Button>
          )}
        </Waiting>
      ))}
      {report && <Outcome report={report} again={(failures, as) => void send(failures, as)} />}
    </Section>
  )
}

function Waiting({ person: { email, teams, home }, invited, children }: { person: Person; invited: boolean; children: React.ReactNode }) {
  const access = useAccess()
  const names = teams.map((team) => (team.lead ? `${team.name} (lead)` : team.name)).join(', ')
  return (
    <Row label={email} hint={[names, home && `Default team: ${teams.find((team) => team.slug === home)?.name ?? home}`].filter(Boolean).join(' · ')}>
      {invited && <Badge>Invited</Badge>}
      {children}
      {access.can('teams.manage') && (
        <IconButton
          size="sm"
          icon={X}
          label={`Remove ${email}`}
          onClick={() =>
            confirm({
              title: `Remove ${email}?`,
              body: `They leave ${teams.length} ${teams.length === 1 ? 'team' : 'teams'} and this list.${invited ? ' The invitation stays: revoke it under Pending invitations.' : ''}`,
              action: 'Remove',
              danger: true,
              run: () => call('members.dropNotJoined', { email }).then((n) => notify(`Removed ${email} from ${n} ${n === 1 ? 'team' : 'teams'}.`, { tone: 'success' })),
            })
          }
        />
      )}
    </Row>
  )
}
