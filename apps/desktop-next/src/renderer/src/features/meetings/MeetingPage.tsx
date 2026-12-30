import { useInfiniteQuery, useQueryClient } from '@tanstack/react-query'
import { ArrowLeft, Ellipsis, Pause, Play, Trash2, UserMinus } from 'lucide-react'
import { confirm, Loaded, Note, Row, Section, Status } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Badge, Button, EmptyState, IconButton, Menu, MenuContent, MenuItem, MenuTrigger, ViewBar } from '@/ui'
import type { MeetingDetail } from '@shared/rest/meetings'
import { ActionItems } from './ActionItems'
import { IfOn } from './Meetings'
import { Sharing } from './Sharing'
import { Transcript } from './Transcript'
import { useAct, useStatus, whole } from './useMeetings'
import { controlsOf, hasNotes, linesOf, mayDelete, momentOf, readsAgain, removeHint, stateOf, unanswered, waits } from './words'

/** One meeting: how it goes, its notes, what came of it, and what was said. */
export function MeetingPage({ meeting: id }: { meeting: string }) {
  const status = useStatus()
  const read = useInfiniteQuery({
    queryKey: ['meetings', 'one', id],
    queryFn: ({ pageParam }) => call('meetings.get', { id, after: pageParam }),
    initialPageParam: undefined as number | undefined,
    getNextPageParam: (last) => last?.next,
    refetchInterval: ({ state: { data } }) => readsAgain(data?.pages[0]?.state),
    enabled: status.data?.enabled === true,
  })
  const pages = read.data?.pages
  const first = pages?.[0]
  // The first part tells of the meeting, and each has its own turns.
  const meeting = pages && (first ? { ...first, turns: pages.flatMap((page) => page?.turns ?? []) } : null)
  return (
    <>
      <Head meeting={meeting ?? undefined} />
      <div className="scroll-y min-h-0 flex-1">
        <div className="mx-auto w-full max-w-180 px-6 pt-6 pb-16">
          <IfOn status={status}>
            {() => (
              <Loaded query={whole(read, meeting)} what="this meeting" rows={5}>
                {(data) => (data ? <Body key={data.id} meeting={data} more={read.hasNextPage ? { busy: read.isFetchingNextPage, load: () => void read.fetchNextPage() } : undefined} /> : <EmptyState title="Meeting not found" description="It was deleted, or it isn't shared with you." />)}
              </Loaded>
            )}
          </IfOn>
        </div>
      </div>
    </>
  )
}

