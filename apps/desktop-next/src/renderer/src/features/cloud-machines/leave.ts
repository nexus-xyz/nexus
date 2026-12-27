import { filesOf, moveFiles } from '@/features/composer'
import { chooseAs, keepLast, readBegin, readPayer } from '@/features/home'
import { modelName } from '@/lib/format'
import { addToDraft, moveDraft } from '@/models/drafts'
import { readPlansNow } from '@/models/cloudPlans'
import { flushKept } from '@/models/kept'
import { navigate, replaceRoute, useNavigation } from '@/models/navigation'
import { notify } from '@/models/notices'
import { samePerson } from '@/models/scope'
import { ask } from '@/models/change'
import { byHere, discardMessage, dropStart, leaves, sectionOf, sessionOf, startFiles, UNSURE, unsentOf, useLeaving, useLists, useWaited, windowThere } from '@/models/sessions'
import { type Again, againOf, joined, keepAgain, wordsOf } from '@/models/sessions/startAgain'
import type { Leaving } from '@/models/sessions/leavingStarts'
import { core } from '@/services/core'
import { unanswered } from '@/services/unanswered'

// Stop a cloud start, start it again on a new machine, or take its words back. A machine that is left behind costs money,
// so the session is deleted first, and only the server's yes counts: it answers after the machine is gone. Not in the
// first load.

/** Ends a start with its session and machine. `cancelSessionStart` leaves a session alone whose agent has begun by now:
 *  `session_started`. A server without the word deletes it instead, and refuses that only where work would be lost. */
const end = (session: string): Promise<unknown> =>
  core('cloud').hello()?.features?.includes('cancelStart') ? ask('cloud', 'cancelSessionStart', { session, idempotencyKey: `end:${session}` }) : ask('cloud', 'deleteSession', { session })
/** Why nothing was deleted, when the agent has begun. */
const BEGUN: Record<string, string | undefined> = {
  session_started: 'Nothing was deleted.',
  confirmation_required: 'Nothing was deleted, because the session may hold work that is saved nowhere else.',
}

/** Asked for in this window, with no answer yet. */
const asking = new Set<string>()

const onIt = (session: string) => sessionOf(useNavigation.getState().route) === session

/** Files of a message that did not go: the server has them for that session only. */
function tellLostFiles(session: string) {
  const names = [...(useWaited.getState()[session] ?? []).flatMap(({ files = [] }) => files), ...unsentOf(session).flatMap(([, { files = [] }]) => files.map(({ name }) => name))]
  if (names.length) notify('Attach these files again', { description: names.join(', '), stays: true })
}

function forget(session: string) {
  for (const [id] of unsentOf(session)) discardMessage(id)
  dropStart(session)
  useWaited.put(session, undefined)
  useLeaving.put(session, undefined)
}

/** Its words and files go to New session. The page follows when it still shows that session. `again`: it was started
 *  again and may run, so the same words are that start. */
function giveBack(session: string, again?: Again) {
  const all = againOf(session)
  const start = all?.start
  const there = onIt(session)
  addToDraft('home', all ? wordsOf(all) : joined(unsentOf(session).map(([, { text }]) => text)))
  moveDraft(session, 'home')
  moveFiles(startFiles(session), 'home')
  tellLostFiles(session)
  if (again) keepAgain(again)
  // The words are in their new place before they leave the old one, also on the disk.
  flushKept()
  forget(session)
  if (!start) return void (there && replaceRoute('home', {}))
  if (start.args.project) keepLast(start.args.project)
  chooseAs(start)
  if (there) replaceRoute('home', { project: start.args.project ?? undefined })
}

