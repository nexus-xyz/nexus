import { showHidden } from '@shared/links'
import type { AskedAction, AskedStart, SessionRequest } from '@shared/nexus-kit/protocol/types'
import { modeWords as mode, payWords as pays } from '@/lib/agentWords'
import { agentName } from '@/lib/format'

// What a request of the agent says, field by field, for its card. Every field of the request gets a line: one that a
// newer server added shows under its own name, so nothing that a yes starts stays out of sight.

/** A request this app can show and answer. */
export const asksFor = (request: SessionRequest) => (request.kind === 'startSession' && !!request.start) || (request.kind === 'runAction' && !!request.action) || request.kind === 'customAgent'

const PLACES: Record<string, string> = { computer: 'This computer', cloud: 'A cloud machine', agent: 'Where the request says' }

/** Lines in order. A field that `said` names is shown by it; an undefined line is left out, and the rest show raw. */
export function lines(value: object, said: Record<string, [label: string, shown: unknown]>): Record<string, unknown> {
  const shown = Object.values(said).filter(([, one]) => one !== undefined && one !== null)
  const rest = Object.entries(value).filter(([key, one]) => !(key in said) && one !== undefined && one !== null)
  return Object.fromEntries([...shown, ...rest])
}

export function askedStart(start: AskedStart): Record<string, unknown> {
  return lines(start, {
    title: ['Title', start.title],
    agent: ['Agent', agentName(start.agent)],
    model: ['Model', start.model ?? 'Default model'],
    mode: ['Permissions', mode(start.mode)],
    provider: ['Billed to', start.provider ? pays(start.provider, start.agent) : undefined],
    project: ['Project', start.project],
    crossProject: ['Different project', start.crossProject ? "Yes, not this session's project" : undefined],
    place: ['Runs on', PLACES[start.place ?? 'computer'] ?? start.place],
    cloud: ['Cloud', undefined],
    canRemember: ['Remember', undefined],
    review: ['Reviews', start.review ? `Pull request #${start.review}` : undefined],
    // Last: it can be long, and the facts above it are short.
    prompt: ['Task', start.prompt],
  })
}

/** Only a short question shown in full in the heading can be left out of the scrollable request. */
export const shortQuestion = (text: string) => showHidden(text).length <= 40 && !/[\r\n\t]|\s{2}/.test(text)

export const askedAction = (action: AskedAction): Record<string, unknown> => lines(action, { action: ['Action', action.action], question: ['Question', shortQuestion(action.question) ? undefined : action.question], detail: ['What it does', action.detail], schedule: ['Schedule', undefined] })
