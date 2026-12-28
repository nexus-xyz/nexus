import { type ReactNode, useState } from 'react'
import { showHidden } from '@shared/links'
import { keyCaps } from '@/models/keys'
import { configureSession, knownSession, useSessionRow } from '@/models/sessions'
import { createSession } from '@/models/sessions/create'
import { startWords } from '@/models/sessions/starting'
import { navigate } from '@/models/navigation'
import { agentName } from '@/lib/format'
import { Button, Keys } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { planOf } from '../prompts'
import { Card, type CardProps, Reason, useAnswer, useGuard } from './Card'
import { useChoices } from './SessionPickers'

/** The yeses of a plan: the mode that the agent goes on in. The first is the one a key gives. */
const GO = [
  ['default', 'Yes, manually approve edits', 'Asks before each change'],
  ['acceptEdits', 'Yes, auto-accept edits', 'Edits freely, asks for the rest'],
  ['auto', 'Yes, and auto-approve', 'Runs most actions on its own'],
] as const

/** A button's label over what it does, in a few words. */
function Choice({ label, does, children }: { label: string; does: string; children?: ReactNode }) {
  return (
    <span className="flex flex-col items-start py-1 leading-4" title={does}>
      <span className="flex items-center gap-1.5">
        {label}
        {children}
      </span>
      {/* A low window has no room for a second line: it is the title there. */}
      <span className="text-xs font-normal opacity-70 [@media(max-height:760px)]:hidden">{does}</span>
    </span>
  )
}

/** The agent's plan, to start on or to change. */
export function PlanCard({ session, prompt, more, agent }: CardProps) {
  const { sent, error, answer, run, sending } = useAnswer(session, prompt.requestId)
  const [plan] = useState(() => planOf(prompt))
  const row = useSessionRow(session)
  const modes = useChoices(session).data?.mode?.map(({ value }) => value) ?? []
  const { element, allowing, armed, aimed } = useGuard({ session, request: prompt.requestId, kind: 'plan', whole: true, allow: () => void go('default') })
  async function go(mode: string) {
    // The mode first: the agent must not go on in another one.
    if (mode !== row?.mode && mode !== 'default') {
      if (!(await configureSession(session, { mode }))) return
    }
    await answer('allow')
  }
  const elsewhere = () =>
    run(async () => {
      if (!row?.project) return 'This session has no project to start in.'
      try {
        const id = await createSession(knownSession(session)!.server, {
          project: row.project,
          text: `Implement this plan. It was made and approved in an earlier session.\n\n${plan.trim()}`,
          where: row.where.kind === 'cloud' ? { kind: 'cloud' } : row.where,
          agent: row.agent,
          model: row.model,
          effort: row.effort,
          mode: 'acceptEdits',
          provider: row.details?.provider,
          worktree: !!row.details?.worktree,
        })
        await answer('deny', { message: 'The plan went to a new session.' })
        navigate('session', { session: id })
      } catch (error) {
        return startWords(error instanceof Error ? error : new Error(String(error)), knownSession(session)?.server ?? 'cloud')
      }
    })
  return (
    <Card
      element={element}
      title={`${agentName(agent)} has a plan and wants to start on it`}
      agent={agent}
      error={error}
      more={more}
      footer={
        // Two groups that wrap as wholes: the yes a key gives is never left alone on a line.
        <>
          <div className="mr-auto -ml-3 flex flex-wrap">
            <Button variant="ghost" className="h-auto" disabled={sent} onClick={() => void answer('deny')}>
              No, keep planning
            </Button>
            <Button variant="ghost" className="h-auto" disabled={sent || !plan.trim() || !row?.project} onClick={(event) => (event.detail === 1 ? aimed() : armed()) && void elsewhere()}>
              <Choice label="Implement in a new session" does="This session keeps planning" />
            </Button>
          </div>
          <div className="ml-auto flex flex-wrap justify-end gap-2">
            {GO.slice(1).map(
              ([mode, label, does]) =>
                modes.includes(mode) && (
                  <Button key={mode} className="h-auto" disabled={sent} onClick={(event) => (event.detail === 1 ? aimed() : armed()) && void go(mode)}>
                    <Choice label={label} does={does} />
                  </Button>
                ),
            )}
            <Button variant="primary" className="h-auto" disabled={sent} {...allowing}>
              <Choice label={GO[0][1]} does={GO[0][2]}>
                <Keys quiet caps={keyCaps('Mod+Enter')} className="text-current! opacity-80" />
              </Choice>
            </Button>
          </div>
        </>
      }
    >
      <p className="-mt-2 text-xs text-muted-foreground">{sent ? sending : row?.limited ? 'Your plan is at its usage limit' : 'It changes nothing until you approve'}</p>
      <div tabIndex={0} role="region" aria-label="The plan" className="scroll-y min-h-24 rounded-control border border-border bg-well px-3.5 py-3 [@media(max-height:760px)]:min-h-10">
        {plan.trim() ? <Markdown text={showHidden(plan)} /> : <p className="text-sm text-muted-foreground">The agent sent an empty plan.</p>}
      </div>
      <Reason label="Send changes" always placeholder="Or say what to change in the plan" disabled={sent} armed={armed} onSend={(message) => void answer('deny', { message })} />
    </Card>
  )
}
