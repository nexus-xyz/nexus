import { keepPreviousData, useQuery } from '@tanstack/react-query'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { Gauge, type Paying } from '@/features/gauge'
import { ModelPicker } from '@/features/model-picker'
import { configureSession, useIsSideChat, useKeeps, useServerOf, useSessionRow } from '@/models/sessions'
import { letNexusGoOn, useNexusGoesOn } from '@/models/nexusGoesOn'
import { useOwnKey } from '@/models/ownKey'
import { openOverlay } from '@/models/overlay'
import { projectOrNone } from '@/models/sessions/place'
import { core } from '@/services/core'
import { agentName } from '@/lib/format'
import { changeLogin, useSessionLogin } from '../login'
import { canSwitch, lastHandoff } from '../handoff'
import { inSession } from '@/models/change'

/** A start like this one can be asked about: in its project, or with none on a cloud machine. */
const startsAnew = (row: SessionRow | undefined) => !!row && (!!row.project || (row.where.kind === 'cloud' && row.kind !== 'chat'))
/** What the project offers this session: the same lists as at a start. */
export function useChoices(session: string) {
  const row = useSessionRow(session)
  const server = useServerOf(session)
  return useQuery({
    queryKey: ['session-choices', server, row?.project, row?.agent, row?.model],
    enabled: !!server && startsAnew(row),
    staleTime: 30_000,
    // The list stays while the next model's efforts are read.
    placeholderData: keepPreviousData,
    queryFn: async () => (await core(server!).call('resolveSessionStart', { project: projectOrNone(row!.project), text: '', // A start names no machine of the cloud: it gets a new one.
        where: row!.where.kind === 'cloud' ? { kind: 'cloud' } : row!.where, agent: row!.agent, model: row!.model })).choices,
  })
}

/** Who pays for the answers, as the agent's process says. */
export function usePayer(session: string) {
  const row = useSessionRow(session)
  return useQuery({
    // The agent starts again on another account with the message after a move.
    queryKey: ['session-connection', session, row?.agent, row?.details?.account, row?.busy],
    placeholderData: keepPreviousData,
    retry: false,
    queryFn: async () => (await inSession(session, 'getSessionConnection', {})).connection as { via?: string; account?: { email?: string; plan?: string } },
  }).data
}

/** What the gauge tells of a session. Undefined until the session is known. */
export function usePaid(session: string): Paying | undefined {
  const row = useSessionRow(session)
  const server = useServerOf(session)
  const payer = usePayer(session)
  if (!row) return undefined
  const { agent, details, limited } = row
  const provider = details?.provider
  return {
    agent,
    here: server === 'local',
    model: row.model,
    session: {
      // The row says it before the agent's process does.
      via: payer?.via ? (payer.via === 'subscription' ? 'subscription' : 'gateway') : provider?.startsWith('subscription') ? 'subscription' : provider === 'nexus' ? 'gateway' : undefined,
      account: details?.account ?? '',
      email: payer?.account?.email,
      context: details?.contextTokens && details.contextWindow ? { used: details.contextTokens, of: details.contextWindow } : undefined,
      limited: limited ?? undefined,
      onCredits: !!details?.planCreditsUntil,
    },
  }
}

export function SessionPickers({ session }: { session: string }) {
  const row = useSessionRow(session)
  const side = useIsSideChat(session)
  const server = useServerOf(session)
  const choices = useChoices(session).data
  const paid = usePaid(session)
  const login = useSessionLogin(session)
  const keeps = useKeeps(session)
  const ownKey = useOwnKey(session)
  const nexus = useNexusGoesOn(session)
  if (!row) return null
  const { agent, model, effort, mode, fast, details } = row
  const provider = details?.provider
  const set = (change: Parameters<typeof configureSession>[1]) => void configureSession(session, change)
  const switchTo = (to: string, { via = lastHandoff().via, ...rest }: { via?: string; model?: string; account?: string }) => (lastHandoff().skip ? set({ agent: to, expectedAgent: agent, via, ...rest }) : openOverlay('handoff', { session, to, via, ...rest }))
  /** Nexus's own agent for a session that waits for its plan, and the plan's agent again. */
  const takes = (to: string) => !side && ((to === 'nexus' && nexus.can) || to === nexus.back)
  const refuses = (to: string) => (takes(to) ? undefined : side || !canSwitch(agent, to) ? `You can't change the agent of a session. Start a new session to use ${agentName(to)}.` : undefined)
  /** In the cloud the account is the server's, and the rest the session's. */
  const setOnLogin = async ({ account, ...rest }: { account?: string; model?: string }) => {
    if (account !== login!.id && !(await changeLogin(session, agent ?? '', account!))) return
    if (rest.model && rest.model !== model) set(rest)
  }
  /** The person's plan, or the key of their organization for as long as that plan is used up. */
  const setPayer = (pays: 'gateway' | 'subscription', { model, account }: { model?: string; account?: string }) => set({ ...(model && { model }), ...(pays === 'gateway' ? { via: 'nexus' } : { via: 'subscription', account }) })
  const onKey = provider === 'nexus'
  return (
    <>
      <ModelPicker
        main={!side}
        agent={agent}
        model={model}
        effort={effort}
        mode={mode}
        fast={fast}
        choices={choices && (side ? { ...choices, agent: [], mode: [] } : choices)}
        refuses={refuses}
        at={server && startsAnew(row) ? { server, project: row.project ?? '', where: row.where } : undefined}
        session
        moving={(account) => `This session switches to this account ${login ? 'the next time its agent starts' : row.background ? 'once its background tasks end' : row.busy ? 'after this turn' : 'with your next message'}. ${keeps(account)}`}
        login={login}
        provider={provider}
        account={details?.account ?? ''}
        creditsUntil={details?.planCreditsUntil ?? nexus.until}
        nexusSays={!side && nexus.can ? 'Nexus goes on now, on credits until your plan resets.' : undefined}
        ownKey={ownKey && { ...ownKey, says: row.limited ? 'This session goes on with it now.' : 'It pays for this session from your next message.' }}
        // Nexus credits or a plan: that changes only with the agent, or for a while with the organization's own key.
        onPick={({ agent: to, payer: pays, provider: _, ...change }) => (to && takes(to) ? void (to === nexus.back ? set({ via: 'subscription' }) : letNexusGoOn(session, change.model)) : ownKey && !to && pays && (pays === 'gateway') !== onKey ? setPayer(pays, change) : to ? switchTo(to, { via: pays && (pays === 'subscription' ? 'subscription' : 'nexus'), model: change.model, account: change.account }) : login && change.account !== undefined ? void setOnLogin(change) : set(change))}
      />
      {paid && <Gauge {...paid} />}
    </>
  )
}
