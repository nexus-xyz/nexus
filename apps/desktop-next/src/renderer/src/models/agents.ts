import type { AgentChange, AgentStatus, SignInMode, SignInStep } from '@shared/nexus-kit/protocol/types'
import type { Watch } from '@shared/nexus-kit/protocol/client'
import { core } from '@/services/core'
import { call, platform } from '@/services/platform'
import { ask } from './change'
import { failed } from './notices'
import { onScopeReset, scopedStore } from './scope'

// The coding agents of this computer as its engine tells of them: their plan accounts, and what is left of each.
// To read an agent the engine starts it, and does that again every few minutes while somebody watches. So the app
// watches only while a picker needs it and a little longer, and shows what it knew last until news come.

/** Undefined: the engine did not say, or it is older than the `agents` feature. */
export const useAgents = scopedStore<{ agents?: readonly AgentStatus[] }>(() => ({}))

const LINGER = 2 * 60_000
let watch: Watch | undefined
let timer: ReturnType<typeof setTimeout> | undefined
let listens = false

function begin() {
  const client = core('local')
  if (watch || !timer || !client.hello()?.features?.includes('agents')) return
  watch = client.watchAgents({}, (item) => {
    if (item.kind === 'push') {
      useAgents.setState({ agents: item.push.agents })
      openPage()
    }
    if (item.kind === 'ended') watch = undefined
  })
}
function end() {
  clearTimeout(timer)
  watch?.end()
  timer = watch = undefined
}
onScopeReset(end)

/** False: the engine here is older than that, and never tells of its agents. */
export const tellsOfAgents = () => core('local').hello()?.features?.includes('agents') !== false

/** Something shows the accounts now, or is about to. */
export function lookAtAgents() {
  if (!platform().has.localEngine) return
  clearTimeout(timer)
  timer = setTimeout(end, LINGER)
  if (!listens) core('local').statusChanges(({ kind }) => kind === 'up' && begin())
  listens = true
  begin()
}

/** Looks for the agent again now, such as after the person installed it. `useAgents` says what was found. */
export const checkAgent = (agent: string) => ask('local', 'checkAgents', { agent }).catch(failed("Couldn't check it"))
export const changeAgent = (agent: string, change: AgentChange) => ask('local', 'changeAgent', { agent, change })

/** The last pick of the account that new sessions start on, until the engine kept it. */
let picking: Promise<unknown> | undefined

/** The engine here takes the account of one start with that start. An older one would ignore it, and another account would pay. */
export const namesAccounts = () => core('local').hello()?.features?.includes('planAccount') === true

/** New sessions of `agent` start on `account`. Open sessions keep theirs. */
export function startOn(agent: string, account: string) {
  const { agents } = useAgents.getState()
  const starts = agents?.map((one) => (one.agent === agent ? { ...one, accounts: one.accounts?.map((each) => ({ ...each, starts: each.id === account })) } : one))
  useAgents.setState({ agents: starts })
  const saved = (picking = changeAgent(agent, { kind: 'startOn', account }))
  saved.catch((error: unknown) => {
    // The list shows again what the engine has.
    if (useAgents.getState().agents === starts) useAgents.setState({ agents })
    failed("Couldn't change the account of new sessions")(error)
  })
}

/** Before a session starts: a refused pick starts nothing, or another account would pay. */
export async function accountPicked() {
  const now = picking
  try {
    await now
  } finally {
    if (picking === now) picking = undefined
  }
}

export const openSignIn = (url: string) => void call('app.openExternal', { url }).catch(failed("Couldn't open the browser"))
/** The sign-in that this window began, until its page is open. */
let toOpen: string | undefined
function openPage() {
  const signIn = useAgents.getState().agents?.find((one) => one.signIn?.id === toOpen)?.signIn
  if (!signIn?.link) return
  toOpen = undefined
  // Where it can, the agent opened the page itself.
  if (!signIn.opened) openSignIn(signIn.link)
}
export interface SignInAs {
  /** One of its accounts. Undefined: its own sign-in. */
  account?: string
  /** Beside the accounts it has. */
  new?: boolean
  /** Undefined: what the engine finds best. */
  mode?: SignInMode
  /** The page is open already: only its code is a new one. */
  renews?: boolean
}
/** Starts the agent's own sign-in, in the person's browser. `useAgents` says how it goes. Answers whether it runs. */
export async function signInAgent(agent: string, { renews, ...how }: SignInAs = {}): Promise<boolean> {
  try {
    const { signIn } = await ask('local', 'signInAgent', { agent, ...how })
    if (!renews) toOpen = signIn
    openPage()
    return true
  } catch (error) {
    failed("Couldn't start the sign-in")(error)
    return false
  }
}
export const continueSignIn = (signIn: string, step: SignInStep) => ask('local', 'continueAgentSignIn', { signIn, step }).catch(failed("Couldn't continue the sign-in"))
