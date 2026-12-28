import type { Terminal } from '@shared/nexus-kit/protocol/types'
import { failed } from '@/models/notices'
import { declineCommand, editCommand, runCommand, useEdits } from '@/models/workbench/commands'
import { Button, Textarea } from '@/ui'

/** The command of a request: its whole text, or the box the person edits it in. */
export function RequestText({ command }: { command: Terminal }) {
  const edit = useEdits((s) => s[command.id])
  if (edit === undefined)
    return <pre className="selectable max-h-40 overflow-auto rounded-md bg-well px-2 py-1.5 font-mono text-xs break-all whitespace-pre-wrap">{command.command}</pre>
  return (
    <Textarea
      autoFocus
      aria-label="Command to run"
      rows={4}
      value={edit}
      onChange={(e) => editCommand(command.id, e.target.value)}
      onKeyDown={(e) => {
        if (e.key !== 'Escape') return
        // Gives up the edit, and does not reach the key that stops the agent.
        e.preventDefault()
        e.stopPropagation()
        editCommand(command.id, undefined)
      }}
      className="font-mono text-xs"
    />
  )
}

export const run = (session: string, command: Terminal) => void runCommand(session, command).catch(failed("The command didn't run"))

/** Decline, Edit and Run. "Edit" only where the whole text shows. */
export function RequestActions({ session, command, open, runLabel = 'Run' }: { session: string; command: Terminal; open: boolean; runLabel?: string }) {
  const edit = useEdits((s) => s[command.id])
  return (
    <div className="flex shrink-0 gap-1.5">
      <Button size="sm" variant="ghost" onClick={() => void declineCommand(session, command).catch(failed("Couldn't decline"))}>
        Decline
      </Button>
      {open && command.command && (
        <Button size="sm" variant="ghost" onClick={() => editCommand(command.id, edit === undefined ? command.command! : undefined)}>
          {edit === undefined ? 'Edit' : 'Cancel edit'}
        </Button>
      )}
      <Button
        size="sm"
        variant="primary"
        disabled={edit !== undefined && !edit.trim()}
        // A held key answers one request, and no more.
        onKeyDown={(e) => e.repeat && e.preventDefault()}
        onClick={() => run(session, command)}
      >
        {runLabel}
      </Button>
    </div>
  )
}
