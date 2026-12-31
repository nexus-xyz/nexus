import { CallError } from '@shared/nexus-kit/protocol/client'
import { inSession } from '@/models/change'
import { notePulls } from '@/models/pullFacts'
import { runInTerminal } from '@/models/workbench/run'
import { type Details, detailsCommand, offerOf, parseDetails, type Talk } from './details'
import { parsePull, problem, type Pull, viewCommand } from './gh'
import { factOf } from './mark'
import { sourceOf } from './source'

/** The pull request as its host has it now. `url` names it to a cloud session's machine. */
export async function readPull(session: string, number: string, url?: string): Promise<Pull> {
  const pull = await readHost(session, number, url)
  // Each view shows the state of the newest read, whichever view asked.
  notePulls(session, { [pull.url]: factOf(pull, Date.now()) })
  return pull
}

async function readHost(session: string, number: string, url?: string): Promise<Pull> {
  if (sourceOf(session) === 'core') {
    // Without an address the machine takes the session's latest one: another than the page is about, and one press from a merge.
    if (!url) throw new Error(`No pull request found: this session has no #${number}.`)
    const [{ pullOf }, page] = await Promise.all([import('./core'), inSession(session, 'getPullRequest', { url })])
    return pullOf(page)
  }
  const { code, output } = await runInTerminal(session, viewCommand(number))
  if (code !== 0) throw new Error(output)
  return parsePull(output)
}

/** What `gh pr view` leaves out. The core protocol says it with the rest. */
export async function readDetails(session: string, url: string): Promise<Details> {
  const { code, output } = await runInTerminal(session, detailsCommand(url))
  if (code !== 0) throw new Error(output)
  return parseDetails(output)
}

export const talkOf = (pull: Pull, details?: Details): Talk | undefined =>
  pull.talk ?? (details && { offer: offerOf(pull, details), required: details.required, threads: details.threads })

/** Why it could not be read. The server's own words are for the person, those of `gh` are not. */
export function trouble(error: unknown): { title: string; detail: string } {
  if (error instanceof CallError) return { title: "Couldn't read the pull request", detail: error.message }
  return problem(error instanceof Error ? error.message : String(error))
}
