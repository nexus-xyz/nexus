import type { ErrorObject, ConfigureSessionArgs, QueueChange, RelatedStart, FinishSessionAnswer, SessionRow, SessionFinish, UpdateSessionArgs } from '@shared/nexus-kit/protocol/types'
import { CallError } from '@shared/nexus-kit/protocol/client/errors'
import { core } from '@/services/core'
import { dropAbout } from '../kept'
import { saidOlder, sayNoSideChat } from '../older'
import { failed, notify } from '../notices'
import { scopedStore } from '../scope'
import { unwait } from './cloudStarts'
import { forgetSession, knownSession, readProjects, takeBeside, takeRow } from './lists'
import { lastSeen, liveNow, settleLive } from './live'
import { hasTurn } from './over'
import { followSent, post, seeMustWait, type SentUp } from './outbox'
import { picks } from './ranOn'
import { goOn, heldByPerson, isNoted, saysHolder, stop } from './stopHold'
import { isStopping, setStopping } from './stopping'
import { dropWaited } from './waited'
import { ask, inSession } from '../change'
import { unanswered } from '@/services/unanswered'

// What the person can do to a session. The row and the transcript change by what the server sends back.

const sentUp = (files: readonly SentUp[] | undefined) => (files?.length ? { files, attachments: files.map(({ uploaded }) => uploaded.id) } : {})

/** Sends a message. The transcript shows it at once, and it stays on this device until the session has it (./outbox.ts). */
export const sendMessage = (session: string, text: string, files?: readonly SentUp[], now?: boolean) => void trySend(session, text, files, now)
/** Whether a turn runs. While only the kept part is there, the session's row says it. */
const works = (session: string) => liveNow(session)?.turn !== undefined || (!!liveNow(session)?.kept && hasTurn(knownSession(session)?.row))
/** As `sendMessage`. Answers how it went. */
export const trySend = (session: string, text: string, files?: readonly SentUp[], now?: boolean) =>
  post(session, text, { ...sentUp(files), now, queues: !now && (works(session) || knownSession(session)?.row.state === 'starting'), after: lastSeen(session) })
/** Asks the agent to go on with a turn that was cut. Nothing is sent when the engine went on with it by itself first. */
export const askToGoOn = (session: string, text: string) => post(session, text, { goesOn: true, after: lastSeen(session) })

/** As `sendMessage`, for what the engine may send by itself too, with the same `key`: the agent gets it once, whoever is first. */
export const sendOnce = (session: string, text: string, key: string) => void post(session, text, { key, queues: works(session), after: lastSeen(session) })

/**
 * The first message to a session that this window has just made, such as a side chat's question. It is not open yet, and
 * an engine names no turn in the message's own event: without "after the start" the transcript would show the message
 * twice until the send is answered, which can be after the whole turn.
 */
export const sendFirst = (session: string, text: string) => void post(session, text, { after: 0 })

/** Goes back to before the message at `seq` and sends `text` instead of it. False: refused, and nothing changed. */
export const replaceMessage = async (session: string, seq: number, text: string, files?: readonly SentUp[]): Promise<boolean> =>
  (await post(session, text, { ...sentUp(files), rewind: seq, after: lastSeen(session) })) !== 'refused'

/** Answers whether an older machine refused it: the words of the command then stay with the person. */
export const compactSession = (session: string, instructions?: string) =>
  inSession(session, 'compactSession', { instructions }).then(
    () => false,
    (error: unknown) => (failed("Couldn't summarize the conversation")(error), saidOlder(error)),
  )

/** Changes the model, effort, mode or agent of an open session. Answers whether it did. */
export async function configureSession(session: string, change: Omit<ConfigureSessionArgs, 'session' | 'idempotencyKey'>): Promise<boolean> {
  const known = knownSession(session)
  if (!known) return false
  // Another account or agent: who pays from now on is what the person picked.
  const picked = change.account != null || change.agent != null ? picks(session, change) : undefined
  try {
    const { row } = await ask(known.server, 'configureSession', { session, ...change })
    picked?.(true)
    takeRow(known.server, row)
    return true
  } catch (error) {
    picked?.(false)
    failed("Couldn't change the session")(error)
    return false
  }
}

