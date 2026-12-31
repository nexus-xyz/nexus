import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Shield, X } from 'lucide-react'
import { useEffect, useState } from 'react'
import { asksOf } from '@shared/view-models/attention'
import { agentName } from '@/lib/format'
import { kept } from '@/models/kept'
import { notify } from '@/models/notices'
import { loadPart, part } from '@/models/registry'
import { useSessionRow } from '@/models/sessions'
import { usePhone } from '@/models/settings'
import { call, platform } from '@/services/platform'
import { Button, Icon, IconButton, Pill, Pills, Popover, PopoverContent, PopoverTrigger } from '@/ui'

const Question = part(() => import('./TrustQuestion').then((m) => m.TrustQuestion))

/** What a yes to this folder would turn on, while nobody has answered. */
export function useFolderTrust(project: string, agent: string, told: (words: string) => void) {
  const client = useQueryClient()
  const local = platform().has.localEngine
  const folder = useQuery({ queryKey: ['folder', project], queryFn: () => call('local.folder', { project }), enabled: local, retry: false }).data
  const [error, setError] = useState<string>()
  const name = agentName(agent).replace(/ Code$/, '')
  const answer = (trusted: boolean) => {
    setError(undefined)
    call('local.trustFolder', { project, trusted }).then(
      () => {
        told(trusted ? `Trusted. ${name} will use this project's settings from your next message.` : "Project settings stay off. In the project's sidebar menu, choose Trust project.")
        void client.invalidateQueries({ queryKey: ['folder', project] })
      },
      (failed: Error) => setError(failed.message),
    )
  }
  const turnsOn = folder && folder.trusted === null ? folder.turnsOn[agent] : undefined
  return { name, turnsOn, error, answer }
}

/** The projects whose question the person put aside. Nothing was answered: the folder's settings stay off. */
const useAside = kept<true>('trust-aside')

/**
 * Asks whether a folder's own agent settings may load. They can run commands, so nothing but a fresh press on "Trust
 * project" says yes, and there is no shortcut for it: until then the folder's settings stay off. New session asks in one
 * slim line under its message box, before anything runs, and says what is off. Put aside, it asks no more there: the
 * shield in a session's bar and the project's menu still do.
 */
export function FolderQuestion({ project, agent }: { project: string; agent: string }) {
  const put = useAside((all) => !!all[project])
  if (put) return null
  return (
    <Pills>
      <Ask key={project} project={project} agent={agent} look="new" />
    </Pills>
  )
}

/**
 * A session in a folder of this computer asks in one slim line over the message box. Put aside, or answered later, it is
 * a small shield in the session's bar. A yes takes two presses: one to read the question, one to answer.
 */
export const TrustLine = ({ session }: { session: string }) => <Asked session={session} aside={false} />
export const TrustShield = ({ session }: { session: string }) => <Asked session={session} aside />

function Asked({ session, aside }: { session: string; aside: boolean }) {
  const row = useSessionRow(session)
  const put = useAside((all) => !!all[row?.project ?? ''])
  // The agent works in no folder any more.
  if (row?.details?.worktree?.removed) return null
  // One question at a time: what the agent waits on now comes first, and this one after it.
  if (row && asksOf(row) > 0) return null
  if (row?.where.kind !== 'local' || row.kind === 'chat' || !row.project || !row.agent || row.customAgent || put !== aside) return null
  return <Ask key={row.project} project={row.project} agent={row.agent} look={aside ? 'shield' : 'line'} />
}

function Ask({ project, agent, look }: { project: string; agent: string; look: 'new' | 'line' | 'shield' }) {
  const { name, turnsOn, error, answer } = useFolderTrust(project, agent, (words) => notify(words))
  const [open, setOpen] = useState(false)
  // One line there. The question that Review opens says what is off.
  const phone = usePhone()
  // It opens with the question in it, never empty: what it needs comes with the line, and a press before that waits.
  const asks = !!turnsOn
  useEffect(() => void (asks && loadPart(Question).catch(() => {})), [asks])
  const change = (next: boolean) => (next ? void loadPart(Question).catch(() => {}).then(() => setOpen(true)) : setOpen(false))
  if (!turnsOn) return null
  const question = (
    <PopoverContent align="end" side={look === 'line' ? 'top' : 'bottom'} className="w-80">
      <Question key={turnsOn} name={name} turnsOn={turnsOn} error={error} onAnswer={answer} />
    </PopoverContent>
  )
  if (look === 'shield')
    return (
      <div className="animate-fade">
        <Popover open={open} onOpenChange={change}>
          <PopoverTrigger asChild>
            <IconButton icon={Shield} label="Trust this folder?" />
          </PopoverTrigger>
          {question}
        </Popover>
      </div>
    )
  return (
    <Pill className="in-data-art:bg-cover/85">
      <Icon icon={Shield} size={14} className="shrink-0 text-icon" />
      <span className="min-w-0 wrap-anywhere phone:min-w-24">{look === 'new' && !phone ? `Off in this project: ${turnsOn}` : 'Project settings are off'}</span>
      <Popover open={open} onOpenChange={change}>
        <PopoverTrigger asChild>
          <Button size="sm" variant="ghost">
            {look === 'new' || phone ? 'Review' : 'Trust this folder?'}
          </Button>
        </PopoverTrigger>
        {question}
      </Popover>
      <IconButton icon={X} label="Not now" onClick={() => useAside.put(project, true)} />
    </Pill>
  )
}
