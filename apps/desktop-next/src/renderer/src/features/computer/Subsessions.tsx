import { More, Note, Section } from '@/features/settings'
import { agentName } from '@/lib/format'
import { useSignedIn } from '@/models/account'
import { AgentMark } from '@/ui'
import type { EngineSettings as Settings } from '@shared/nexus-kit/protocol/types'
import { EngineSettings, SelectRow, SwitchRow } from './EngineSettings'
import { wakeChoices } from './words'

const STARTS = [
  { value: 'ask', label: 'Ask first' },
  { value: 'new', label: 'Start a new session' },
  { value: 'here', label: 'Stay in the same session' },
]

/** The sessions that an agent starts by itself. */
export const Subsessions = () => (
  <EngineSettings what="the settings of subsessions" old={<Note>Nexus can&apos;t load these settings right now. If it stays this way, update Nexus on this computer.</Note>}>
    {({ subsessions }) => <Fields now={subsessions} />}
  </EngineSettings>
)

function Fields({ now }: { now: Settings['subsessions'] }) {
  const signedIn = !!useSignedIn()
  const off = !now.on
  const places = [{ value: 'computer', label: 'This computer' }, ...(signedIn || now.runsOn === 'cloud' ? [{ value: 'cloud', label: 'Cloud' }] : []), { value: 'agent', label: 'Let the agent choose' }]
  return (
    <>
      <Section>
        <SwitchRow anchor="allow" label="Let agents start subsessions" hint="Agents in your sessions can start sessions of their own." on={now.on} change={(on) => ({ subsessions: { on } })} />
      </Section>
      <Section title="New subsessions">
        <SelectRow anchor="start" label="When an agent starts one" lock={off} value={now.firstStart} options={STARTS} change={(firstStart) => ({ subsessions: { firstStart } })} />
        <SelectRow anchor="location" label="Location" lock={off} value={now.runsOn} options={places} change={(runsOn) => ({ subsessions: { runsOn } })} />
        <SwitchRow anchor="other-agents" label="Use other agents" hint="Claude Code can start a Codex subsession, and the reverse." lock={off} on={now.otherAgents} change={(otherAgents) => ({ subsessions: { otherAgents } })} />
        <SwitchRow anchor="other-projects" label="Use other projects" hint="Only projects you opened and trust." lock={off} on={now.otherProjects} change={(otherProjects) => ({ subsessions: { otherProjects } })} />
      </Section>
      <Section title="Allowed agents" anchor="allowed-agents">
        {Object.entries(now.agents).map(([agent, on]) => (
          <SwitchRow
            key={agent}
            lead={
              <span className="flex w-7 shrink-0 justify-center">
                <AgentMark of={agent} size={18} />
              </span>
            }
            label={agentName(agent)}
            lock={off}
            on={on}
            change={(next) => ({ subsessions: { agents: { [agent]: next } } })}
          />
        ))}
      </Section>
      <More holds={['wake-ups']}>
        <SelectRow
          anchor="wake-ups"
          label="Wake-ups from finished commands"
          hint="How often finished commands can wake a session before you write again."
          value={String(now.commandWakes ?? 0)}
          options={wakeChoices(now.commandWakes ?? undefined)}
          change={(value) => ({ subsessions: { commandWakes: Number(value) } })}
        />
      </More>
    </>
  )
}
