import { useInfiniteQuery, useQuery, type UseQueryResult } from '@tanstack/react-query'
import { RefreshCw } from 'lucide-react'
import { Fragment, useState } from 'react'
import { Loaded, Note, One, Row, Section, useSave } from '@/features/settings'
import { useAim } from '@/ui/aim'
import { brief } from '@/lib/brief'
import { visible } from '@/lib/visible'
import { useAccess, type Access } from '@/models/access'
import { call } from '@/services/platform'
import { Badge, Button, IconButton, Input, Select, Tabs, TabsList, TabsTrigger, Textarea } from '@/ui'
import type { Decision, PromotionDetail, SkillDetail } from '@shared/rest/catalog'
import { allows, approver, diff, reads, requests } from './promotions'

const STATES = ['held', 'approved', 'refused', 'withdrawn', 'all']
/** Gateway's words for a request's state, in a person's. */
const SAID: Record<string, string> = { held: 'Waiting', approved: 'Approved', refused: 'Rejected', withdrawn: 'Withdrawn', all: 'All statuses' }
const said = (state: string) => SAID[state] ?? state
const block = 'selectable scroll-y max-h-80 rounded-md border border-border p-3 font-hint text-sm whitespace-pre-wrap'

/** Why this account can't ask for or decide promotions. Empty: it can. */
function barred(access: Access) {
  if (!access.known) return 'Checking your permissions…'
  if (access.personal) return 'Requests belong to a company organization. Switch to one first.'
  return requests(access) ? '' : "Your role can't send or approve requests. Ask an admin of your organization."
}

export function RequestForm({ skill, version, close, opened }: { skill: SkillDetail; version: number; close(): void; opened(id: string): void }) {
  const access = useAccess()
  const [team, setTeam] = useState('')
  const [note, setNote] = useState('')
  const [existing, setExisting] = useState('')
  const save = useSave(['skills', 'promotions'])
  const why = barred(access)
  const send = () =>
    void save.save(async () => {
      const slug = access.teams.find((t) => t.id === team)?.slug
      const answer = await call('catalog.requestPromotion', { id: skill.id, version, team: slug, note: note.trim() || undefined })
      if (answer.existing) return setExisting(answer.existing)
      close()
    }, 'Sent for approval.')
  return (
    <Section title={`Add version ${version} to the library`} foot="Only this version is added, after someone else approves it. Later edits aren't included." action={save.status}>
      <div className="flex flex-col gap-3 py-3 *:mb-0">
        {why ? (
          <Note>{why}</Note>
        ) : (
          <>
            <Select label="Target" value={team || 'org'} onValueChange={(v) => setTeam(v === 'org' ? '' : v)} options={[{ value: 'org', label: 'The organization' }, ...access.teams.map((t) => ({ value: t.id, label: `Team ${visible(t.name)}` }))]} />
            <Textarea aria-label="Optional note" placeholder="Optional note" maxLength={500} value={note} onChange={(e) => setNote(e.target.value)} className="h-20" />
            <p className="text-hint text-muted-foreground">{team ? "An organization approver, or a lead of this team or a team above it, decides. You can't approve your own request." : "Another organization approver decides. You can't approve your own request."}</p>
          </>
        )}
        <div className="flex flex-wrap justify-end gap-2">
          {existing && <Button onClick={() => opened(existing)}>Open existing request</Button>}
          <Button variant="ghost" onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!!why} loading={save.busy} onClick={send}>
            Send request
          </Button>
        </div>
      </div>
    </Section>
  )
}

export function Requests({ open, setOpen, mine: own }: { open: string; setOpen(id: string): void; /** Opens on every request the person sent. */ mine?: boolean }) {
  const access = useAccess()
  const [scope, setScope] = useState(own ? 'mine' : '')
  const [state, setState] = useState(own ? 'all' : 'held')
  const why = barred(access)
  const mine = (scope || (approver(access) ? 'reach' : 'mine')) === 'mine'
  const pages = useInfiniteQuery({
    queryKey: ['skills', 'promotions', mine, state],
    queryFn: ({ pageParam }) => call('catalog.promotions', { mine, state, cursor: pageParam || undefined }),
    initialPageParam: '',
    getNextPageParam: (last) => last.next || undefined,
    enabled: !why,
  })
  if (why) return <Note>{why}</Note>
  if (open) return <Detail id={open} back={() => setOpen('')} />
  return (
    <>
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <Tabs value={mine ? 'mine' : 'reach'} onValueChange={setScope}>
          <TabsList>
            <TabsTrigger value="mine">My requests</TabsTrigger>
            <TabsTrigger value="reach">All requests</TabsTrigger>
          </TabsList>
        </Tabs>
        <Select label="State" value={state} onValueChange={setState} options={STATES.map((value) => ({ value, label: said(value) }))} />
        <span className="flex-1" />
        <IconButton icon={RefreshCw} label="Refresh requests" busy={pages.isFetching && !pages.isFetchingNextPage} disabled={pages.isFetching} onClick={() => void pages.refetch()} />
      </div>
      <Loaded query={pages as unknown as UseQueryResult<NonNullable<typeof pages.data>>} what="the requests">
        {(data) => {
          const all = data.pages.flatMap((page) => page.promotions)
          return (
            <Section>
              {all.map((p) => (
                <Row key={p.id} label={p.name} hint={`${brief(p.description)} · Version ${p.sourceVersion} · ${p.scope === 'team' ? 'For a team' : 'For the organization'}`} open={() => setOpen(p.id)}>
                  <Badge>{said(p.state)}</Badge>
                </Row>
              ))}
              {all.length === 0 && <Row label="No requests here" hint="To request one, open one of your skills and choose Add to the library." />}
              {pages.hasNextPage && (
                <Row label="More requests">
                  <Button size="sm" loading={pages.isFetchingNextPage} onClick={() => void pages.fetchNextPage()}>
                    Show more
                  </Button>
                </Row>
              )}
            </Section>
          )
        }}
      </Loaded>
    </>
  )
}

