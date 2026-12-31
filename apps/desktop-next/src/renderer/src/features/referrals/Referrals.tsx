import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import { Check, ChevronRight, Circle, CircleCheck, Copy } from 'lucide-react'
import { Fragment, useEffect, useState } from 'react'
import { Loaded, Row, Section, Table, useSave, useWeb } from '@/features/settings'
import { cn } from '@/lib/cn'
import { useSignedIn } from '@/models/account'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, EmptyState, Icon, Input, Swap } from '@/ui'
import type { Joined, Referrals } from '@shared/rest/referrals'
import { GiveMonth } from './GiveMonth'
import { figureEdges } from './layout'
import { OwnMonth } from './OwnMonth'
import { closed, type Count, countsOf, dollars, linkOf, missionsOf, nameOf, noneLeft, onX, progressOf, rewardOf, termsOf } from './words'

const day = (at: string) => new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' })

export function ReferralsPage() {
  const list = useInfiniteQuery({
    queryKey: ['referrals', 'list'],
    queryFn: ({ pageParam }) => call('referrals.list', { cursor: pageParam }),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (last) => last?.next,
    select: ({ pages }) => ({ first: pages[0] ?? null, people: pages.flatMap((one) => one?.people ?? []) }),
  })
  const missions = useQuery({ queryKey: ['referrals', 'missions'], queryFn: () => call('referrals.missions') }).data
  return (
    <Loaded query={list} what="your referrals">
      {({ first, people }) =>
        first ? (
          <>
            {first.ownMonth && <OwnMonth month={first.ownMonth} day={day} />}
            <Offer data={first} joined={people.length} more={list.hasNextPage} />
            {first.program && <Redeem />}
            <Section title="People who joined" foot={list.isFetchNextPageError ? `Couldn't load more people. ${list.error?.message}` : undefined}>
              <Table
                label="People who joined"
                rows={people}
                rowKey={(one) => `${one.at}${one.email}`}
                empty="Nobody joined with your link yet"
                columns={[
                  { head: 'Person', grow: true, cell: (one) => <span className={cn(!one.email && 'text-faint')}>{nameOf(one)}</span> },
                  ...(first.program ? [{ head: 'Missions', cell: (one: Joined) => progressOf(one, first.program), end: true }, { head: 'Reward', cell: (one: Joined) => rewardOf(one.reward), end: true }] : []),
                  { head: 'Joined', cell: (one) => day(one.at), end: true },
                ]}
              />
              {list.hasNextPage && (
                <div className="flex justify-center py-2">
                  <Button size="sm" variant="ghost" loading={list.isFetchingNextPage} onClick={() => void list.fetchNextPage()}>
                    Show more
                  </Button>
                </div>
              )}
            </Section>
            {missions && <Own missions={missionsOf(missions)} />}
          </>
        ) : (
          <EmptyState title="Referrals aren't available yet" description="Your Nexus server doesn't have them." />
        )
      }
    </Loaded>
  )
}

