import { useEffect, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Sparkles } from 'lucide-react'
import type { ThreadAgent, ThreadSession as Session, ThreadTarget } from '@shared/threadPlans'
import { ByCode, MachinePlan } from '@/features/plans'
import { Button, Icon, Spinner } from '@/ui'
import { followAnswers, useAnswerErrors } from '../answers'
import { askNexus, destination, setDraft, useAsked, useDrafts } from '../send'
import { checkPlan } from '../threadWork'
import { asksNexus } from '../text'

/** Only shown to the starter, for a pending request. Viewing a thread cannot initiate sign-in. */
function Login({ root, id, agent, requested }: { root: string; id: string; agent: ThreadAgent; requested: boolean }) {
  const [started, start] = useState(requested)
  const plan = useQuery({
    queryKey: ['thread-plan', root, id, agent],
    queryFn: () => checkPlan(root, id, agent),
    staleTime: 0, gcTime: 0,
    refetchInterval: ({ state }) => state.data && !state.data.connected && !state.data.ended && (started || requested) ? 3000 : false,
  })
  if (plan.isPending || plan.data?.connected) return null
  if (plan.isError || !plan.data || plan.data.ended)
    return <div role="alert" className="flex items-center gap-2 text-sm text-muted-foreground">
      {plan.data?.ended ? 'This request ended.' : "Couldn't verify your plan."}
      <Button size="sm" variant="ghost" onClick={() => void plan.refetch()}>Check again</Button>
    </div>
  if (!started && !requested) return <Button size="sm" onClick={() => start(true)}>Finish signing in</Button>
  if (agent === 'claude') return <MachinePlan session={id} />
  const machine = plan.data.machine
  return machine ? <ByCode key={machine} machine={machine} agent={agent} plan="ChatGPT" /> : <span role="status">Connecting to ChatGPT…</span>
}

/** The prompt stays in the message box until the person sends it. Readers see the answer in the log. */
export function ThreadSession({ channel, root, session, target, retryLookup }: {
  channel: string
  root: string
  session: Session | null | undefined
  target: ThreadTarget | null | undefined
  retryLookup?: () => void
}) {
  const asked = useAsked((all) => all[root])
  const error = useAnswerErrors((all) => all[root])
  const drafting = useDrafts((all) => asksNexus(all[destination(channel, root)] ?? ''))
  useEffect(() => {
    if (target && session) followAnswers(session)
  }, [target, session])
  if (!target || (session && !session.id && !asked)) return null
  const start = () => {
    const at = destination(channel, root)
    const draft = useDrafts.getState()[at] ?? ''
    if (!asksNexus(draft)) setDraft(at, `@nexus ${draft}`)
    requestAnimationFrame(() => {
      const box = document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Reply"]')
      box?.focus()
      box?.setSelectionRange(box.value.length, box.value.length)
    })
  }
  return (
    <div className="flex max-h-[50%] shrink-0 flex-col gap-1 overflow-y-auto px-4 pb-1.5 text-sm">
      {session?.id && session.pending && <Login key={session.id} root={root} id={session.id} agent={target.agent} requested={asked?.connected === session.id && asked.intent.agent === target.agent} />}
      {asked?.busy ? <div role="status" className="flex items-center gap-2 text-muted-foreground"><Spinner size={14} />Asking Nexus…</div> : asked?.refused ? (
        <div role="alert" className="flex items-center gap-2 text-xs text-destructive">
          <span className="min-w-0 flex-1">{asked.refused}</span>
          {asked.retry && <Button size="sm" onClick={() => void askNexus(root, asked.message, asked.intent)}>Try again</Button>}
        </div>
      ) : retryLookup && !drafting ? (
        <div role="alert" className="flex items-center gap-2 text-xs text-destructive">
          <span className="min-w-0 flex-1">Couldn’t check this thread for Nexus replies.</span>
          <Button size="sm" variant="ghost" onClick={retryLookup}>Try again</Button>
        </div>
      ) : error && session ? (
        <div role="alert" className="flex items-center gap-2 text-xs text-destructive">
          <span className="min-w-0 flex-1">{error}</span>
          <Button size="sm" onClick={() => followAnswers(session, true)}>Retry answer</Button>
        </div>
      ) : !drafting && !session?.pending && session !== undefined && (
        <Button size="sm" variant="ghost" className="self-start text-muted-foreground" onClick={start}>
          <Icon icon={Sparkles} size={14} />{session ? 'Reply to Nexus' : 'Ask Nexus in thread'}
        </Button>
      )}
    </div>
  )
}