const STEPS: Record<Decision, { button: string; confirm: string; title: string; body: string; reason?: string }> = {
  approve: { button: 'Approve…', confirm: 'Approve version', title: 'Approve exactly this version?', body: "New sessions of the people it's shared with will use it. The author's own skill doesn't change." },
  refuse: { button: 'Reject…', confirm: 'Reject request', title: 'Reject this request?', body: 'Give a reason, so the author knows what to change.', reason: 'Reason, so the author knows what to change' },
  withdraw: { button: 'Withdraw…', confirm: 'Withdraw request', title: 'Withdraw this request?', body: "This ends the review. The request won't add this version to the library.", reason: 'Why (optional)' },
  withdrawAll: { button: 'Withdraw all versions…', confirm: 'Withdraw all versions', title: 'Withdraw every approved version of this library skill?', body: 'New sessions stop using this library skill. Sessions that already use it keep it.', reason: 'Why (optional)' },
}

function Detail({ id, back }: { id: string; back(): void }) {
  const detail = useQuery({ queryKey: ['skills', 'promotions', 'one', id], queryFn: () => call('catalog.promotion', { id }), gcTime: 0 })
  return (
    <One
      from="Requests"
      back={back}
      title={detail.data?.name ?? 'Request'}
      hint={detail.data && visible(detail.data.description)}
      action={
        <>
          {detail.data && <Badge>{said(detail.data.state)}</Badge>}
          <IconButton icon={RefreshCw} label="Reload request" busy={detail.isFetching} disabled={detail.isFetching} onClick={() => void detail.refetch()} />
        </>
      }
    >
      <Loaded query={detail} what="this request">
        {(p) => <Snapshot p={p} />}
      </Loaded>
    </One>
  )
}

