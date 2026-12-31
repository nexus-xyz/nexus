import { AlertTriangle, Check, ChevronRight } from 'lucide-react'
import { type ReactNode, useEffect, useState } from 'react'
import { Page, WaitingLines } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { useLists } from '@/models/sessions'
import { useSidebarShown } from '@/models/settings'
import { AnimatedList, Button, Icon, Swap, Tabs, TabsList, TabsTrigger } from '@/ui'
import { Away } from './Away'
import { largeOf } from './cards'
import { clearedAt, looked, useCards } from './data'
import { Empty } from './Empty'
import { type Entry, groupsOf, VIEWS, viewOf } from './items'
import { SessionCard } from './Needs'
import { useInbox } from './pages'
import { ReadyCard } from './Ready'
import { Review } from './Review'
import { useTeamAsks } from './team'
import { TeamCard } from './TeamCard'
import { EntryMark, Updates, useUpdates } from './Updates'

/** The most cards at once. A longer list is no overview, and each one reads its session. */
const MOST = 8

export function InboxPage({ view: asked, open }: { view?: string; open?: string }) {
  const view = viewOf(asked)
  const cards = useCards()
  const inbox = useInbox()
  const updates = useUpdates(inbox)
  const listed = useSidebarShown()
  // Each card that comes while the person looks is seen too.
  const newest = Math.max(0, ...[...cards.needs, ...cards.ready].map(({ at }) => at))
  useEffect(() => {
    const look = () => document.hidden || looked()
    look()
    document.addEventListener('visibilitychange', look)
    return () => document.removeEventListener('visibilitychange', look)
  }, [newest])

  const opened = open ? [...cards.ready, ...cards.later, ...cards.done].find(({ session }) => session === open) : undefined
  if (opened) return <Review card={opened} cards={cards.ready} />
  return (
    <Page
      title="Inbox"
      wide={view === 'you'}
      actions={
        view === 'updates' && (
          <Button size="sm" variant="ghost" icon={Check} disabled={updates.unread.length === 0} onClick={() => void updates.mark(updates.unread, 'read')}>
            Read all
          </Button>
        )
      }
    >
      {/* The sidebar has the same ones, when it is there. */}
      {!listed && (
        <div className="scroll-x mb-5">
          <Tabs value={view} onValueChange={(next) => navigate('inbox', { view: next })}>
            <TabsList>
              {VIEWS.map(({ id, label }) => (
                <TabsTrigger key={id} value={id}>
                  {label}
                </TabsTrigger>
              ))}
            </TabsList>
          </Tabs>
        </div>
      )}
      {view === 'you' ? <ForYou cards={cards} inbox={inbox} unread={updates.unread} /> : view === 'updates' ? <Updates inbox={inbox} entries={updates.entries} mark={updates.mark} /> : <Away view={view} cards={cards[view]} />}
    </Page>
  )
}

const Head = ({ children, count }: { children: ReactNode; count: number }) => (
  <h2 className="mb-3 text-md font-semibold text-foreground">
    {children}
    <span className="ml-2 font-normal text-faint tabular-nums">
      <Swap of={count}>{count}</Swap>
    </span>
  </h2>
)

function ForYou({ cards: { needs, ready, done }, inbox, unread }: { cards: ReturnType<typeof useCards>; inbox: ReturnType<typeof useInbox>; unread: readonly Entry[] }) {
  const { asks, put } = useTeamAsks(inbox.data?.pages[0]?.items ?? [])
  const [all, setAll] = useState(false)
  const loading = useLists((s) => s.sessions.size === 0) && inbox.isPending
  if (loading) return <WaitingLines what="the Inbox" />
  const count = needs.length + asks.length
  const shown = all ? ready : ready.slice(0, MOST)
  const large = largeOf(shown.length)
  const failure = inbox.error && !inbox.data && (
    <div role="alert" className="mb-6 flex items-center gap-3 rounded-md bg-well px-4 py-2 text-sm text-secondary">
      <Icon icon={AlertTriangle} className="text-waiting" />
      <span className="min-w-0 flex-1">Couldn&apos;t load what your team needs. {inbox.error.message}</span>
      <Button size="sm" loading={inbox.isFetching} onClick={() => void inbox.refetch()}>
        Try again
      </Button>
    </div>
  )
  if (count + ready.length === 0)
    return (
      <>
        {failure}
        <Empty done={done} clearedAt={clearedAt} />
        <News unread={unread} />
      </>
    )
  return (
    <div className="@container">
      {failure}
      {count > 0 && (
        <section aria-label="Needs input" className="mb-9">
          <Head count={count}>Needs input</Head>
          <AnimatedList as="ul" className="grid grid-cols-1 gap-3 @xl:grid-cols-2">
            {needs.map((card) => (
              <SessionCard key={card.session} card={card} />
            ))}
            {asks.map((ask) => (
              <TeamCard key={ask.key} ask={ask} put={put} />
            ))}
          </AnimatedList>
        </section>
      )}
      {ready.length > 0 && (
        <section aria-label="Ready for you">
          <Head count={ready.length}>Ready for you</Head>
          <AnimatedList as="ul" className="grid grid-cols-1 gap-x-5 gap-y-7 @xl:grid-cols-6">
            {shown.map((card, at) => (
              <ReadyCard key={card.session} card={card} large={at < large} />
            ))}
          </AnimatedList>
          {ready.length > shown.length && (
            <div className="mt-7 flex justify-center">
              <Button onClick={() => setAll(true)}>Show {ready.length - shown.length} more</Button>
            </div>
          )}
        </section>
      )}
      <News unread={unread} />
    </div>
  )
}

/** The news of the organization in one line. It is one press away, and never in the way of what waits. */
function News({ unread }: { unread: readonly Entry[] }) {
  const groups = groupsOf(unread)
  if (groups.length === 0) return null
  const [first, second, ...more] = groups
  const words = !second ? first!.title : more.length === 0 ? `${first!.title}, and ${second.title}` : `${first!.title}, ${second.title}, and ${more.length} more`
  return (
    <button type="button" onClick={() => navigate('inbox', { view: 'updates' })} className="transition-state focus-ring animate-fade mt-10 flex min-h-12 w-full phone:py-3 items-center gap-3 rounded-lg bg-well px-4 text-left text-sm text-secondary hover:bg-hover hover:text-foreground">
      <EntryMark entry={first!.items[0]!} />
      <span className="min-w-0 flex-1 truncate phone:whitespace-normal">{words}</span>
      <Icon icon={ChevronRight} size={16} className="text-faint" />
    </button>
  )
}
