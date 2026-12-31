import { useQuery } from '@tanstack/react-query'
import type { PlanApproval } from '@shared/contract'
import type { SessionLogin } from '@shared/rest/sessionLogin'
import { loginsOf } from '@/features/model-picker'
import { CONFIRM_DEVICE, SESSION_STOPPED } from '@shared/planLogins'
import { lookAtPlans, useKept } from '@/models/cloudPlans'
import { failed } from '@/models/notices'
import { scopedStore } from '@/models/scope'
import { markStopped, useSessionRow } from '@/models/sessions'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'

const keyOf = (session: string) => ['session-login', session]

/** The plan login that a cloud session runs on. Undefined: none that the server keeps, or not known. */
export function useSessionLogin(session: string): SessionLogin | undefined {
  const row = useSessionRow(session)
  // A server from before plan logins names no maker.
  const known = useKept(({ view }) => !!view && Object.keys(view.offers).length > 0)
  const enabled = known && row?.where.kind === 'cloud' && row.kind !== 'chat' && !row.archived && row.details?.provider !== 'nexus' && ['claude', 'codex'].includes(row.agent ?? '')
  return useQuery({ queryKey: keyOf(session), queryFn: () => call('sessionLogin.read', { session }), enabled, retry: false, staleTime: 60_000 }).data ?? undefined
}

/**
 * Whether the person can sign the agent of a cloud session in: only the session's own person can, so Gateway tells
 * nobody else about its login. No session says whose it is. Undefined: not known yet.
 */
export function useSignsIn(session: string, enabled = true): boolean | undefined {
  return useQuery({
    queryKey: ['session-signs-in', session],
    queryFn: () => call('sessionLogin.read', { session }).then(
      () => true,
      // Only a refusal says that it is someone else's. Out of reach, the button says itself what went wrong.
      (error: { status?: number }) => error.status !== 403 && error.status !== 404,
    ),
    enabled,
    staleTime: 60_000,
  }).data
}

const nameOf = ({ email, plan }: PlanApproval) => email ?? `${plan} plan`

/** The sessions whose login changed because of a limit, with what they go on with. A later limit asks again. */
const useSwitched = scopedStore<Record<string, { limit: string; name: string } | undefined>>(() => ({}))

/** What a cloud session can do at its limit: the person's other logins, or the one it changed to. No server says what is left of a login. */
export function useLimitLogins(session: string, limit: string | undefined) {
  const agent = useSessionRow(session)?.agent
  const login = useSessionLogin(session)
  const approvals = useKept(({ view }) => view?.approvals)
  const switched = useSwitched((all) => all[session])
  if (limit === undefined || !login?.canChange) return { others: [] }
  if (switched?.limit === limit) return { others: [], switched: switched.name }
  const others = loginsOf(approvals ?? [], agent, login).filter(({ id }) => id !== login.id)
  return { others: others.map((one) => ({ id: one.id, name: nameOf(one) })) }
}
export async function switchAtLimit(session: string, agent: string, { id, name }: { id: string; name: string }, limit: string) {
  if (await changeLogin(session, agent, id)) useSwitched.setState({ [session]: { limit, name } })
}

/** Takes another login for it. Answers whether it did. */
export async function changeLogin(session: string, agent: string, login: string): Promise<boolean> {
  try {
    queryClient.setQueryData(keyOf(session), await call('sessionLogin.change', { session, agent, login }))
    return true
  } catch (error) {
    failed("Couldn't switch the account")(error)
    const { code } = error as { code?: string }
    if (code === CONFIRM_DEVICE) lookAtPlans(true)
    if (code === SESSION_STOPPED) markStopped([session])
    void queryClient.invalidateQueries({ queryKey: keyOf(session) })
    return false
  }
}
