import { Suspense, useMemo } from 'react'
import type { Write } from '@shared/nexus-agent/cards'
import { part } from '@/models/registry'
import { useLive, useSessionRow } from '@/models/sessions'
import { forPerson, isPlan, isSecret, isSignIn, writeIn } from '../prompts'
import { isQuestion } from '../questions'
import { useOverComposer } from '../inRow'
import type { CardProps } from './Card'
import type { Requests as RequestsView } from './Permission'

// Fetched ahead when the app is idle: few sessions ask in their first second.
const Requests = part<Parameters<typeof RequestsView>[0]>(() => import('./Permission').then((m) => m.Requests))
const Questions = part<CardProps>(() => import('./Questions').then((m) => m.Questions))
const WriteCard = part<CardProps & { write: Write }>(() => import('./WriteCard').then((m) => m.WriteCard))
const Plan = part<CardProps>(() => import('./PlanCard').then((m) => m.PlanCard))
const Secret = part<CardProps>(() => import('./Secret').then((m) => m.Secret))
const SignIn = part<CardProps>(() => import('./SignIn').then((m) => m.SignIn))

/**
 * What the agent asks, over the composer. A question, a plan or a secret comes first, one at a time; then what it wants
 * to do. A card goes away when the server says that it was answered.
 */
export function Prompts({ session }: { session: string }) {
  const all = useLive(session, (s) => s.prompts)
  const agent = useSessionRow(session)?.agent
  const mine = useOverComposer(useMemo(() => all.filter(forPerson), [all]))
  const first = mine.find((one) => isQuestion(one) || isPlan(one) || isSecret(one) || isSignIn(one) || writeIn(one) !== undefined)
  if (mine.length === 0) return null
  const props = first && { session, prompt: first, more: mine.length - 1, agent }
  return (
    <div data-prompts className="flex min-h-0 flex-col">
      <Suspense>
        {!props ? <Requests session={session} prompts={mine} agent={agent} /> : writeIn(props.prompt) ? <WriteCard key={props.prompt.requestId} {...props} write={writeIn(props.prompt)!} /> : isSignIn(props.prompt) ? <SignIn key={props.prompt.requestId} {...props} /> : isSecret(props.prompt) ? <Secret key={props.prompt.requestId} {...props} /> : isPlan(props.prompt) ? <Plan key={props.prompt.requestId} {...props} /> : <Questions key={props.prompt.requestId} {...props} />}
      </Suspense>
    </div>
  )
}
