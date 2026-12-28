import { GitBranch, X } from 'lucide-react'
import { useRef, useState } from 'react'
import type { StartRequest } from '@shared/contract/local'
import { showHidden } from '@shared/links'
import { agentName } from '@/lib/format'
import { call } from '@/services/platform'
import { Button, Icon, IconButton, Switch } from '@/ui'
import { useAim } from '@/ui/aim'
import { useWhole } from './Card'

export function StartCard({ session, request, done }: { session: string; request: StartRequest; done(): void }) {
  const [remember, setRemember] = useState(false)
  const task = useRef<HTMLParagraphElement>(null)
  // A new session spends and runs, so it starts by the rules for allowing: all of its task was in view, and a fresh press.
  const whole = useWhole(task, request.prompt)
  const starting = useAim('new', whole)
  const staying = useAim('here')
  const [sending, setSending] = useState(false)
  const [error, setError] = useState<string>()
  const answer = (choice: 'new' | 'here' | 'dismiss') => {
    setSending(true)
    setError(undefined)
    call('local.answerStart', { session, request: request.id, choice, remember: choice !== 'dismiss' && remember }).then(done, (failed: Error) => {
      setSending(false)
      setError(failed.message)
    })
  }
  const where = request.location === 'cloud' ? 'A new cloud machine' : request.review ? `Review of pull request #${request.review} in ${request.workspace}` : `New worktree in ${request.workspace}`
  return (
    <section role="group" aria-label="Start this in its own session?" className="animate-arrive flex flex-col gap-2 rounded-lg bg-card p-3 text-sm ring-1 ring-ring-panel">
      <div className="flex items-start gap-2">
        <Icon icon={GitBranch} size={14} className="mt-0.5 text-waiting" />
        <div className="min-w-0 flex-1">
          <h2 className="font-medium text-foreground">Start this in its own session?</h2>
          <p className="break-words text-foreground">{showHidden(request.title)}</p>
          <p className="text-muted-foreground">{showHidden([agentName(request.agent), request.model, where].filter(Boolean).join(' · '))}</p>
        </div>
        <IconButton icon={X} label="Dismiss" size="sm" disabled={sending} onClick={() => answer('dismiss')} />
      </div>
      <p ref={task} tabIndex={0} role="region" aria-label="The full task" className="selectable max-h-48 overflow-y-auto rounded-sm bg-well px-3 py-2 break-words whitespace-pre-wrap text-muted-foreground outline-none focus-visible:ring-1 focus-visible:ring-focus">{showHidden(request.prompt)}</p>
      {error && (
        <p role="alert" className="text-destructive">
          {error}
        </p>
      )}
      <div className="flex flex-wrap items-center justify-end gap-2">
        {request.canRemember && (
          <label className="mr-auto flex items-center gap-2 text-muted-foreground">
            <Switch label="Don't ask again in this project" checked={remember} onCheckedChange={setRemember} />
            Don&apos;t ask again in this project
          </label>
        )}
        <Button disabled={sending} {...staying(() => answer('here'))}>
          Do it here
        </Button>
        {whole ? (
          <Button variant="primary" disabled={sending} {...starting(() => answer('new'))}>
            New session
          </Button>
        ) : (
          <Button
            onClick={() => {
              task.current?.scrollBy({ top: task.current.clientHeight - 24 })
              task.current?.focus({ preventScroll: true })
            }}
          >
            Show the rest
          </Button>
        )}
      </div>
    </section>
  )
}