export function stopTurn(session: string): Promise<void> {
  settleLive(session)
  // A second press while a cloud machine is still told to stop sends nothing.
  if (isStopping(session) && knownSession(session)?.server !== 'local') return Promise.resolve()
  setStopping(session)
  return stop(session)
}

/** Restarts the session's agent. What waits stays. */
export const restartAgent = (session: string) => stop(session, true)

/** "Hold back" and "Release" on a waiting message: the person's own hold, which going on leaves. */
export const holdQueued = (session: string, message: string, held: boolean) => {
  heldByPerson(session, message, held && !saysHolder(session))
  void changeQueued(session, message, { kind: 'hold', held })
}

/** Changes a queued message. Answers whether it did. `quiet`: no notice when it did not, as the message may be sent by now. */
export const changeQueued = (session: string, message: string, change: QueueChange, quiet = false): Promise<boolean> => {
  // Sent now, it is not theirs to hold any more, also while the answer is on its way.
  const own = change.kind === 'sendNow' && isNoted(session, message)
  if (own) heldByPerson(session, message, false)
  return inSession(session, 'changeQueuedMessage', { message, change }).then(
    () => (change.kind === 'sendNow' && (goOn(session, message), seeMustWait(session, message), void followSent(session, message)), change.kind === 'cancel' && (unwait(session, message), dropWaited(session, message)), true),
    (error: unknown) => (own && heldByPerson(session, message, true), quiet || failed("Couldn't change the queue")(error), false),
  )
}

/** Renames, pins, settles, snoozes or archives. Answers whether it did. */
export async function updateSession(session: string, change: Omit<UpdateSessionArgs, 'session' | 'idempotencyKey'>) {
  const known = knownSession(session)
  if (!known) return false
  try {
    const { row } = await ask(known.server, 'updateSession', { session, ...change })
    // Archived where Nexus keeps it, it comes back in the list under another id. This one is gone.
    if (!(change.archived && keptByNexus(row))) takeRow(known.server, row)
    return true
  } catch (error) {
    failed("Couldn't change the session")(error)
    return false
  }
}

/** Nexus's service deletes its own sessions only where it keeps them, and says so with the row (src/shared/nexus-agent). */
export const canDelete = (row: SessionRow | undefined) => !!row && (row.agent !== 'nexus' || keptByNexus(row))
/** Where Nexus keeps its sessions, it can't bring an archived one back. */
export const canRestore = (row: SessionRow | undefined) => !!row && !keptByNexus(row)
const keptByNexus = (row: SessionRow) => row.agent === 'nexus' && (row as { canDelete?: boolean }).canDelete === true

/** Archives, and says so with Undo. */
export async function archiveSessions(sessions: readonly string[]) {
  const known = sessions.flatMap((id) => knownSession(id) ?? [])
  const done = await Promise.all(known.map(async ({ row }) => ((await updateSession(row.id, { archived: true })) ? row : undefined)))
  const gone = done.filter((row) => row !== undefined)
  if (gone.length === 0) return
  const title = gone.length === 1 ? `Archived “${gone[0]!.title}”` : `Archived ${gone.length} sessions`
  const back = gone.filter(canRestore)
  notify(title, back.length ? { action: { label: 'Undo', run: () => back.forEach((row) => void updateSession(row.id, { archived: false })) } } : {})
}

/**
 * Its worktree counts as gone, as one of the installed app does (src/host/carry). Then there is nothing to ask about, and
 * an engine that is not told to discard would still delete the branch, which can be that app's.
 */
export const isFolderGone = (session: string) => !!knownSession(session)?.row.details?.worktree?.removed

/** It works in a folder of the installed app, which stays (src/host/carry). */
export const isBorrowed = (row: SessionRow | undefined) => !!row?.details?.worktree?.borrowed

/** Why the server asked before a delete (`uncommitted`, `unpushed`, `unchecked`). An engine or an older server does not say. */
export type Asked = 'uncommitted' | 'unpushed' | 'unchecked' | 'asked'
const askedFor = (reason: unknown): Asked => (reason === 'uncommitted' || reason === 'unpushed' || reason === 'unchecked' ? reason : 'asked')

