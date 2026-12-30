import { useState } from 'react'
import { ArrowDownToLine } from 'lucide-react'
import { inSession } from '@/models/change'
import { failed, notify } from '@/models/notices'
import { useIsOlder } from '@/models/older'
import { type Row, useLive } from '@/models/sessions'
import { offers } from '@/models/workbench/server'
import { Button, Icon } from '@/ui'

const NO = "The agent didn't move it to the background."

/** Whether the agent can go on without waiting for this command. */
export const canLeave = (session: string, row: Row | undefined): row is Extract<Row, { kind: 'tool' }> =>
  row?.kind === 'tool' && row.state === 'running' && row.name === 'Bash' && row.input.run_in_background !== true && offers(session, 'agentWork')

/** The command `call` runs on as a background task, and the agent stops waiting for it. */
export function ToBackground({ session, call }: { session: string; call: string }) {
  const [moving, setMoving] = useState(false)
  const older = useIsOlder(session, 'changeTask')
  // A command that ran when this part was kept may have ended since.
  const then = useLive(session, (s) => !!s.kept)
  const move = () => {
    setMoving(true)
    void inSession(session, 'changeTask', { change: { kind: 'background', toolCall: call } })
      .then((answer) => answer.backgrounded === false && notify(NO), failed(NO))
      .finally(() => setMoving(false))
  }
  if (older || then) return null
  return (
    <Button size="sm" variant="ghost" className="@max-[480px]:px-1.5!" aria-label="Move to background" disabled={moving} title="Keep it running as a background task, without waiting for it." onClick={move}>
      {/* On a narrow page the command keeps the room. */}
      <span className="@max-[480px]:hidden">Move to background</span>
      <span className="hidden @max-[480px]:contents">
        <Icon icon={ArrowDownToLine} size={14} />
      </span>
    </Button>
  )
}