/** Deletes the session with its machine. True: the server says that both are gone. */
async function gone(session: string, to: 'stop' | 'again'): Promise<boolean> {
  leaves(session, to)
  // The words are on the disk before the server is told: with the session goes all that it knew of them.
  flushKept()
  asking.add(session)
  const same = samePerson()
  const problem = (words: string, unsure?: true) => useLeaving.put(session, { ...useLeaving.getState()[session]!, problem: { words, unsure } })
  try {
    // Never with `discardUncommitted`: work that is nowhere else is only the person's to give up, once they read what it is.
    await end(session)
    return same()
  } catch (error) {
    if (!same()) return false
    const { code } = error as { code?: string }
    if (code === 'session_not_found') return true
    if (code && BEGUN[code]) {
      useLeaving.put(session, undefined)
      notify('The agent has already started', { description: `${BEGUN[code]} The session goes on. To delete it all the same, use the menu next to its title.`, stays: true, ...(!onIt(session) && { action: { label: 'Open', run: () => navigate('session', { session }) } }) })
    } else if (unanswered(error)) problem(UNSURE, true)
    else problem(`${to === 'stop' ? "The start couldn't be stopped" : "The old machine couldn't be deleted"}. It is still there and may cost money. ${error instanceof Error ? error.message : String(error)}`)
    return false
  } finally {
    asking.delete(session)
    // It can be gone all the same, and only the answer was lost.
    if (useLeaving.getState()[session]?.problem?.unsure) void look()
  }
}

/** What went wrong is said on the session's page. A person who is elsewhere hears that there is something. */
function tellAway(session: string) {
  if (useLeaving.getState()[session]?.problem && !onIt(session)) notify("Nexus hasn't confirmed that a cloud machine is gone", { tone: 'error', description: 'It may still cost money. Your message is safe.', stays: true, action: { label: 'Open', run: () => navigate('session', { session }) } })
}

/** "Stop": the machine goes, and the words come back. */
export async function stopStart(session: string) {
  if (asking.has(session)) return
  if (!(await gone(session, 'stop'))) return tellAway(session)
  giveBack(session)
  notify('Start stopped', { description: 'Its cloud machine was deleted.' })
}

/** Files that the start named and that are not on this device any more. */
const lacksFiles = ({ of, start }: Again) => start.by === 'core' && (start.args.attachments?.length ?? 0) > filesOf(startFiles(of)).length
/** The files' ids on the server go with the start. None has one before the upload. */
const withFiles = (again: Again): Again =>
  again.start.by === 'plan' ? again : { ...again, start: { ...again.start, args: { ...again.start.args, attachments: filesOf(startFiles(again.of)).flatMap(({ uploaded }) => uploaded?.id ?? []) } } }

/** Why the plan it ran on cannot pay now. The account they picked, and never another one. */
async function planGone({ start }: Again): Promise<string | undefined> {
  if (start.by !== 'plan') return undefined
  try {
    const [{ payNow }] = await Promise.all([readPayer(), readPlansNow()])
    const pays = await payNow(start.args.agent, start.args.login)
    return pays.kind === 'plan' && pays.login === start.args.login ? undefined : 'The account it ran on is no longer connected. Connect it again in Settings, or press Edit message to pick another one.'
  } catch (error) {
    return unanswered(error) || !(error instanceof Error) ? "Nexus couldn't check the account it ran on. Try again in a moment." : error.message
  }
}

/** "Start again": the same start, with the same payer, files and messages. The old machine goes first. */
export async function startAgain(session: string) {
  if (asking.has(session)) return
  const before = againOf(session)
  if (!before) return
  if (lacksFiles(before)) return void notify("Couldn't start again", { tone: 'error', description: 'The files of your first message are no longer on this device. Press Edit message, attach them again, then send.' })
  // Before anything is deleted: a start that cannot be paid as before leaves all as it is.
  asking.add(session)
  const why = await planGone(before).finally(() => asking.delete(session))
  if (why) return void notify("Couldn't start again", { tone: 'error', description: why })
  const section = sectionOf(session)
  if (!(await gone(session, 'again'))) return
  // Until the end it is this one's to finish: `look` would give the files and words back from under the upload.
  asking.add(session)
  try {
    await startOver(session, section)
  } finally {
    asking.delete(session)
  }
}
/** Its page goes on as that of the new start (features/home/run.ts), with the words, the files and what was typed since. */
async function startOver(session: string, section: ReturnType<typeof sectionOf>) {
  const { begin } = await readBegin()
  // Its row can have gone first, and the words with it to New session.
  const again = againOf(session)
  if (!again) return
  const { start, rest } = again
  const { args } = start
  keepAgain(undefined)
  tellLostFiles(session)
  begin(
    { text: args.text ?? '', rest: rest.map(({ text }) => text), server: 'cloud', cloud: true, machine: true, project: args.project, agent: args.agent, model: args.model, look: { model: args.model ? modelName(args.model) : undefined, effort: args.effort ?? undefined } },
    { way: 'again', again, words: args.text ?? '', section },
    { box: startFiles(session), goesOn: session },
  )
  forget(session)
}

