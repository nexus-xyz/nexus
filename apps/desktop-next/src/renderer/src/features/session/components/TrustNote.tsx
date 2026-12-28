import { useState } from 'react'
import { Shield } from 'lucide-react'
import { useSessionRow } from '@/models/sessions'
import { Button, Icon, Popover, PopoverContent, PopoverTrigger } from '@/ui'
import { useFolderTrust } from './FolderTrust'
import { TrustQuestion } from './TrustQuestion'
import { notify } from '@/models/notices'

// The line a session gets when its project's own agent settings stay off. The engine writes it, in words for the
// desktop's sidebar; the app says it in its own, with what can be done from here.

/** "Claude settings" or "OpenCode config", and what they would turn on. */
const SAID = /^This project's own (Claude|OpenCode) (settings|config) (?:are|is) off(?: \(([^)]*)\))?/

export function TrustNote({ session, text }: { session: string; text: string }) {
  const row = useSessionRow(session)
  const [, agent = 'Claude', what = 'settings', turnsOn] = SAID.exec(text) ?? []
  const local = row?.where.kind === 'local'
  return (
    <p className="selectable flex flex-wrap items-center gap-x-2 gap-y-1 py-0.5 text-xs text-muted-foreground">
      <Icon icon={Shield} size={13} className="text-icon" />
      {/* A cloud machine takes no answer: nothing on the web or the desktop can trust a project there. */}
      <span>
        {local ? `This project's ${agent} ${what} ${what === 'config' ? 'is' : 'are'} off` : `Cloud sessions don't use this project's ${agent} ${what}`}
        {turnsOn && ` (${turnsOn})`}. {agent} uses yours.
      </span>
      {local && row.project && <Ask project={row.project} agent={row.agent ?? ''} />}
    </p>
  )
}

/** The same question as over the message box, and the same rules: this press only opens it. */
function Ask({ project, agent }: { project: string; agent: string }) {
  const { name, turnsOn, error, answer } = useFolderTrust(project, agent, (words) => notify(words))
  const [open, setOpen] = useState(false)
  if (!turnsOn) return null
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button size="sm" variant="ghost">
          Trust project
        </Button>
      </PopoverTrigger>
      <PopoverContent side="top" className="w-80">
        <TrustQuestion key={turnsOn} name={name} turnsOn={turnsOn} error={error} onAnswer={answer} />
      </PopoverContent>
    </Popover>
  )
}
