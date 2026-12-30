import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, Loaded, Row, Section, useWeb } from '@/features/settings'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Checkbox } from '@/ui'
import type { MeetingDetail, Recipients } from '@shared/rest/meetings'
import { useAct } from './useMeetings'
import { momentOf } from './words'

/** Who outside the organization gets the notes. Only the person who recorded the meeting decides it. */
export function Sharing({ meeting }: { meeting: MeetingDetail }) {
  const read = useQuery({ queryKey: ['meetings', 'recipients', meeting.id], queryFn: () => call('meetings.recipients', { id: meeting.id }) })
  return (
    <Section title="Share outside your organization" foot="They see the summary, the decisions and the action items. Never the transcript.">
      <Link meeting={meeting} />
      <Loaded query={read} what="the recipients" rows={1}>
        {(data) => data.recipients.length > 0 && <Emails key={data.confirmedAt} id={meeting.id} data={data} />}
      </Loaded>
    </Section>
  )
}

function Link({ meeting }: { meeting: MeetingDetail }) {
  const { site } = useWeb()
  const { act, ask, busy } = useAct()
  const [path, setPath] = useState<string>()
  const url = path && `${site}${path}`
  const make = () => act(async () => setPath((await call('meetings.link', { id: meeting.id })).path), "Couldn't create the link")
  const live = !!url || !!meeting.linkAt
  return (
    <Row label="Public link" hint={url ? <span className="selectable break-all text-foreground">{url}</span> : live ? `Created ${momentOf(meeting.linkAt)}. It was shown once. A new link replaces it.` : 'Anyone who has it can read the notes'}>
      {url && (
        <Button size="sm" onClick={() => void navigator.clipboard.writeText(url).then(() => notify('Copied'), failed("Couldn't copy the link"))}>
          Copy
        </Button>
      )}
      {!url && (
        <Button size="sm" loading={busy} onClick={() => void make()}>
          {live ? 'Replace link' : 'Create link'}
        </Button>
      )}
      {live && (
        <Button
          size="sm"
          variant="ghost"
          disabled={busy}
          onClick={() => confirm({ title: 'Turn off the public link?', body: 'Anyone who has it can no longer open it.', action: 'Turn off', danger: true, run: () => ask(() => call('meetings.unlink', { id: meeting.id }).then(() => setPath(undefined))) })}
        >
          Turn off
        </Button>
      )}
    </Row>
  )
}

function Emails({ id, data: { recipients, confirmedAt } }: { id: string; data: Recipients }) {
  const { act, busy } = useAct()
  const [picked, setPicked] = useState(() => new Set(recipients.filter((one) => one.confirmed || one.sentAt).map(({ email }) => email)))
  const waiting = recipients.filter(({ sentAt }) => !sentAt)
  const count = waiting.filter(({ email }) => picked.has(email)).length
  const changed = !confirmedAt || waiting.some(({ email, confirmed }) => confirmed !== picked.has(email))
  const toggle = (email: string, on: boolean) => setPicked((was) => new Set(on ? [...was, email] : [...was].filter((one) => one !== email)))
  return (
    <>
      {recipients.map(({ email, name, always, confirmed, sentAt }) => (
        <Row
          key={email}
          lead={<Checkbox label={`Email the notes to ${email}`} checked={picked.has(email)} disabled={!!sentAt || busy} onCheckedChange={(on) => toggle(email, on)} />}
          label={name || email}
          hint={[name && email, always && 'Every time'].filter(Boolean).join(' · ')}
        >
          {(sentAt || (confirmed && confirmedAt)) && <span className="text-xs text-muted-foreground">{sentAt ? `Sent ${momentOf(sentAt)}` : 'Will be sent'}</span>}
        </Row>
      ))}
      {waiting.length > 0 && changed && (
        <Row label="Nobody gets an email before you confirm">
          <Button size="sm" variant="primary" loading={busy} onClick={() => void act(() => call('meetings.confirm', { id, emails: [...picked] }), "Couldn't save the recipients", count ? 'The notes will be sent' : 'Nobody gets an email')}>
            {count ? `Email ${count} ${count === 1 ? 'person' : 'people'}` : 'Email nobody'}
          </Button>
        </Row>
      )}
    </>
  )
}