/** "Edit message": the words go to New session now. The session that did not start is deleted behind them. */
export function editStart(session: string) {
  if (asking.has(session)) return
  giveBack(session)
  remove(session)
}
function remove(session: string) {
  end(session).catch((error: { code?: string }) => {
    if (error.code === 'session_not_found') return
    const begun = BEGUN[error.code ?? '']
    if (begun) return notify('The agent has already started', { description: `${begun} Your message is in New session too.`, stays: true, action: { label: 'Open', run: () => navigate('session', { session }) } })
    notify("The session that didn't start is still there", { tone: 'error', description: 'Nexus could not confirm that its machine was deleted. It may still cost money.', stays: true, action: { label: 'Try again', run: () => remove(session) } })
  })
}

/** How long the window that asked has to finish it itself, where nobody can say whether it is still open. */
const ITS_TURN = 2 * 60_000
/** Its lock is there by then. */
const A_MOMENT = 3_000
let looking = false
let later: ReturnType<typeof setTimeout> | undefined
/** What nobody waits for any more: the answer was lost, or the app quit in the middle. */
async function look() {
  if (looking) return
  looking = true
  try {
    let next = Infinity
    for (const [session, one] of Object.entries(useLeaving.getState())) {
      if (!one || asking.has(session)) continue
      if (!byHere(one)) {
        const there = await windowThere(one)
        const wait = one.at + (there === false ? A_MOMENT : ITS_TURN) - Date.now()
        if (there || wait > 0) {
          next = Math.min(next, there ? 30_000 : wait)
          continue
        }
      }
      void alone(session, () => finish(session, one))
    }
    clearTimeout(later)
    if (next < Infinity) later = setTimeout(() => void look(), next)
  } finally {
    looking = false
  }
}
/** In one window only. The others hear of it before they may. */
async function alone(session: string, run: () => Promise<void>) {
  const then = async () => {
    await run()
    await new Promise((done) => setTimeout(done, 500))
  }
  await (navigator.locks ? navigator.locks.request(`nexus.leaving-end.${session}`, { ifAvailable: true }, (mine) => (mine ? then() : undefined)) : then())
}
/** One that no list has. That alone says nothing: a list can be behind, or of another moment. So its cloud is asked to
 *  end it, as the person did, and no other server can say that it is gone. */
const goneUnlisted = (session: string) =>
  end(session).then(() => true, (error: { code?: string }) => error.code === 'session_not_found')
/** The words come back once the session is gone. One that is still there after a quit is deleted now: the person asked
 *  for it, and its machine may cost money. No start by itself. */
async function finish(session: string, one: Leaving) {
  const still = () => !!useLeaving.getState()[session] && !asking.has(session)
  if (!still()) return
  if (useLists.getState().sessions.has(session)) {
    // One of this window has a "Try again" of its own.
    if (byHere(one)) return
    if (!(await gone(session, one.to))) return tellAway(session)
  } else if (!(await goneUnlisted(session)) || !still()) return
  const again = one.to === 'again' ? againOf(session) : undefined
  giveBack(session, again && withFiles(again))
  notify(one.to === 'stop' ? 'Start stopped' : 'The old machine was deleted', { description: one.to === 'stop' ? 'Its cloud machine was deleted. Your message is in New session.' : 'Your message is in New session. Send it to start again.', stays: true })
}
let watching = false
/** From the first one that is under way. */
export function watchLeaving() {
  if (watching) return
  watching = true
  useLists.subscribe(({ sessions, loaded }, was) => loaded.cloud && (sessions !== was.sessions || !was.loaded.cloud) && void look())
  if (useLists.getState().loaded.cloud) void look()
}
