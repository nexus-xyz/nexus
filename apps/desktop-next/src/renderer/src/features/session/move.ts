import { useEffect } from 'react'
import { type Next, nextAccounts } from '@/features/model-picker'
import { lookAtAgents, useAgents } from '@/models/agents'
import { configureSession, sendMessage, useNamed, useServerOf, useSessionRow } from '@/models/sessions'
import { now } from '@/services/core'

// An open session goes on with another plan account of its agent, only when the person asks. The engine starts the agent
// again on that account before the next message. The conversation, the files and the model stay.

/** Where a session goes on whose plan is used up. Empty: nowhere, or its agent cannot move one. */
export function useNextAccounts(session: string, asked: boolean): Next[] {
  const row = useSessionRow(session)
  const looks = useServerOf(session) === 'local' && asked && !!row?.details?.provider?.startsWith('subscription')
  const agents = useAgents((s) => (looks ? s.agents : undefined))
  useEffect(() => {
    if (looks) lookAtAgents()
  }, [looks])
  return row && looks ? nextAccounts(agents?.find(({ agent }) => agent === row.agent), row.details?.account ?? '', row.model, now()) : []
}

/** The email of its account ('' unknown) when the session waits there at a limit: the switch near a limit is off, or its
 *  start named the account. Undefined: it moves by itself, or nobody says. */
export function useWaitsOn(session: string): string | undefined {
  const row = useSessionRow(session)
  const local = useServerOf(session) === 'local' && !!row?.details?.provider?.startsWith('subscription')
  const named = useNamed(session)
  return useAgents(({ agents }) => {
    const status = local ? agents?.find(({ agent }) => agent === row!.agent) : undefined
    return status && (status.switchesAccounts === false || named) ? (status.accounts?.find(({ id }) => id === (row!.details!.account ?? ''))?.email ?? '') : undefined
  })
}

/** Moves it, and sends `message` there. Refused: nothing was sent, and the session is as it was. */
export async function moveTo(session: string, { id }: Pick<Next, 'id'>, message: string) {
  if (await configureSession(session, { account: id })) sendMessage(session, message)
}
