import { Trash2 } from 'lucide-react'
import { confirm, Row, Section, Status } from '@/features/settings'
import { useOffered } from '@/models/engineSettings'
import { removeOwnAgent } from '@/models/ownAgentChanges'
import { OWN, useOwnAgents } from '@/models/ownAgents'
import { visible } from '@/lib/visible'
import { AgentMark, IconButton } from '@/ui'

/** The programs of this computer that the person approved as agents. An engine that has none of this shows nothing. */
export function OwnAgents() {
  const offered = useOffered('customAgents')
  const { data, error } = useOwnAgents()
  if (!offered || (!data && !error)) return null
  const agents = data?.agents ?? []
  const remove = (id: string, name: string) =>
    confirm({
      title: `Remove “${name}”?`,
      body: "Its running sessions stop, and you can't start new ones with it. You can still read its sessions. The program itself stays on this computer.",
      action: 'Remove',
      danger: true,
      run: () => removeOwnAgent(id),
    })
  return (
    <Section title="Your own agents" anchor="own-agents" foot={agents.length > 0 && 'Programs on this computer that you approved. Pick one next to the message box in a new session.'}>
      {agents.map(({ id, name, command, problem }) => (
        <Row
          key={id}
          lead={<span className="flex w-7 shrink-0 justify-center"><AgentMark of={OWN} size={18} /></span>}
          label={name}
          hint={
            <>
              <span className="selectable font-hint break-all">{visible(command)}</span>
              {problem && <span className="block text-warning">{problem}</span>}
            </>
          }
        >
          {problem && <Status tone="waiting">Can&apos;t start</Status>}
          <IconButton icon={Trash2} label={`Remove ${name}`} onClick={() => remove(id, name)} />
        </Row>
      ))}
      {agents.length === 0 && <Row label={error ? "Couldn't load your own agents" : 'None yet'} hint={error ? error.message : 'Ask an agent in a session to add a program that speaks ACP. You check it before it can run.'} />}
    </Section>
  )
}
