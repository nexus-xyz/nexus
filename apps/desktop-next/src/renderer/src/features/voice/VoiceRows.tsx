import { Row, Section } from '@/features/settings'
import { platform } from '@/services/platform'
import { Switch } from '@/ui'
import { useVoiceSettings } from './state'

/** What a voice call may do by itself. Both are off until the person turns them on. */
export function VoiceRows() {
  const { notes, cards } = useVoiceSettings()
  const secured = platform().has.desktop && platform().os === 'mac'
  return (
    <Section>
      <Row anchor="voice-notes" label="Spoken progress updates" hint="Nexus tells you when the agent finishes a step, at most every 20 seconds.">
        <Switch label="Spoken progress updates" checked={notes} onCheckedChange={(notes) => useVoiceSettings.setState({ notes })} />
      </Row>
      <Row anchor="voice-cards" label="Answer requests by voice" hint={`Nexus reads approvals and questions aloud and takes your answer. Risky approvals ${secured ? 'still need Touch ID' : 'must be answered on the screen'}.`}>
        <Switch label="Answer requests by voice" checked={cards} onCheckedChange={(cards) => useVoiceSettings.setState({ cards })} />
      </Row>
    </Section>
  )
}
