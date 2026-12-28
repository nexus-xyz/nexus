import { useState } from 'react'
import { Copy } from 'lucide-react'
import { checkAgent, useAgents } from '@/models/agents'
import { failed, notify } from '@/models/notices'
import { AgentMark, Button } from '@/ui'

const copy = (command: string) => void navigator.clipboard.writeText(command).then(() => notify('Copied. Paste it in a terminal.', { description: command }), failed("Couldn't copy the command"))

/** Gets an agent that is not on this computer: its maker's command, for the person's own terminal. Nexus installs nothing. */
export const InstallStep = ({ name, command }: { name: string; command: string }) => (
  <Button size="sm" icon={Copy} title={command} aria-label={`Copy the install command for ${name}`} onClick={() => copy(command)}>
    Copy command
  </Button>
)

/** The same with the command in sight, where an agent was picked that is not here. It is gone once the agent is found. */
export function Install({ agent, name, command }: { agent: string; name: string; command: string }) {
  const checking = useAgents((s) => !!s.agents?.find((one) => one.agent === agent)?.checking)
  const [tries, setTries] = useState({ running: false, done: false })
  const check = async () => {
    setTries({ running: true, done: false })
    await checkAgent(agent)
    setTries({ running: false, done: true })
  }
  const busy = tries.running || checking
  return (
    <div className="m-auto flex w-full max-w-72 flex-col items-center gap-3 px-3 text-center text-sm">
      <AgentMark of={agent} size={24} />
      <p role="status" className="text-pretty text-muted-foreground">
        {tries.done && !busy ? `${name} still isn't on this computer. When the command is done, check again.` : `${name} isn't installed on this computer. Paste this in a terminal, then check again.`}
      </p>
      <code className="selectable w-full rounded-control bg-muted px-2.5 py-1.5 text-left font-mono text-xs break-all text-foreground">{command}</code>
      <div className="flex gap-1.5">
        <InstallStep name={name} command={command} />
        <Button size="sm" loading={busy} onClick={() => void check()}>
          Check again
        </Button>
      </div>
    </div>
  )
}
