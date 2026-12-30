import type { StartRequest } from '@shared/contract/local'

// What an agent asks before it starts a session. The core protocol only counts them, so the list
// and the answer go over version 1 of the service's protocol, as the desktop app's card does.

type Call = <T>(call: string, args: Record<string, unknown>) => Promise<T>

interface Thread {
  id: string
  startChoices?: (Omit<StartRequest, 'agent'> & { agent?: string })[]
}

export async function startRequests(call: Call, session: string): Promise<StartRequest[]> {
  const threads = await call<Thread[]>('wb_threads', {})
  return (threads.find(({ id }) => id === session)?.startChoices ?? []).map((one) => ({
    id: one.id,
    title: one.title,
    prompt: one.prompt,
    agent: one.agent ?? 'claude',
    model: one.model ?? null,
    workspace: one.workspace,
    location: one.location,
    review: one.review,
    canRemember: one.canRemember === true,
  }))
}

export async function answerStart(call: Call, session: string, request: string, choice: 'new' | 'here' | 'dismiss', remember: boolean): Promise<void> {
  const of = { threadId: session, requestId: request }
  if (choice === 'dismiss') await call('wb_session_start_dismiss', of)
  else await call('wb_session_start_answer', { ...of, choice, remember })
}
