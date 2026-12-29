import { type ReactNode, useMemo } from 'react'
import { useLive, useSessionRow } from '@/models/sessions'
import { AgentTile, Skeleton } from '@/ui'
import { asksFor } from '../asked'
import { forPerson } from '../prompts'
import { Asked } from './Asked'
import { OnPage } from './Card'
import { Prompts } from './PromptCard'

/**
 * What a session asks, to answer outside of it. The same cards as over its message box. `about` stands under the
 * question: which session it is from. `otherwise`: this app has nothing to show for it, or the answer is only in the
 * session.
 */
export function Answer({ session, about, otherwise }: { session: string; about: ReactNode; otherwise: ReactNode }) {
  const agent = useSessionRow(session)?.agent
  const ready = useLive(session, (s) => s.loaded && !s.kept && s.phase.kind !== 'catchingUp')
  const prompts = useLive(session, (s) => s.prompts)
  const requests = useLive(session, (s) => s.requests)
  const page = useMemo(() => ({ about }), [about])
  const asks = prompts.some(forPerson)
  const wants = requests?.some(asksFor)
  if (!asks && !wants)
    return ready ? (
      otherwise
    ) : (
      <div className="flex items-start gap-3" aria-busy>
        <AgentTile of={agent} />
        <div className="min-w-0 flex-1">
          <Skeleton width="60%" className="my-1.5" />
          {about}
        </div>
      </div>
    )
  return (
    <OnPage value={page}>
      <div className="flex min-h-0 flex-1 flex-col [&>[data-prompts]]:flex-1">{asks ? <Prompts session={session} /> : <Asked session={session} />}</div>
    </OnPage>
  )
}