function Snapshot({ p }: { p: PromotionDetail }) {
  const access = useAccess()
  const [shown, setShown] = useState<'' | 'content' | 'diff'>('')
  const [step, setStep] = useState<Decision | null>(null)
  const [reason, setReason] = useState('')
  const [problem, setProblem] = useState('')
  const save = useSave(['skills'])
  const names = useQuery({
    queryKey: ['skills', 'names'],
    queryFn: async () => [...((await call('catalog.library')) ?? []).map((s) => ({ name: s.name, place: 'in the library' })), ...(await call('catalog.mine')).map((s) => ({ name: s.name, place: 'one of your skills' }))],
  })
  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), retry: false })
  const person = (id: string) => {
    const member = members.data?.find((one) => one.userId === id)
    return visible(member?.name || member?.email || id)
  }
  const team = access.teams.find((t) => t.id === p.teamId)?.name ?? p.teamId
  const question = step === 'withdraw' && p.state === 'approved'
    ? { ...STEPS.withdraw, confirm: 'Withdraw version', title: 'Withdraw this approved version?', body: 'New sessions use the latest version that is still approved, if there is one. Sessions that already use this version keep it.' }
    : step && STEPS[step]
  const aim = useAim(step === 'approve' ? p.id : undefined)
  const matches = (names.data ?? []).filter((n) => reads(n.name) === reads(p.name))
  const decide = () => {
    if (!step || !allows(p, step, access)) return
    if (step === 'refuse' && !reason.trim()) return setProblem('Reason, so the author knows what to change.')
    setProblem('')
    void save.save(() => call('catalog.decide', { id: p.id, action: step, reason })).then((ok) => ok && (setStep(null), setReason('')))
  }
  const facts: [string, string][] = [
    ['For', p.scope === 'team' ? `Team ${visible(team)} and the teams inside it` : 'The organization'],
    ['Requested by', person(p.requestedBy) + (p.requestedAt ? `, ${new Date(p.requestedAt).toLocaleDateString(undefined, { dateStyle: 'medium' })}` : '')],
    ['Version', `${p.sourceVersion} of ${p.name}`],
    ['Size', `${p.bytes} bytes · SHA-256 ${p.sha256}`],
    ['Note', p.note ? visible(p.note) : 'None'],
    ...(p.decidedBy ? ([['Decided by', `${person(p.decidedBy)}: ${visible(p.decisionReason) || 'No reason'}`]] as [string, string][]) : []),
    ...(p.withdrawnBy ? ([['Withdrawn by', `${person(p.withdrawnBy)}: ${visible(p.withdrawnReason) || 'No reason'}`]] as [string, string][]) : []),
    ...(p.libraryVersion ? ([['Library', `version ${p.libraryVersion}`]] as [string, string][]) : []),
  ]
  return (
    <Section action={save.status}>
      <dl className="selectable grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1.5 py-3 text-sm">
        {facts.map(([label, value]) => (
          <Fragment key={label}>
            <dt>{label}</dt>
            <dd className="break-all text-muted-foreground">{value}</dd>
          </Fragment>
        ))}
      </dl>
      <div className="flex flex-col gap-3 py-3 *:mb-0">
        {allows(p, 'approve', access) && <Note>Read this carefully before you approve it: agents will follow it.</Note>}
        {matches.map((n) => (
          <Note key={n.place + n.name}>
            {n.name === p.name ? `${visible(n.name)} is already ${n.place}.` : `${visible(n.name)} is ${n.place}, and the two names look the same.`} A skill with a look-alike name can be mistaken for another. Check that this name is intended.
          </Note>
        ))}
        {names.isError && <Note>Couldn&apos;t compare this name with the library or your skills. Check yourself that no other skill uses it.</Note>}
        <div className="flex flex-wrap gap-2">
          <Button size="sm" className="aria-pressed:bg-selected" aria-pressed={shown === 'content'} onClick={() => setShown(shown === 'content' ? '' : 'content')}>
            Show full SKILL.md
          </Button>
          {p.previous && (
            <Button size="sm" className="aria-pressed:bg-selected" aria-pressed={shown === 'diff'} onClick={() => setShown(shown === 'diff' ? '' : 'diff')}>
              Show changes from approved version
            </Button>
          )}
        </div>
        {!p.previous && <Note>There is no earlier approved version to compare with. Read the full file.</Note>}
        {shown && <Note>Hidden characters are shown as codes.</Note>}
        {shown === 'content' && <pre className={block}>{visible(p.content)}</pre>}
        {shown === 'diff' && p.previous && (
          <>
            <Note>
              Compared with the {p.scope === 'team' ? "team's" : "organization's"} library v{p.previous.libraryVersion}. Changed middle shown as removed (-), then added (+).
            </Note>
            <pre className={block}>{visible(diff(p.previous.content, p.content))}</pre>
          </>
        )}
        {question ? (
          <form
            aria-label={question.title}
            className="flex flex-col gap-2 rounded-md border border-border p-3 *:mb-0"
            onSubmit={(e) => {
              e.preventDefault()
              if (step !== 'approve') decide()
            }}
            onKeyDown={(e) => e.key === 'Escape' && (e.stopPropagation(), setStep(null))}
          >
            <h3 className="text-sm font-medium">{question.title}</h3>
            <Note>{question.body}</Note>
            {question.reason && <Input autoFocus maxLength={500} aria-label="Reason" placeholder={question.reason} value={reason} onChange={(e) => (setReason(e.target.value), setProblem(''))} />}
            {problem && (
              <p role="alert" className="text-sm text-destructive">
                {problem}
              </p>
            )}
            <div className="flex flex-wrap justify-end gap-2">
              <Button type="button" variant="ghost" onClick={() => setStep(null)}>
                Cancel
              </Button>
              {step === 'approve' ? (
                <Button type="button" variant="primary" autoFocus loading={save.busy} {...aim(decide)}>
                  {question.confirm}
                </Button>
              ) : (
                <Button type="submit" variant={step === 'refuse' ? 'primary' : 'danger'} loading={save.busy}>
                  {question.confirm}
                </Button>
              )}
            </div>
          </form>
        ) : (
          <div className="flex flex-wrap justify-end gap-2">
            {(Object.keys(STEPS) as Decision[])
              .filter((action) => allows(p, action, access))
              .map((action) => (
                <Button key={action} variant={action === 'approve' ? 'primary' : undefined} onClick={() => (setStep(action), setReason(''), setProblem(''))}>
                  {STEPS[action].button}
                </Button>
              ))}
          </div>
        )}
      </div>
    </Section>
  )
}