function Offer({ data, joined, more }: { data: Referrals; joined: number; more: boolean }) {
  const web = useWeb()
  const me = useSignedIn()?.userName
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(false), 2_000)
    return () => clearTimeout(timer)
  }, [copied])
  const month = data.program?.month
  // With free months the older offer is not made to anybody new, also while none is left.
  const program = month ? undefined : data.program
  const terms = { ...termsOf(program), ...(month && { tier: noneLeft(month) }) }
  const why = closed(data)
  const link = linkOf(web.site, data.code)
  const counts = countsOf({ ...data, program }, joined, more)
  if (month?.open && !why) return <GiveMonth month={month} link={link} joined={counts[0]!.value} copied={copied} copy={() => void copy()} />
  const copy = () => navigator.clipboard.writeText(link).then(() => setCopied(true), failed("Couldn't copy the link"))
  // How it goes, in the order it happens.
  const steps = [
    <>Share your link</>,
    <>
      They see <b className="font-medium text-foreground">{me ? `${me} invited you` : "You're invited to Nexus"}</b>
    </>,
    program ? (
      <>
        You get <b className="font-medium text-foreground">{dollars(program.referrer.creditUsd)}</b> once they finish the missions
      </>
    ) : (
      <>They show up below</>
    ),
  ]
  return (
    <Section foot={why && !why.used ? undefined : terms.foot}>
      <Row label={<span className={cn('font-medium', why?.used && 'text-destructive')}>{why?.title ?? terms.title}</span>} hint={why?.body ?? terms.tier} />
      {!why && (
        <div className="py-3.5">
          <div className="flex flex-wrap items-center gap-2">
            <span className="selectable flex h-8 min-w-60 flex-1 items-center truncate rounded-control bg-well px-3 font-mono text-xs text-foreground">{link.replace(/^https?:\/\//, '')}</span>
            <Button onClick={() => web.openUrl(onX(link))}>Share on X</Button>
            <Button variant="primary" className="min-w-28" onClick={() => void copy()}>
              <Icon icon={copied ? Check : Copy} size={15} />
              <Swap of={copied}>{copied ? 'Copied' : 'Copy link'}</Swap>
            </Button>
          </div>
          <ol aria-label="How it works" className="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1 text-hint text-muted-foreground">
            {steps.map((step, at) => (
              <Fragment key={at}>
                {at > 0 && <Icon icon={ChevronRight} size={12} className="text-faint" />}
                <li>{step}</li>
              </Fragment>
            ))}
          </ol>
        </div>
      )}
      {/* Alone, the first says no more than the list below. */}
      {counts.length > 1 && (
        <div className="@container -mx-4">
          <dl className="grid grid-cols-2 @xl:flex">
            {counts.map((one, at) => (
              <Number key={one.label} at={at} {...one} />
            ))}
          </dl>
        </div>
      )}
    </Section>
  )
}

const Number = ({ at, label, value, of, share, out }: Count & { at: number }) => {
  const edge = figureEdges(at)
  return (
    <div
      className={cn(
        'flex min-w-0 flex-1 flex-col border-border px-4 py-3.5',
        edge.left && 'border-l',
        edge.top && 'border-t',
        edge.wideLeft && '@xl:border-l',
        edge.top && '@xl:border-t-0',
      )}
    >
      <dt className="text-hint text-pretty text-muted-foreground">{label}</dt>
      <dd className={cn('mt-0.5 text-lg font-semibold tabular-nums', out ? 'text-destructive' : 'text-foreground')}>
        {value} {of && <span className="text-sm font-normal text-muted-foreground">{of}</span>}
      </dd>
      {share !== undefined && (
        <span aria-hidden className="mt-2 block h-1 overflow-hidden rounded-full bg-well">
          <span className={cn('block h-full rounded-full', out ? 'bg-destructive' : 'bg-foreground')} style={{ width: `${share * 100}%` }} />
        </span>
      )}
    </div>
  )
}

function Own({ missions }: { missions: ReturnType<typeof missionsOf> }) {
  if (!missions) return null
  return (
    <Section title="Your missions" action={<span className="text-hint text-muted-foreground">{missions.count}</span>} foot={missions.unlocks}>
      {missions.rows.map(({ label, done }) => (
        <Row
          key={label}
          label={
            <span className={cn(!done && 'text-muted-foreground')}>
              {label}
              <span className="sr-only">{done ? ', done' : ', not done yet'}</span>
            </span>
          }
          lead={<Icon icon={done ? CircleCheck : Circle} className={done ? 'text-success' : 'text-faint'} />}
        />
      ))}
    </Section>
  )
}

function Redeem() {
  const [code, setCode] = useState('')
  const save = useSave(['billing'], ['referrals'])
  return (
    <Section title="Promo or partner code" action={save.status}>
      <form className="flex flex-wrap gap-2 py-3" onSubmit={(event) => {
        event.preventDefault()
        if (!code.trim() || save.busy) return
        void save.save(async () => {
          const result = await call('billing.redeem', { code: code.trim() })
          notify(result.message, { tone: 'success' })
          setCode('')
        })
      }}>
        <Input aria-label="Promo or partner code" placeholder="Enter code" disabled={save.busy} value={code} onChange={(event) => setCode(event.target.value)} className="min-w-40 flex-1" />
        <Button type="submit" disabled={!code.trim()} loading={save.busy}>Redeem</Button>
      </form>
    </Section>
  )
}