function Head({ meeting }: { meeting?: MeetingDetail }) {
  const access = useAccess()
  const client = useQueryClient()
  const { act, ask, busy } = useAct()
  const controls = meeting ? controlsOf(meeting, access.userId) : []
  const press = (action: 'pause' | 'resume' | 'retry', problem: string) => act(() => call('meetings.control', { id: meeting!.id, action }), problem)
  const deletes = meeting && mayDelete(meeting, access.role)
  const remove = () => confirm({ title: 'Remove Nexus from this meeting?', body: removeHint(meeting!.state), action: 'Remove', danger: true, run: () => ask(() => call('meetings.control', { id: meeting!.id, action: 'remove' })) })
  const erase = () =>
    confirm({
      title: `Delete “${meeting!.title}”?`,
      body: 'Its notes, its transcript and its public link are deleted for everyone.',
      action: 'Delete',
      danger: true,
      run: async () => {
        await call('meetings.delete', { id: meeting!.id })
        navigate('meetings', { tab: 'notes' })
        // Not this one: there is nothing to read again.
        void client.invalidateQueries({ queryKey: ['meetings'], predicate: ({ queryKey }) => !queryKey.includes(meeting!.id) })
      },
    })
  return (
    <ViewBar border>
      <IconButton size="sm" icon={ArrowLeft} label="Back to Meetings" onClick={() => navigate('meetings', !meeting || waits(meeting.state) ? {} : { tab: 'notes' })} />
      <h1 className="min-w-0 flex-1 truncate text-row font-semibold text-foreground">{meeting ? meeting.title || 'No title' : 'Meeting'}</h1>
      <div className="no-drag flex shrink-0 items-center gap-1">
        {controls.includes('pause') && (
          <Button size="sm" variant="ghost" icon={Pause} loading={busy} onClick={() => void press('pause', "Couldn't pause Nexus")}>
            Pause
          </Button>
        )}
        {controls.includes('resume') && (
          <Button size="sm" icon={Play} loading={busy} onClick={() => void press('resume', "Couldn't resume Nexus")}>
            Resume
          </Button>
        )}
        {meeting?.mine && meeting.state === 'failed' && (
          <Button size="sm" loading={busy} onClick={() => void press('retry', "Couldn't start the notes again")}>
            Try again
          </Button>
        )}
        {(deletes || controls.includes('remove')) && (
          <Menu>
            <MenuTrigger asChild>
              <IconButton icon={Ellipsis} label="More for this meeting" tooltip={false} />
            </MenuTrigger>
            <MenuContent align="end">
              {controls.includes('remove') && (
                <MenuItem icon={UserMinus} movesFocus onSelect={remove}>
                  Remove Nexus
                </MenuItem>
              )}
              {deletes && (
                <MenuItem icon={Trash2} destructive movesFocus onSelect={erase}>
                  Delete
                </MenuItem>
              )}
            </MenuContent>
          </Menu>
        )}
      </div>
    </ViewBar>
  )
}

const Bullets = ({ lines }: { lines: readonly string[] }) => (
  <ul className="selectable flex list-disc flex-col gap-1.5 py-3.5 pl-4 text-base text-pretty break-words text-foreground marker:text-faint">
    {lines.map((line, at) => (
      <li key={at}>{line}</li>
    ))}
  </ul>
)

function Body({ meeting, more }: { meeting: MeetingDetail; more?: { busy: boolean; load(): void } }) {
  const { word, tone } = stateOf(meeting.state, meeting.bot)
  const notes = hasNotes(meeting.state)
  const by = meeting.mine ? 'you' : meeting.by.name || 'a member'
  return (
    <>
      <div className="mb-5 flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-muted-foreground">
        <Status tone={tone}>{word}</Status>
        <span>{momentOf(meeting.startedAt)}</span>
        <span>{meeting.bot ? `Nexus added by ${by}` : `Recorded by ${by}`}</span>
      </div>
      {linesOf(meeting).map(({ text, bad }) => (
        <Note key={text} tone={bad ? 'danger' : undefined}>
          {text}
        </Note>
      ))}
      {notes && !!meeting.summary?.bullets.length && (
        <Section title="Summary">
          <Bullets lines={meeting.summary.bullets} />
        </Section>
      )}
      {notes && !!meeting.summary?.decisions.length && (
        <Section title="Decisions">
          <Bullets lines={meeting.summary.decisions} />
        </Section>
      )}
      {notes && meeting.items.length > 0 && <ActionItems meeting={meeting} />}
      {notes && meeting.asked.length > 0 && (
        <Section title="Asked in the call">
          {meeting.asked.map((one) => (
            <Row key={one.id} label={<span className="selectable">{one.text}</span>} hint={<span className="selectable">{unanswered(one) ?? `Nexus: ${one.answer}`}</span>}>
              <span className="text-xs text-muted-foreground">{one.by}</span>
            </Row>
          ))}
        </Section>
      )}
      {notes && meeting.mine && <Sharing meeting={meeting} />}
      {meeting.attendees.length > 0 && (
        <Section title="Attendees">
          {meeting.attendees.map(({ email, name, userId }) => (
            <Row key={email} label={name || email} hint={name && email}>
              {!userId && <Badge>Outside your organization</Badge>}
            </Row>
          ))}
        </Section>
      )}
      {!waits(meeting.state) && meeting.state !== 'missed' && <Transcript meeting={meeting} more={more} />}
    </>
  )
}
