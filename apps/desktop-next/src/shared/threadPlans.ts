import { bool, obj, str, strings } from './rest/read'

export type ThreadAgent = 'codex' | 'claude'
export interface ThreadTarget {
  agent: ThreadAgent
  modelControls: boolean
}
export interface ThreadChoice {
  model: string | null
  effort: string | null
}
export interface ThreadSession {
  root: string
  /** Only the starter has a receipt. Answers themselves are ordinary board replies. */
  id: string | null
  choice?: ThreadChoice
  cards: string[]
  working: string[]
  pending: boolean
}
export type TurnAnswer = { session: ThreadSession } | { refused: string; retry: boolean }
export type Delivery = { session: ThreadSession; status: 'ready' | 'waiting' | 'more' | 'disabled' }
export type RequestTurn = { message: string; root: string; agent: ThreadAgent; choice?: ThreadChoice; configured?: boolean }
export type PlanState = { machine: string | null; connected: boolean; ended: boolean }
export type Receipt = { id: string; root: string; agent: ThreadAgent }

export function threadTarget(value: unknown): ThreadTarget | null {
  const { enabled, agent, payer, modelControls } = obj(value)
  if (enabled !== true || payer !== 'plan' || (agent !== 'codex' && agent !== 'claude')) return null
  return { agent, modelControls: bool(modelControls) }
}

export function threadSession(value: unknown, root: string): ThreadSession {
  const data = obj(value)
  if (!root || data.root !== root) throw new Error("Couldn't verify the thread.")
  const choice = obj(data.choice)
  const working = strings(data.working)
  return {
    root, id: str(data.id) || null, working, pending: bool(data.pending),
    cards: [...new Set([str(data.card), ...strings(data.cards)].filter(Boolean))],
    ...(!!data.choice && { choice: { model: str(choice.model) || null, effort: str(choice.effort) || null } }),
  }
}

/** A receipt from Channels must match the signed-in person's own Gateway before sign-in or configuration. */
export function verifiedPlan(value: unknown, { id, root, agent }: Receipt) {
  const data = obj(value)
  const by = obj(data.startedBy)
  return !!root && /^cs_[0-9a-f]{40}$/.test(id) && data.id === id && data.location === 'cloud'
    && data.payer === 'plan' && data.agent === agent && by.kind === 'room' && by.id === root
}

export function turnBody({ message, agent, choice, configured }: RequestTurn) {
  return { message, agent, payer: 'plan', ...(choice && { choice: { model: choice.model, effort: choice.effort }, configured: configured === true }) }
}