/** Deletes one session. `asked`: the server found work, or could not look, and only `discard` may lose it. */
export async function deleteSession(session: string, discard?: boolean): Promise<'deleted' | 'failed' | { asked: Asked }> {
  try {
    const { left } = await inSession(session, 'deleteSession', { ...((discard || isFolderGone(session)) && { discardUncommitted: true }) })
    dropAbout(session)
    if (left) notify("Some files couldn't be deleted", { description: left, stays: true })
    return 'deleted'
  } catch (error) {
    const { code, error: why } = error as { code?: string; error?: ErrorObject }
    if (code === 'confirmation_required') return { asked: askedFor(why?.nexus?.reason) }
    failed("Couldn't delete the session")(error)
    return 'failed'
  }
}

/** The project the person just added: the sidebar shows where it is. */
export const useJustAdded = scopedStore<{ project?: string }>(() => ({}))

/** Adds a folder of this computer as a project. `picked`: the person chose it in a folder picker. */
export async function addProject(folder: string): Promise<string | undefined> {
  try {
    const { project } = await ask('local', 'addProject', { folder, picked: true })
    useJustAdded.setState({ project: project.id })
    await readProjects()
    return project.id
  } catch (error) {
    failed("Couldn't add the folder")(error)
    return undefined
  }
}

/**
 * Goes back to before the message at `seq`. `files`: the turn end whose files come back with it, both or neither.
 * `unsure`: no answer came, so the conversation may be cut.
 */
export async function rewindSession(session: string, seq: number, files?: number): Promise<'done' | 'refused' | 'unsure'> {
  try {
    if (files === undefined) await inSession(session, 'rewindSession', { to: seq })
    else await inSession(session, 'rewindSessionWithFiles', { to: seq, after: files })
    return 'done'
  } catch (error) {
    // The refusal can name files that are left changed, and where their words are now: it stays until it is read.
    const left = error instanceof CallError && Array.isArray(error.error?.nexus?.left)
    if (left) notify("Couldn't rewind", { tone: 'error', stays: true, description: (error as CallError).message })
    else failed("Couldn't rewind")(error)
    return unanswered(error) ? 'unsure' : 'refused'
  }
}

/** A new session that goes on from the end of a turn, or from a side chat. Answers its id. */
export async function startFrom(session: string, start: RelatedStart): Promise<string | undefined> {
  const known = knownSession(session)
  if (!known) return
  try {
    const { row } = await ask(known.server, 'startFromSession', { session, start })
    if (start.kind === 'sideChat') takeBeside(known.server, session, row)
    else takeRow(known.server, row)
    return row.id
  } catch (error) {
    if (start.kind === 'sideChat' && saidOlder(error)) sayNoSideChat()
    else failed("Couldn't start from this session")(error)
    return undefined
  }
}

/** Reads a side chat that another window, or an earlier run, started. */
export async function readBeside(parent: string, id: string): Promise<void> {
  const server = knownSession(parent)?.server
  if (!server || knownSession(id)) return
  const answer = await core(server).call('getSession', { session: id }).catch(() => undefined)
  if (answer) takeBeside(server, parent, answer.row)
}

/** Sends the result back, closes or otherwise ends a related session. */
export async function finishSession(session: string, how: SessionFinish): Promise<FinishSessionAnswer | undefined> {
  const server = knownSession(session)?.server
  if (!server) return
  try {
    const answer = await ask(server, 'finishSession', { session, how })
    // Only a side chat goes away here. A subsession's row says what became of it.
    if (how === 'close') forgetSession(session)
    return answer
  } catch (error) {
    const title = session && knownSession(session)?.row.title
    const what = how === 'sendBack' ? "Couldn't send the result back" : how === 'merge' || how === 'keep' ? `Couldn't merge “${title}”` : how === 'discard' ? `Couldn't discard “${title}”` : "Couldn't close it"
    failed(what)(error)
  }
}

/** Stops the setup script of a new worktree. The session goes on without it. */
export async function stopSetup(session: string): Promise<void> {
  const server = knownSession(session)?.server
  if (server) await ask(server, 'stopSessionSetup', { session }).then(() => {}, failed("Couldn't stop the setup script"))
}
