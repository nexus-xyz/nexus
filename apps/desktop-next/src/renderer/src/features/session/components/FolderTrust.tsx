import { useQueryClient } from '@tanstack/react-query'
import { Shield, ShieldCheck, X } from 'lucide-react'
import { useState } from 'react'
import { agentName } from '@/lib/format'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Icon, IconButton, Pill, Popover, PopoverContent, PopoverTrigger } from '@/ui'
import { TrustQuestion } from './TrustQuestion'
import { useTurnsOn } from './turnsOn'

/** What a yes to this folder would turn on, while nobody has answered. */
export function useFolderTrust(project: string, agent: string, told: (words: string) => void) {
  const client = useQueryClient()
  const [error, setError] = useState<string>()
  const name = agentName(agent).replace(/ Code$/, '')
  const answer = (trusted: boolean) => {
    setError(undefined)
    call('local.trustFolder', { project, trusted }).then(
      () => {
        told(trusted ? `Trusted. ${name} will use this project's settings from your next message.` : "Project settings stay off. You can change this from the project's menu in the sidebar.")
        void client.invalidateQueries({ queryKey: ['folder', project] })
      },
      (failed: Error) => setError(failed.message),
    )
  }
  const turnsOn = useTurnsOn(project, agent)
  return { name, turnsOn, error, answer }
}

/**
 * Asks once whether a folder's own agent settings may load. They can run commands, so nothing but a fresh press on
 * "Trust project" says yes, and there is no shortcut for it: until then the folder's settings stay off. This is the card
 * of New session, before anything runs; a session asks over its message box.
 */
export function FolderQuestion({ project, agent }: { project: string; agent: string }) {
  const [said, setSaid] = useState<string>()
  const { name, turnsOn, error, answer } = useFolderTrust(project, agent, setSaid)
  if (said)
    return (
      <p role="status" className="animate-arrive flex items-center gap-2 px-1 text-sm text-muted-foreground">
        <Icon icon={said.startsWith('Trusted') ? ShieldCheck : Shield} size={14} />
        {said}
      </p>
    )
  if (!turnsOn) return null
  return <TrustQuestion key={`${project}:${turnsOn}`} name={name} turnsOn={turnsOn} error={error} onAnswer={answer} className="animate-arrive rounded-lg bg-card p-3 ring-1 ring-ring-panel" />
}

/** A session's line or shield, and the question in it. `trustSlots.tsx` says when there is one. */
export function Ask({ project, agent, aside, onAside }: { project: string; agent: string; aside: boolean; onAside(): void }) {
  const { name, turnsOn, error, answer } = useFolderTrust(project, agent, (words) => notify(words))
  const [open, setOpen] = useState(false)
  if (!turnsOn) return null
  const question = (
    <PopoverContent align="end" side={aside ? 'bottom' : 'top'} className="w-80">
      <TrustQuestion key={turnsOn} name={name} turnsOn={turnsOn} error={error} onAnswer={answer} />
    </PopoverContent>
  )
  if (aside)
    return (
      <div className="animate-fade">
        <Popover open={open} onOpenChange={setOpen}>
          <PopoverTrigger asChild>
            <IconButton icon={Shield} label="Trust this folder?" />
          </PopoverTrigger>
          {question}
        </Popover>
      </div>
    )
  return (
    <Pill>
      <Icon icon={Shield} size={14} className="shrink-0 text-icon" />
      <span className="min-w-0 truncate">Project settings are off</span>
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger asChild>
          <Button size="sm" variant="ghost">
            Trust this folder?
          </Button>
        </PopoverTrigger>
        {question}
      </Popover>
      <IconButton icon={X} label="Not now" onClick={onAside} />
    </Pill>
  )
}
