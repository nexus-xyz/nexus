import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, Loaded, Note, Row, Section, Status } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { Button, EmptyState, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import type { CalendarEntry, MeetingsStatus } from '@shared/rest/meetings'
import { useAct } from './useMeetings'
import { addable, CANNOT_ADD, guestsOf, removeHint, spanOf, split, stateOf, waits, windowOf } from './words'

/** The person's Google Calendar, a week back and a week ahead, and where Nexus joins. */
export function Calendar({ blocked }: { blocked: MeetingsStatus['blocked'] }) {
  // One window as long as the page is open, so that each read takes the place of the last.
  const [span] = useState(() => windowOf(now()))
  const calendar = useQuery({
    queryKey: ['meetings', 'calendar', span.from],
    queryFn: () => call('meetings.calendar', span),
    enabled: !blocked || blocked === 'bot_unconfigured',
    refetchInterval: 30_000,
    refetchOnWindowFocus: true,
  })
  if (blocked === 'calendar_not_connected') return <Needs what="connect" />
  if (blocked === 'calendar_unavailable') return <Needs what="admin" />
  return (
    <Loaded query={calendar} what="your calendar" rows={5}>
      {(data) => {
        if ('needs' in data) return <Needs what={data.needs} />
        const { upcoming, past } = split(data.entries, now())
        const joins = !blocked
        return (
          <>
            {!joins && <Note>Nexus can&apos;t join calls on this server.</Note>}
            <Section title="Upcoming" foot={joins && 'Nexus says in the chat of the call that it takes notes. Anyone there can say “Nexus, stop listening” or “Nexus, leave”.'}>
              {upcoming.map((entry) => (
                <Entry key={entry.event.eventId} entry={entry} joins={joins} />
              ))}
              {upcoming.length === 0 && <Row label="No meetings in the next 7 days" />}
            </Section>
            {past.length > 0 && (
              <Section title="Past 7 days">
                {past.map((entry) => (
                  <Entry key={entry.event.eventId} entry={entry} joins={joins} />
                ))}
              </Section>
            )}
          </>
        )
      }}
    </Loaded>
  )
}

const Needs = ({ what }: { what: 'connect' | 'admin' }) =>
  what === 'connect' ? (
    <EmptyState
      title="Connect Google Calendar"
      description="Nexus reads your events, so you can add it to a call. Only you see your calendar here."
      action={
        <Button variant="primary" onClick={() => navigate('settings', { section: 'connections', row: 'google-calendar' })}>
          Connect
        </Button>
      }
    />
  ) : (
    <EmptyState title="Google Calendar isn't available" description="Ask an owner or admin of your organization to allow it." />
  )

function Entry({ entry, joins }: { entry: CalendarEntry; joins: boolean }) {
  const { userId } = useAccess()
  const { act, ask, busy } = useAct()
  const { meeting, event } = entry
  const state = meeting && stateOf(meeting.state, true)
  const add = (every?: boolean) => void act(() => call('meetings.add', { entry, every }), "Couldn't add Nexus", every ? 'Nexus joins every event of this series' : 'Nexus joins a minute before the start')
  const others = meeting && meeting.by.userId !== userId && `added by ${meeting.by.name || 'a member'}`
  return (
    <Row label={entry.title || 'No title'} hint={[spanOf(event.startsAt, event.endsAt), guestsOf(entry), others].filter(Boolean).join(' · ')} open={meeting && (() => navigate('meeting', { meeting: meeting.id }))}>
      {state && <Status tone={state.tone}>{state.word}</Status>}
      {joins && !meeting && !entry.canAdd && entry.cannotAdd && <span className="text-xs text-muted-foreground">{CANNOT_ADD[entry.cannotAdd]}</span>}
      {joins && addable(entry) && (event.seriesKey ? (
        <Menu>
          <MenuTrigger asChild>
            <Button size="sm" loading={busy}>
              Add Nexus
            </Button>
          </MenuTrigger>
          <MenuContent align="end">
            <MenuItem onSelect={() => add()}>This event</MenuItem>
            <MenuItem onSelect={() => add(true)}>Every event</MenuItem>
          </MenuContent>
        </Menu>
      ) : (
        <Button size="sm" loading={busy} onClick={() => add()}>
          Add Nexus
        </Button>
      ))}
      {meeting && waits(meeting.state) && (
        <Button size="sm" loading={busy} onClick={() => confirm({ title: 'Remove Nexus from this meeting?', body: removeHint(meeting.state), action: 'Remove', danger: true, run: () => ask(() => call('meetings.control', { id: meeting.id, action: 'remove' })) })}>
          Remove
        </Button>
      )}
    </Row>
  )
}
