import { useState } from 'react'
import { Block, Loaded, Options, Row, Section, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { Button, Input, Switch } from '@/ui'
import { NAME_MAX, type NexusVoice, PRESETS, preview, type Tone } from '@shared/nexus-agent/personality'
import { useVoice } from './parts'

// What the person calls Nexus and how it sounds, saved together. Tone only: it never changes facts, numbers or what
// needs their approval.

export function Personality() {
  const voice = useVoice()
  // Here, over the form that starts again from what was saved, so that "Saved" outlives it.
  const save = useSave(['nexus', 'voice'])
  return (
    <Loaded query={voice} what="the personality">
      {(now) => (now ? <Form key={JSON.stringify(now)} now={now} save={save} /> : <Section><Row label="This Nexus server can’t change the name or tone yet." /></Section>)}
    </Loaded>
  )
}

const TONE: Record<Tone, { label: string; hint: string }> = {
  calm: { label: 'Calm', hint: 'Even and brief. The default.' },
  warm: { label: 'Warm', hint: 'Friendly, a little more said.' },
  direct: { label: 'Direct', hint: 'Just the facts, shortest.' },
  lively: { label: 'Lively', hint: 'Lighter, with some humor.' },
}
const SLIDERS = [
  ['length', 'Length', 'Brief', 'Detailed'],
  ['formality', 'Formality', 'Casual', 'Formal'],
  ['humour', 'Humor', 'None', 'Some'],
] as const

function Form({ now, save }: { now: NexusVoice; save: ReturnType<typeof useSave> }) {
  const [draft, setDraft] = useState(now)
  const change = (part: Partial<NexusVoice>) => setDraft({ ...draft, ...part })
  const changed = JSON.stringify({ ...draft, name: draft.name.trim() || 'Nexus' }) !== JSON.stringify(now)
  return (
    <form onSubmit={(event) => (event.preventDefault(), changed && void save.save(() => call('nexus.setVoice', draft)))}>
      <Section anchor="name">
        <Row label="Name" hint="What you call it. Empty is Nexus.">
          <div className="w-44">
            <Input aria-label="Name of Nexus" placeholder="Nexus" maxLength={NAME_MAX} autoComplete="off" spellCheck={false} value={draft.name} onChange={(event) => change({ name: event.target.value })} />
          </div>
        </Row>
      </Section>
      <Section title="Tone" anchor="tone">
        <Options<NexusVoice['tone']>
          label="Tone"
          value={draft.tone}
          options={(Object.keys(TONE) as Tone[]).map((value) => ({ value, ...TONE[value] }))}
          onPick={(tone) => tone !== 'custom' && change({ tone, ...PRESETS[tone] })}
        />
        {SLIDERS.map(([key, label, low, high]) => (
          <Row key={key} label={label}>
            <span className="flex items-center gap-2 text-xs text-muted-foreground">
              <span aria-hidden className="w-12 text-right">{low}</span>
              <input type="range" aria-label={label} aria-valuetext={`${draft[key]} of 100, from ${low} to ${high}`} min={0} max={100} step={5} className="w-32 accent-primary" value={draft[key]} onChange={(event) => change({ [key]: Number(event.target.value) })} />
              <span aria-hidden className="w-16 shrink-0">{high}</span>
            </span>
          </Row>
        ))}
        <Row label="Emoji" anchor="emoji">
          <Switch label="Emoji" checked={draft.emoji} onCheckedChange={(emoji) => change({ emoji })} />
        </Row>
        <Row label="Shorter answers by text" hint="When you text Nexus, as on Telegram." anchor="texts">
          <Switch label="Shorter answers by text" checked={draft.shortTexts} onCheckedChange={(shortTexts) => change({ shortTexts })} />
        </Row>
        <Block label="Preview">
          <p aria-live="polite" className="text-sm text-secondary">
            {preview(draft)}
          </p>
        </Block>
      </Section>
      <div className="flex min-h-7 items-center justify-end gap-2">
        {save.status}
        {changed && (
          <>
            <Button size="sm" variant="ghost" onClick={() => setDraft(now)}>
              Cancel
            </Button>
            <Button size="sm" variant="primary" type="submit" loading={save.busy}>
              Save
            </Button>
          </>
        )}
      </div>
    </form>
  )
}
