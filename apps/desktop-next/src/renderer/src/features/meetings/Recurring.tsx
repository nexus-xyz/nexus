import { useQuery } from '@tanstack/react-query'
import { X } from 'lucide-react'
import { useState } from 'react'
import { Loaded, Row, SaveButton, Section, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { EmptyState, IconButton, Input, Switch } from '@/ui'
import type { Series } from '@shared/rest/meetings'
import { useNotes } from './Notes'
import { whole } from './useMeetings'
import { isChannelId, seriesIn } from './words'

/** What happens by itself in each recurring meeting. */
export function Recurring() {
  const saved = useQuery({ queryKey: ['meetings', 'series'], queryFn: () => call('meetings.series') })
  const notes = useNotes()
  return (
    <Loaded query={saved} what="your recurring meetings">
      {(own) => (
        <Loaded query={whole(notes, notes.data?.pages.flatMap((page) => page.meetings))} what="your meetings">
          {(meetings) => {
            const all = seriesIn(own, meetings)
            return all.length ? all.map((one) => <One key={one.key} series={one} />) : <EmptyState title="No recurring meetings yet" description="Add Nexus to a meeting that repeats, and what it does each time shows here." />
          }}
        </Loaded>
      )}
    </Loaded>
  )
}

function One({ series }: { series: Series }) {
  const { save, status, busy } = useSave(['meetings', 'series'])
  const [typed, setTyped] = useState<string>()
  const set = (change: Partial<Series>) => save(() => call('meetings.setSeries', { series: { ...series, ...change } }))
  const channel = typed?.trim()
  const wrong = !!channel && !isChannelId(channel)
  const changed = channel !== undefined && channel !== series.slackChannel
  const keep = async () => {
    if (changed && !wrong && !busy && (await set({ slackChannel: channel }))) setTyped(undefined)
  }
  return (
    <Section title={series.title || 'No title'} action={status}>
      <Row label="Join every time">
        <Switch label="Join every time" checked={series.autoStart} disabled={busy} onCheckedChange={(autoStart) => void set({ autoStart })} />
      </Row>
      <Row label="Send the notes to invited members" hint="In their Inbox and by email">
        <Switch label="Send the notes to invited members" checked={series.sendToMembers} disabled={busy} onCheckedChange={(sendToMembers) => void set({ sendToMembers })} />
      </Row>
      <Row label="Slack channel" hint={wrong ? "A channel's ID, such as C0123456789" : 'Gets the summary, posted as you'}>
        <SaveButton changed={changed} disabled={wrong || busy} onClick={() => void keep()} />
        <Input aria-label="Slack channel" aria-invalid={wrong} placeholder="C0123456789" className="w-36" disabled={busy} value={typed ?? series.slackChannel} onChange={(e) => setTyped(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && void keep()} />
      </Row>
      {series.alwaysSendTo.map((email) => (
        <Row key={email} nested label={email} hint="Outside your organization. Gets the notes each time.">
          <IconButton size="sm" icon={X} label={`Remove ${email}`} disabled={busy} onClick={() => void set({ alwaysSendTo: series.alwaysSendTo.filter((one) => one !== email) })} />
        </Row>
      ))}
    </Section>
  )
}
