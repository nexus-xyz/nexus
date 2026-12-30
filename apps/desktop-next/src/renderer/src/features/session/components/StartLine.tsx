import { CloudStarts } from '@/features/cloud-machines'
import { readBack, readRun } from '@/features/home'
import { agentName, agentOf } from '@/lib/format'
import { OWN } from '@/models/ownAgents'
import { failed } from '@/models/notices'
import { type Begun, isStart, useServerOf, useSessionRow, useStart } from '@/models/sessions'
import { BeginLine } from '@/ui/BeginLine'
import { Button } from '@/ui'

/** Under the first message, until the agent's own line takes its place. */
export function StartLine({ session }: { session: string }) {
  const row = useSessionRow(session)
  const cloud = useServerOf(session) === 'cloud' && row?.kind !== 'chat'
  if (isStart(session)) return <Begins id={session} />
  if (cloud) return <CloudStarts session={session} />
  return <BeginLine tone="coming" text={wordsOf({ chat: row?.kind === 'chat', agent: row?.agent, name: row?.customAgent ? agentOf(row) : undefined })} />
}

const wordsOf = ({ chat, machine, agent, name }: Pick<Begun, 'chat' | 'machine' | 'agent'> & { name?: string }) => (chat ? 'Starting' : machine ? 'Starting a cloud machine' : `Starting ${name ?? (agent ? agentName(agent) : 'the agent')}`)
const LOAD = "Couldn't open this part of the app"
const stop = (id: string) => void import('@/features/cloud-machines/early').then((m) => m.stopEarly(id), failed(LOAD))

/** No server has named it yet. */
function Begins({ id }: { id: string }) {
  const one = useStart(id)
  if (!one) return null
  const edit = (main?: boolean) => (
    <Button size="sm" variant={main ? 'secondary' : 'ghost'} title="Your message goes back to New session." onClick={() => void readBack().then((m) => m.giveBack(id), failed(LOAD))}>
      Edit message
    </Button>
  )
  if (one.failed) {
    const { words, pays, choose } = one.failed
    return (
      <BeginLine tone={pays ? 'asks' : 'failed'} text={words}>
        {edit(choose)}
        <Button size="sm" variant={choose ? 'ghost' : 'secondary'} onClick={() => void readRun().then((m) => m.runAgain(id), failed(LOAD))}>
          {pays ? 'Start' : 'Try again'}
        </Button>
      </BeginLine>
    )
  }
  // One on this computer that has left is there in a moment. A chat has no machine to give back, and one of the person's own
  // agents says nothing of when it leaves.
  const stops = !one.chat && one.agent !== OWN && (one.server === 'cloud' || !one.sent)
  return (
    <BeginLine tone="coming" text={one.step ?? wordsOf({ ...one, name: one.agent === OWN ? one.look?.model : undefined })}>
      {stops && (
        <span className="animate-fade-late">
          <Button size="sm" variant="ghost" title="Your message goes back to New session." onClick={() => stop(id)}>
            Stop
          </Button>
        </span>
      )}
    </BeginLine>
  )
}
