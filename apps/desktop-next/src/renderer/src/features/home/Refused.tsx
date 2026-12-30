import type { ReactNode } from 'react'
import { CircleAlert, Info } from 'lucide-react'
import type { Place } from '@shared/nexus-kit/protocol/types'
import { CallError } from '@shared/nexus-kit/protocol/client/errors'
import { SESSION_STOPPED } from '@shared/planLogins'
import { sendBox } from '@/features/composer'
import { openPicker } from '@/features/model-picker'
import { InstallStep } from '@/features/plans'
import { useAgents } from '@/models/agents'
import { navigate } from '@/models/navigation'
import { noRepository } from '@/models/sessions/starting'
import { platform } from '@/services/platform'
import { AgentMark, Button, Icon, LogoMarkSmall } from '@/ui'
import type { Intent } from './start'
import type { NotSeen } from './startWith'

interface Props {
  error: Error
  /** What the person reads. */
  words: string
  chosen: Intent
  onChoose(change: Intent): void
  onReset(): void
  onRetry(): void
  /** For a server that still takes no project without a repository: where one is added, and a start in no project. */
  onAddRepo?: () => void
  onNoProject?: () => void
  /** For a project of the cloud: its folder on this computer. */
  onHere?: ReactNode
}

/** Who pays for the start that waits. The button is the same as another send: it starts only on what this says. */
export function Waits({ start: { message, seen } }: { start: NotSeen }) {
  return (
    <div role="status" className="mt-2 flex flex-wrap items-center gap-2 rounded-lg bg-card py-2.5 pr-2.5 pl-3 text-sm ring-1 ring-ring-panel">
      {seen?.pay?.kind === 'plan' ? <AgentMark of={seen.agent ?? ''} size={16} /> : seen?.pay ? <LogoMarkSmall className="size-4 text-foreground" /> : <Icon icon={Info} className="text-muted-foreground" />}
      <span className="min-w-0 flex-1 basis-60 break-words text-foreground">{message}</span>
      <Button size="sm" onClick={() => void sendBox('home')}>
        Start
      </Button>
    </div>
  )
}

/** Why a session cannot start here, in the server's words, and what to do about it. */
export function Refused({ error, words, chosen, onChoose, onReset, onRetry, onAddRepo, onNoProject, onHere }: Props) {
  const param = error instanceof CallError ? error.error?.param : undefined
  // It was fine to start, and the person stopped it with all the others.
  const again = (error as { code?: string }).code === SESSION_STOPPED
  const missing = useAgents((s) => s.agents)?.find((one) => one.install.state === 'missing' && (chosen.agent ? one.agent === chosen.agent : words.includes(one.name)))
  const bare = noRepository(error)
  const away = chosen.where && chosen.where.kind !== 'local'
  const here: Place = { kind: 'local' }
  return (
    <div role="alert" className="mt-2 flex flex-wrap items-center gap-2 rounded-lg bg-card py-2.5 pr-2.5 pl-3 text-sm ring-1 ring-ring-panel">
      <Icon icon={CircleAlert} className="text-destructive" />
      <span className="min-w-0 flex-1 basis-60 break-words text-secondary">{words}</span>
      {again && (
        <Button size="sm" onClick={() => void sendBox('home')}>
          Start a new session
        </Button>
      )}
      {param === 'agent' && (
        <>
          {missing?.install.command && <InstallStep name={missing.name} command={missing.install.command} />}
          <Button size="sm" onClick={() => openPicker(true)}>
            Pick another agent
          </Button>
          <Button size="sm" onClick={() => navigate('settings', { section: 'agents' })}>
            Agents and plans
          </Button>
        </>
      )}
      {/* The person picks who pays: the one that was refused is dropped, and nothing starts by itself. */}
      {param === 'planAccount' && (
        <>
          <Button size="sm" onClick={() => (onChoose({ account: undefined, provider: undefined }), openPicker(true))}>
            Pick another account
          </Button>
          <Button size="sm" onClick={() => navigate('settings', { section: 'agents' })}>
            Agents and plans
          </Button>
        </>
      )}
      {param === 'model' && (
        <Button size="sm" onClick={() => openPicker(true)}>
          Pick another model
        </Button>
      )}
      {bare && onAddRepo && (
        <Button size="sm" onClick={onAddRepo}>
          Add a repository
        </Button>
      )}
      {bare && onNoProject && (
        <Button size="sm" onClick={onNoProject}>
          Start without a project
        </Button>
      )}
      {!again && onHere}
      {away && !onHere && !again && platform().has.localEngine && (
        <Button size="sm" onClick={() => onChoose({ where: here })}>
          Run on this computer
        </Button>
      )}
      {Object.keys(chosen).length > 0 && !again && param !== 'planAccount' && (
        <Button size="sm" onClick={onReset}>
          Reset to defaults
        </Button>
      )}
      {param !== 'planAccount' && !again && !bare && (
        <Button size="sm" onClick={onRetry}>
          Check again
        </Button>
      )}
    </div>
  )
}
