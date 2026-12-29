import { useQueryClient } from '@tanstack/react-query'
import { AlertTriangle, BellDot, Check, CheckCircle2, CircleAlert, CreditCard, KeyRound, Plug, Shield, Users } from 'lucide-react'
import { useState } from 'react'
import { ActionRequest } from '@/features/agent-actions'
import { Page, pageRow, useWeb, WaitingLines } from '@/features/settings'
import { useAccess } from '@/models/access'
import { isActionRequest } from '@shared/rest/agentActionsWords'
import { navigate } from '@/models/navigation'
import { useSidebarShown } from '@/models/settings'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { cn } from '@/lib/cn'
import { age } from '@/lib/format'
import { Button, Chevron, EmptyState, Icon, IconButton, Tabs, TabsList, TabsTrigger } from '@/ui'
import { ServiceGlyph } from '@/ui/ServiceMark'
import { useSessionEntries } from './data'
import { actionsOf, emptyOf, entriesOf, type Entry, type Group, groupsOf, type Kind, VIEWS, viewOf } from './items'
import { useInbox } from './pages'

const ICONS: Record<Kind, typeof Users> = { approval: BellDot, error: CircleAlert, finished: CheckCircle2, security: Shield, billing: CreditCard, request: KeyRound, integration: Plug, activity: Users }

