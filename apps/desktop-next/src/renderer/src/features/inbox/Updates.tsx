import { useQueryClient } from '@tanstack/react-query'
import { AlertTriangle, BellDot, Check, CreditCard, KeyRound, Megaphone, Plug, Shield, Users } from 'lucide-react'
import { useState } from 'react'
import { pageRow, WaitingLines } from '@/features/settings'
import { failed } from '@/models/notices'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { cn } from '@/lib/cn'
import { age } from '@/lib/format'
import { AnimatedList, Button, Chevron, EmptyState, Icon, IconButton } from '@/ui'
import { ServiceGlyph } from '@/ui/ServiceMark'
import { entriesOf, type Entry, type Group, groupsOf, type Kind } from './items'
import type { useInbox } from './pages'
import { useGo } from './useGo'

const ICONS: Record<Kind, typeof Users> = { approval: BellDot, security: Shield, billing: CreditCard, request: KeyRound, integration: Plug, activity: Users }
type Marking = (rows: readonly Entry[], what: 'read' | 'done') => Promise<void>

/** News of the organization, and how to mark it. */
export function useUpdates(inbox: ReturnType<typeof useInbox>) {
  const client = useQueryClient()
  const entries = entriesOf(inbox.data?.pages.flatMap((page) => page.items) ?? [], now())
  const mark: Marking = async (rows, what) => {
    try {
      for (const { id } of rows) await call('inbox.mark', { id, mark: what })
    } catch (error) {
      failed("Couldn't save the change")(error)
    }
    await client.invalidateQueries({ queryKey: ['inbox'] })
  }
  return { entries, unread: entries.filter((entry) => !entry.read), mark }
}

export function Updates({ inbox, entries, mark }: { inbox: ReturnType<typeof useInbox>; entries: readonly Entry[]; mark: Marking }) {
  if (inbox.isPending) return <WaitingLines what="updates" />
  if (inbox.error && !inbox.data) return <EmptyState icon={AlertTriangle} title="Couldn't load updates" description={inbox.error.message} action={<Button onClick={() => void inbox.refetch()}>Try again</Button>} />
  if (inbox.data?.pages[0]?.unavailable) return <EmptyState icon={Megaphone} title="No updates here" description="This Nexus server doesn't send updates yet." />
  if (entries.length === 0) return <EmptyState icon={Megaphone} title="No updates" />
  return (
    <>
      <AnimatedList as="ul" className="animate-fade flex flex-col gap-px">
        {groupsOf(entries).map((group) => (group.items.length === 1 ? <One key={group.key} entry={group.items[0]!} mark={mark} /> : <Many key={group.key} group={group} mark={mark} />))}
      </AnimatedList>
      {inbox.hasNextPage && (
        <div className="flex justify-center py-4">
          <Button loading={inbox.isFetchingNextPage} onClick={() => void inbox.fetchNextPage()}>
            Load more
          </Button>
          {inbox.isFetchNextPageError && <span className="ml-3 self-center text-sm text-destructive">Couldn&apos;t load more: {inbox.error?.message}</span>}
        </div>
      )}
    </>
  )
}

export const EntryMark = ({ entry: { service, kind } }: { entry: Entry }) => (service ? <ServiceGlyph id={service} name={service} size="size-4" /> : <Icon icon={ICONS[kind]} className="text-icon" />)

function Many({ group, mark }: { group: Group; mark: Marking }) {
  const [open, setOpen] = useState(false)
  const unread = group.items.some((entry) => !entry.read)
  return (
    <li>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className={cn(pageRow, 'min-h-10 w-[calc(100%+16px)] py-1.5 text-left')}>
        <Dot on={unread} />
        <EntryMark entry={group.items[0]!} />
        <span className={cn('min-w-0 flex-1 truncate text-sm', unread ? 'font-medium text-foreground' : 'text-secondary')}>{group.title}</span>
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

const Dot = ({ on }: { on: boolean }) => <span aria-hidden className={cn('size-1.5 shrink-0 rounded-full', on && 'bg-info')} />

function One({ entry, mark }: { entry: Entry; mark: Marking }) {
  const go = useGo()
  const open = () => {
    if (!entry.read) void mark([entry], 'read')
    if (entry.target) go(entry.target)
  }
  const title = entry.count > 1 ? `${entry.title} (${entry.count})` : entry.title
  const words = cn('min-w-0 flex-1 py-1.5 text-left text-sm wrap-anywhere', entry.read ? 'text-secondary' : 'font-medium text-foreground')
  return (
    <li className={cn(pageRow, 'group/item relative min-h-10')}>
      <Dot on={!entry.read} />
      <EntryMark entry={entry} />
      {entry.read && !entry.target ? (
        <span className={words}>{title}</span>
      ) : (
        <button type="button" onClick={open} className={cn(words, 'after:absolute after:inset-0 after:rounded-control')}>
          {title}
          {!entry.read && <span className="sr-only">, unread</span>}
        </button>
      )}
      <span className="transition-state relative flex opacity-0 group-focus-within/item:opacity-100 group-hover/item:opacity-100 [@media(hover:none)]:opacity-100">
        {!entry.read && <IconButton size="sm" icon={Check} label="Mark read" onClick={() => void mark([entry], 'read')} />}
        <Button size="sm" variant="ghost" onClick={() => void mark([entry], 'done')}>
          Done
        </Button>
      </span>
      <time dateTime={entry.at} className="w-10 shrink-0 text-right text-xs tabular-nums text-faint">
        {entry.at && age(Date.parse(entry.at), now())}
      </time>
    </li>
  )
}
