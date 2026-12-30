import { useMemo, useState } from 'react'
import { Row, Section } from '@/features/settings'
import { call } from '@/services/platform'
import { Badge, Button, Input } from '@/ui'
import type { MeetingDetail, Speaker } from '@shared/rest/meetings'
import { useAct } from './useMeetings'
import { clockOf, nameIn, voiceName, voicesOf } from './words'

/** Every word of the call, and whose it is. */
export function Transcript({ meeting, more }: { meeting: MeetingDetail; more?: { busy: boolean; load(): void } }) {
  const voices = useMemo(() => voicesOf(meeting.speakers, meeting.turns), [meeting.speakers, meeting.turns])
  return (
    <>
      {voices.length > 0 && meeting.mine && (
        <Section title="Speakers">
          {voices.map((voice) => (
            <Voice key={`${voice.channel}:${voice.label}`} id={meeting.id} voice={voice} />
          ))}
        </Section>
      )}
      <Section title="Transcript" foot="Nexus keeps the text only. No audio is stored.">
        {meeting.turns.length === 0 ? (
          <Row label="Nothing yet" />
        ) : (
          <ol className="selectable flex flex-col gap-4 py-4">
            {meeting.turns.map((turn) => (
              <li key={turn.seq} className="text-base break-words">
                <div className="flex items-baseline gap-2 text-xs">
                  <span className="font-medium text-foreground">{nameIn(voices, turn)}</span>
                  <span className="text-faint tabular-nums">{clockOf(turn.startMs)}</span>
                </div>
                <p className="mt-0.5 text-pretty text-secondary">{turn.text}</p>
              </li>
            ))}
          </ol>
        )}
      </Section>
      {more && (
        <Button size="sm" loading={more.busy} onClick={more.load}>
          Show more
        </Button>
      )}
    </>
  )
}

function Voice({ id, voice }: { id: string; voice: Speaker }) {
  const { act, busy } = useAct()
  const [typed, setTyped] = useState<string>()
  const name = typed?.trim()
  const keep = async () => {
    if (name && !busy && (name === voice.name || (await act(() => call('meetings.nameSpeaker', { id, channel: voice.channel, label: voice.label, name }), "Couldn't rename the speaker")))) setTyped(undefined)
  }
  if (typed === undefined)
    return (
      <Row label={voiceName(voice)}>
        {voice.guessed && <Badge>Guessed</Badge>}
        <Button size="sm" variant="ghost" onClick={() => setTyped(voice.name)}>
          Rename
        </Button>
      </Row>
    )
  return (
    <Row label={voiceName(voice)}>
      <Input aria-label={`Name of ${voiceName(voice)}`} autoFocus className="w-44" maxLength={200} disabled={busy} value={typed} onChange={(e) => setTyped(e.target.value)} onKeyDown={(e) => (e.key === 'Enter' ? void keep() : e.key === 'Escape' && setTyped(undefined))} />
      <Button size="sm" loading={busy} disabled={!name} onClick={() => void keep()}>
        Save
      </Button>
      <Button size="sm" variant="ghost" disabled={busy} onClick={() => setTyped(undefined)}>
        Cancel
      </Button>
    </Row>
  )
}