export function InboxPage({ view: asked }: { view?: string }) {
  const view = viewOf(asked)
  const inbox = useInbox(view === 'unread')
  const client = useQueryClient()
  const sessions = useSessionEntries()
  const [error, setError] = useState('')
  const listed = useSidebarShown()
  const entries = entriesOf(inbox.data?.pages.flatMap((p) => p.items) ?? [], view, sessions.entries)
  const unavailable = inbox.data?.pages[0]?.unavailable === true
  const unread = entries.filter((e) => !e.read)

  const mark = async (rows: Entry[], what: 'read' | 'done') => {
    setError('')
    const local = rows.filter((e) => !e.remote).map((e) => e.id)
    if (local.length) sessions.mark(local, what)
    try {
      for (const { id } of rows.filter((e) => e.remote)) await call('inbox.mark', { id, mark: what })
    } catch (e) {
      setError(`Couldn't save the change: ${(e as Error).message}`)
    }
    await client.invalidateQueries({ queryKey: ['inbox'] })
  }

  const groups = groupsOf(entries)
  const sections = [
    { title: 'Requests from your organization', groups: groups.filter((g) => g.items[0]!.needsYou), count: entries.filter((e) => e.needsYou).length },
    { title: 'Ready and recent', groups: groups.filter((g) => !g.items[0]!.needsYou) },
  ].filter((section) => section.groups.length > 0)
  return (
    <Page
      title="Inbox"
      actions={
        <Button size="sm" variant="ghost" icon={Check} disabled={unread.length === 0} onClick={() => void mark(unread, 'read')}>
          Read all
        </Button>
      }
    >
      <p className="mb-4 text-sm text-muted-foreground">Sessions that need your input are under Needs input in Work.</p>
      {/* The sidebar has the same ones, when it is there. */}
      {!listed && (
      <div className="scroll-x">
      <Tabs value={view} onValueChange={(next) => navigate('inbox', { view: next })}>
        <TabsList>
          {VIEWS.map((v) => (
            <TabsTrigger key={v.id} value={v.id}>
              {v.label}
            </TabsTrigger>
          ))}
        </TabsList>
      </Tabs>
      </div>
      )}
      {error && (
        <p role="alert" className="mt-3 text-sm text-destructive">
          {error}
        </p>
      )}
      {unavailable && <p className="mt-4 text-sm text-muted-foreground">This Nexus server doesn&apos;t support the Inbox yet. Your finished and failed sessions still show here.</p>}
      {inbox.error && !inbox.data && entries.length === 0 && (
        <EmptyState icon={AlertTriangle} title="Couldn't load the Inbox" description={inbox.error.message} action={<Button onClick={() => void inbox.refetch()}>Try again</Button>} />
      )}
      {/* The sessions of this device still show: the failure is one line over them. */}
      {inbox.error && !inbox.data && entries.length > 0 && (
        <div role="alert" className="mt-5 flex items-center gap-3 rounded-md bg-well px-4 py-2 text-sm text-secondary ring-1 ring-ring-panel ring-inset">
          <Icon icon={AlertTriangle} className="text-waiting" />
          <span className="min-w-0 flex-1">Couldn&apos;t load updates from your organization. {inbox.error.message}</span>
          <Button size="sm" loading={inbox.isFetching} onClick={() => void inbox.refetch()}>
            Try again
          </Button>
        </div>
      )}
      {sections.map((section) => (
        <section key={section.title} aria-label={section.title} className="animate-fade mt-5">
          <h2 className="mb-1 text-sm font-medium text-foreground">
            {section.title}
            {section.count !== undefined && <span className="ml-1.5 font-normal text-faint tabular-nums">{section.count}</span>}
          </h2>
          <ul className="flex flex-col gap-px">
            {section.groups.map((group) => (group.items.length === 1 ? <One key={group.key} entry={group.items[0]!} mark={mark} /> : <Many key={group.key} group={group} mark={mark} />))}
          </ul>
        </section>
      ))}
      {inbox.isPending ? (
        <div className="mt-5">
          <WaitingLines what="the Inbox" />
        </div>
      ) : (
        entries.length === 0 && !unavailable && !(inbox.error && !inbox.data) && <EmptyState {...emptyOf(view)} />
      )}
      {inbox.hasNextPage && (
        <div className="flex justify-center py-4">
          <Button loading={inbox.isFetchingNextPage} onClick={() => void inbox.fetchNextPage()}>
            Load more
          </Button>
          {inbox.isFetchNextPageError && <span className="ml-3 text-sm text-destructive">Couldn't load more: {inbox.error?.message}</span>}
        </div>
      )}
    </Page>
  )
}

const Mark = ({ entry: { service, kind, needsYou } }: { entry: Entry }) => (service ? <ServiceGlyph id={service} name={service} size="size-4" /> : <Icon icon={ICONS[kind]} className={needsYou ? 'text-waiting' : 'text-icon'} />)

type Marking = (rows: Entry[], what: 'read' | 'done') => Promise<void>

function Many({ group, mark }: { group: Group; mark: Marking }) {
  const [open, setOpen] = useState(false)
  const head = group.items[0]!
  const unread = group.items.some((e) => !e.read)
  return (
    <li>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className={cn(pageRow, 'w-[calc(100%+16px)] py-1.5 text-left')}>
        <span aria-hidden className={`size-1.5 shrink-0 rounded-full ${unread ? 'bg-info' : ''}`} />
        <Mark entry={head} />
        <span className="min-w-0 flex-1">
          <span className={`block truncate text-sm ${unread ? 'font-medium text-foreground' : 'text-secondary'}`}>{group.title}</span>
          <span className="block truncate text-xs text-faint">{head.context}</span>
        </span>
        <Chevron open={open} className="text-faint" />
      </button>
      {open && (
        <ul className="animate-fade ml-7 flex flex-col gap-px">
          {group.items.map((entry) => (
            <One key={entry.id} entry={entry} mark={mark} />
          ))}
        </ul>
      )}
    </li>
  )
}

function One({ entry, mark }: { entry: Entry; mark: Marking }) {
  const web = useWeb()
  const relay = !!useAccess().features.actionRelay
  if (relay && isActionRequest(entry.approval)) return <Asks entry={entry} mark={mark} />
  const open = () => {
    if (!entry.read) void mark([entry], 'read')
    const to = entry.target
    if (!to) return
    if ('session' in to) navigate('session', { session: to.session })
    else if ('settings' in to) navigate('settings', { section: to.settings, ...(to.row && { row: to.row }) })
    else if ('artifact' in to) navigate('library', { open: to.artifact })
    else if ('site' in to) web.openSite(to.site)
    else web.open(to.web)
  }
  return (
    <li className={cn(pageRow, 'group/item')}>
      <span aria-hidden className={`size-1.5 shrink-0 rounded-full ${entry.read ? '' : 'bg-info'}`} />
      <Mark entry={entry} />
      <button type="button" onClick={open} className="min-w-0 flex-1 py-1.5 text-left">
        <span className={`block truncate text-sm ${entry.read ? 'text-secondary' : 'font-medium text-foreground'}`}>
          {entry.title}
          {entry.count > 1 && ` (${entry.count})`}
          {!entry.read && <span className="sr-only">, unread</span>}
        </span>
        <span className="block truncate text-xs text-faint">{entry.context}</span>
      </button>
      <Tail entry={entry} mark={mark} />
    </li>
  )
}

/** A bot's or a cloud session's request to change the app: Approve and Deny on the row. */
function Asks({ entry, mark }: { entry: Entry; mark: Marking }) {
  return (
    <li className={cn(pageRow, 'group/item items-start')}>
      <span aria-hidden className={`mt-3 size-1.5 shrink-0 rounded-full ${entry.read ? '' : 'bg-info'}`} />
      <span className="mt-2 flex">
        <Mark entry={entry} />
      </span>
      <ActionRequest id={entry.approval!} fallback={entry.title} context={entry.context} onAnswered={() => !entry.read && void mark([entry], 'read')} />
      <span className="mt-1.5 flex items-center">
        <Tail entry={entry} mark={mark} />
      </span>
    </li>
  )
}

function Tail({ entry, mark }: { entry: Entry; mark: Marking }) {
  return (
    <>
      <span className="transition-state flex opacity-0 group-focus-within/item:opacity-100 group-hover/item:opacity-100">
        {actionsOf(entry).read && <IconButton size="sm" icon={Check} label="Mark read" onClick={() => void mark([entry], 'read')} />}
        {actionsOf(entry).done && (
          <Button size="sm" variant="ghost" onClick={() => void mark([entry], 'done')}>
            Done
          </Button>
        )}
      </span>
      <time dateTime={entry.at} className="w-10 shrink-0 text-right text-xs tabular-nums text-faint">
        {entry.at && age(Date.parse(entry.at), now())}
      </time>
    </>
  )
}
