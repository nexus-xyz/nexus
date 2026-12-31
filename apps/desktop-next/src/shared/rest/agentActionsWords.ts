import type { ActionRequest, Asker, Grants, StateAction } from './agentActions'

// How the action relay reads to a person: the names of the actions, a request that waits, and what the organization
// keeps out of reach.

export const ACTION_LABELS: Record<StateAction, string> = {
  'session.archive': 'Archive',
  'session.restore': 'Restore',
  'session.pin': 'Pin',
  'session.rename': 'Rename',
  'session.snooze': 'Snooze',
  'session.stop': 'Stop',
  'session.mark_read': 'Mark read',
  'project.archive': 'Archive project',
  'project.restore': 'Restore project',
  'project.pin': 'Pin project',
}

/** The verb, what it acts on, and what comes after the count. */
const VERBS: Record<string, [verb: string, thing: 'session' | 'project' | '', after?: string]> = {
  'session.archive': ['archive', 'session'],
  'session.restore': ['restore', 'session'],
  'session.pin': ['pin', 'session'],
  'session.rename': ['rename', 'session'],
  'session.snooze': ['snooze', 'session'],
  'session.stop': ['stop', 'session'],
  'session.mark_read': ['mark', 'session', 'as read'],
  'session.open': ['open', 'session'],
  'project.archive': ['archive', 'project'],
  'project.restore': ['restore', 'project'],
  'project.pin': ['pin', 'project'],
  'project.fold': ['fold', 'project'],
  'settings.open': ['open Settings', ''],
}

const count = (n: number, thing: string) => (n === 1 ? `a ${thing}` : `${n} ${thing}s`)

/** "Triage bot wants to archive 7 sessions". */
export function requestWords({ action, targets, actor }: Pick<ActionRequest, 'action' | 'targets' | 'actor'>): string {
  const who = actor.name || (actor.kind === 'bot_run' ? 'A bot' : actor.kind === 'cloud_session' ? 'A cloud session' : 'An agent')
  const verb = VERBS[action]
  if (!verb) return `${who} wants to run ${action || 'an action'}`
  const [does, thing, after] = verb
  return [`${who} wants to ${does}`, thing && count(targets.length, thing), after].filter(Boolean).join(' ')
}

/** What became of a request once nobody has to answer it. Undefined: it still waits. */
export function outcomeWords({ status, reason, message }: Pick<ActionRequest, 'status' | 'reason' | 'message'>): { text: string; tone: 'good' | 'waiting' | 'bad' } | undefined {
  if (status === 'done') return { text: 'Done', tone: 'good' }
  if (status === 'queued') return { text: 'Sent to your computer. It runs when the app is open there.', tone: 'waiting' }
  if (status === 'refused') {
    if (reason === 'denied') return { text: 'Denied', tone: 'bad' }
    if (reason === 'expired') return { text: 'Expired', tone: 'bad' }
    return { text: message ? `Refused: ${message}` : 'Refused', tone: 'bad' }
  }
  if (status === 'unknown') return { text: message || 'This request is in a state this app does not know.', tone: 'bad' }
  return undefined
}

export interface Limits {
  /** The state actions the organization does not allow. */
  state: ReadonlySet<StateAction>
  window: boolean
  team: boolean
}

/** What the organization keeps out of reach for one asker: what its ceiling leaves out, or what the person allowed and
 *  does not have. */
export function limitsOf(grants: Grants, asker: Asker): Limits {
  const own = grants[asker]
  const effective = grants.effective[asker]
  const org = grants.organization?.[asker]
  const lowered = (ownHas: boolean, effectiveHas: boolean, orgHas: boolean | undefined) => (org ? !orgHas : false) || (ownHas && !effectiveHas)
  return {
    state: new Set((Object.keys(ACTION_LABELS) as StateAction[]).filter((action) => lowered(own.state.includes(action), effective.state.includes(action), org?.state.includes(action)))),
    window: lowered(own.window, effective.window, org?.window),
    team: lowered(own.scope === 'team', effective.scope === 'team', org?.scope === 'team'),
  }
}

/** Whether a notification's approval is a request of the action relay. Other approvals keep their own way. */
export const isActionRequest = (approvalId: string | undefined) => !!approvalId?.startsWith('act_')
