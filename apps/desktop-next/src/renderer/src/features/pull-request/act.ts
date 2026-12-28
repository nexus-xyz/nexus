import { CallError } from '@shared/nexus-kit/protocol/client'
import type { PullRequestChange } from '@shared/nexus-kit/protocol/types'
import { inSession } from '@/models/change'
import { type Ran, runInTerminal } from '@/models/workbench/run'
import { newKey } from '@/services/core'
import { HOW } from './core'
import { type MergeAction, type Offer, threadCommand } from './details'
import { autoOffCommand, mergeCommand, type MergeMethod, type Pull } from './gh'
import { readPull } from './read'
import { settle } from './settle'
import { sourceOf } from './source'

// What the person does on a pull request. Each is one press of theirs: nothing here runs by itself, or for an agent.

/** The host may have done it all the same: it did not answer in time, or the server lost its answer. */
const unclear = (error: CallError) => !error.error || error.error.type === 'server_error' || error.error.nexus?.reason === 'timeout'

/** A call as a command that ran: a refusal is its end, and one with no clear end throws. */
async function ran(call: () => Promise<unknown>): Promise<Ran> {
  try {
    await call()
    return { code: 0, output: '' }
  } catch (error) {
    if (!(error instanceof CallError) || unclear(error)) throw error
    return { code: 1, output: error.message }
  }
}

/** Merges what the person saw: at another head the host refuses. */
export function merge(session: string, pull: Pull, offer: Offer, action: MergeAction, method: MergeMethod) {
  const { url, number } = pull
  const run = () =>
    sourceOf(session) === 'core'
      ? ran(() => inSession(session, 'mergePullRequest', { url, head: offer.head, how: HOW[action], method }))
      : runInTerminal(session, mergeCommand(String(number), method, offer.head, action === 'auto'), 60_000)
  return settle(run, () => readPull(session, String(number), url))
}

export function stopAutoMerge(session: string, pull: Pull) {
  const run = () => (sourceOf(session) === 'core' ? change(session, pull.url, { kind: 'stopAutomaticMerge' }) : runInTerminal(session, autoOffCommand(String(pull.number)), 60_000))
  return settle(run, () => readPull(session, String(pull.number), pull.url))
}

/** Words keep their key when no answer came, so that the same ones sent again are there once. The rest is as it is now. */
const change = (session: string, url: string, what: PullRequestChange) =>
  ran(() => inSession(session, 'changePullRequest', { url, change: what, ...('body' in what ? {} : { idempotencyKey: newKey() }) }))

const done = ({ code, output }: Ran) => {
  if (code !== 0) throw new Error(output || 'GitHub rejected this. Try again.')
}

export async function changeThread(session: string, url: string, thread: string, what: 'reply' | 'resolve' | 'reopen', body: string) {
  if (sourceOf(session) === 'core') return done(await change(session, url, what === 'reply' ? { kind: what, thread, body } : { kind: what, thread }))
  done(await runInTerminal(session, threadCommand(url, thread, what, body)))
}

export const comment = async (session: string, url: string, body: string) => done(await change(session, url, { kind: 'comment', body }))
