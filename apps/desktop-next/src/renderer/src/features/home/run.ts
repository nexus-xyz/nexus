import { filesOf, moveFiles, upload, uploadAgain } from '@/features/composer'
import { renameDraft } from '@/models/drafts'
import { handOver } from '@/models/ide'
import { holdPrivate } from '@/models/incognito'
import { flushKept } from '@/models/kept'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { forgetKey } from '@/models/change'
import { payerPicked } from '@/models/payer'
import { pickRepository, projectOf } from '@/models/repositories'
import { samePerson } from '@/models/scope'
import { fileSessions, keepStart, startFiles, type StartArgs } from '@/models/sessions'
import { createOnPlan, createSession } from '@/models/sessions/create'
import { keyOf, mayRun, type Sent } from '@/models/sessions/earlyStop'
import { byWindow } from '@/models/sessions/leavingStarts'
import { makeWorkspace } from '@/models/sessions/noProject'
import { autoOf, CLOUD_ALONE } from '@/models/sessions/place'
import { type Again, keepAgain, repeats, startOnceMore } from '@/models/sessions/startAgain'
import { startReady } from '@/models/sessions/readyMachine'
import { startOwnAgent } from '@/models/sessions/startOwn'
import { startWords } from '@/models/sessions/starting'
import { arriveAs } from '@/models/sessions/arrive'
import { type Begun, startNow, tellStart } from '@/models/sessions/starts'
import { askUsual, keepUsual } from '@/models/sessions/usual'
import { call } from '@/services/platform'
import { unanswered } from '@/services/unanswered'
import { CallError } from '@shared/nexus-kit/protocol/client/errors'
import { giveBack } from './back'
import { nowShown, onPage, shownOf, type Spec } from './begin'
import { notSeen, payNow } from './payNow'
import { countStart } from './Starters'
import { wishOf } from './start'
import { NotSeen, ownMachine, sawPayer, type Start, usePlanQuestion } from './startWith'
import { planTakesFiles } from './planFiles'
import { NO_BRANCH, NO_FILES } from './words'

// What a start asks for, behind its page (./begin.ts). Each step looks first whether the person still wants it.

/** The person stopped it, or somebody else is signed in now. */
class Over extends Error {}
/** The person has to say who pays, in New session. */
class Asks extends Error {}

const running = new Set<string>()
const without = <T extends { idempotencyKey?: string }>({ idempotencyKey: _, ...args }: T) => args
/** What it was started with, as the session's first message is kept. */
const argsOf = (sent: Sent): StartArgs => {
  if (sent.by === 'core') return { by: 'core', args: without(sent.args), ...(sent.notes && { notes: sent.notes }) }
  const { key: _, ...args } = sent.args
  return { by: 'plan', args: { ...args, login: sent.runsOn ?? sent.args.login! } }
}

export const run = (id: string) => go(id, false)
/** Try again. One that may run already is asked for with the same key and the same words. */
export function runAgain(id: string) {
  const one = startNow(id)
  if (!one || running.has(id)) return
  const { failed, sent } = one
  tellStart(id, { failed: undefined, step: undefined, ...byWindow(), ...(!failed?.unsure && { sent: undefined }) })
  return go(id, !!failed?.unsure && !!sent)
}

/** One that an app before 0.16 beta 4 kept: with no project in the cloud, Nexus itself answered. It starts as such a session does now. */
const currentOf = (spec: unknown): Spec | undefined => ((spec as { way?: string } | undefined)?.way === 'cloud' ? { ...(spec as Pick<Spec, 'words' | 'section'>), way: 'project', project: CLOUD_ALONE, none: true, chosen: {}, byPlan: true, personal: false } : (spec as Spec | undefined))

async function go(id: string, same_: boolean) {
  const one = startNow(id)
  const spec = one && currentOf(one.spec)
  if (!one || !spec || running.has(id)) return
  running.add(id)
  const same = samePerson()
  let left = same_ ? one.sent : undefined
  const step = (words?: string) => tellStart(id, { step: words })
  const on = () => {
    if (!same() || !startNow(id)) throw new Over()
  }
  /** Hears what goes to the server, just before it does. */
  const tell = (sent: Sent) => {
    on()
    left = sent
    tellStart(id, { sent, step: undefined })
    flushKept()
  }
  const arrive = (session: string, start: StartArgs) => {
    if (!same() || !startNow(id)) return
    // Nothing of an incognito session is written on this device (models/incognito.ts).
    if (spec.way === 'project' && spec.chosen.incognito) holdPrivate(session)
    keepStart(session, start)
    moveFiles(startFiles(id), startFiles(session))
    // Until its agent runs they can be needed once more: the start can fail.
    if (one.server === 'cloud') uploadAgain(startFiles(session))
    renameDraft(id, session)
    moveFiles(id, session)
    if (spec.section) {
      fileSessions([id], undefined)
      fileSessions([session], spec.section)
    }
    if (one.server === 'local' && one.project) handOver(one.project, session)
    const away = !onPage(id)
    arriveAs(id, session)
    flushKept()
    if (away) notify('Your session started', { action: { label: 'Open', run: () => navigate('session', { session }) } })
  }
  const made = (session: string) => left && arrive(session, argsOf(left))
  try {
    let session: string
    if (same_ && left && spec.way !== 'again') {
      const key = keyOf(left)
      const start = argsOf(left)
      session = start.by === 'plan' ? await createOnPlan(start.args, key, tell, made) : await createSession(one.server, start.args, key, tell, made, start.notes)
      // It is over: the same words are a new wish.
      forgetKey(key)
    } else if (spec.way === 'nexus') session = await createSession('nexus', { project: '', text: one.text }, undefined, tell, made)
    else if (spec.way === 'again') session = await onceMore(id, spec, { step, on, tell, made })
    else session = await inProject(id, one, spec, { step, on, tell, made }, arrive)
    if (!same()) return
    // Stop came first: now it is known what to delete.
    if (!arrived(id) && left && one.server === 'cloud') await (await stops()).stopFound(left, session)
  } catch (error) {
    if (!same()) return
    if (!startNow(id)) {
      if (left && one.server === 'cloud' && (await stops()).stopFailed(left, error)) uploadAgain('home')
      return
    }
    if (error instanceof Asks) return
    fail(id, one, error instanceof Error ? error : new Error(String(error)), left)
  } finally {
    running.delete(id)
  }
}
const arrived = (id: string) => !!startNow(id)?.session
const stops = () => import('@/features/cloud-machines/early')

/** Another choice in New session helps, and there is a card for it. */
const CHOICES = new Set(['agent', 'model', 'planAccount'])
function fail(id: string, one: Begun, error: Error, left: Sent | undefined) {
  const spec = one.spec as Spec
  const own = spec.way === 'project' && !!spec.chosen.own
  const unsure = (!!left && mayRun(left, error, true)) || (own && unanswered(error))
  // The server may have refused it for one of its files.
  if (!unsure && one.server === 'cloud') uploadAgain(startFiles(id))
  const pays = error instanceof NotSeen
  if (pays) nowShown(id, { said: error })
  const choose = error instanceof CallError && CHOICES.has(error.error?.param ?? '')
  if (choose) nowShown(id, { refused: error })
  const words = pays ? error.message : !left && unanswered(error) && !(error instanceof CallError && error.kind === 'notConnected') ? 'No reply yet, so nothing was started. Try again in a moment.' : unsure ? "No reply yet, so this session may have started. Trying again won't start a second one." : startWords(error, one.server)
  tellStart(id, { step: undefined, failed: { words, ...(unsure && { unsure }), ...(pays && { pays }), ...(choose && { choose }) }, ...(!unsure && { sent: undefined }) })
  flushKept()
  if (onPage(id)) return
  const action = { label: 'Open', run: () => navigate('session', { session: id }) }
  if (pays) notify("Your session hasn't started yet", { description: words, stays: true, action })
  else notify("Couldn't start the session", { tone: 'error', description: words, stays: true, action })
}

interface Go {
  step(words?: string): void
  on(): void
  tell(sent: Sent): void
  made(session: string): void
}

async function onceMore(id: string, spec: Extract<Spec, { way: 'again' }>, { step, on, tell, made }: Go): Promise<string> {
  const box = startFiles(id)
  let { again } = spec
  if (filesOf(box).length) {
    step('Uploading your files')
    const { ids: attachments } = await upload(box, 'cloud', null)
    on()
    if (again.start.by === 'core') again = { ...again, start: { ...again.start, args: { ...again.start.args, attachments } } }
    tellStart(id, { spec: { ...spec, again } })
    step()
  }
  return startOnceMore(again, tell, made)
}

async function inProject(id: string, one: Begun, spec: Extract<Spec, { way: 'project' }>, { step, on, tell, made }: Go, arrive: (session: string, start: StartArgs) => void): Promise<string> {
  const { chosen, repo, none, byPlan } = spec
  const { start: seen, pay: tray, said } = shownOf(id)
  const box = startFiles(id)
  /** The repository's project, made as late as it can be and only once. After it the choice is that project. */
  let itsProject = repo?.project
  const making = async () => {
    if (!repo || itsProject) return itsProject
    step(`Setting up a project for ${repo.name}`)
    itsProject = await projectOf(repo, spec.personal).catch((error: unknown) => {
      throw unanswered(error) ? error : new Error(`Couldn't open ${repo.name}. ${error instanceof Error ? error.message : String(error)}`)
    })
    on()
    pickRepository({ ...repo, project: itsProject })
    // Tried again, it is the same project.
    tellStart(id, { project: itsProject, spec: { ...spec, repo: { ...repo, project: itsProject } } })
    step()
    return itsProject
  }
  const at = spec.project ? { ...spec.project } : { id: repo ? await making() : await makeWorkspace(), server: one.server }
  on()
  if (at.id === undefined || (!at.id && at.server === 'local')) throw new Error("Couldn't make a folder for a session with no project. Try again.")
  if (!spec.project && !repo) tellStart(id, { project: at.id })
  // A folder that is gone would make a session that fails at once, and blames the agent.
  const gone = !none && at.server === 'local' ? await call('local.folderGone', { project: at.id }).catch(() => null) : null
  if (gone) throw new Error(`The folder ${gone} no longer exists. Restore it, or open it from its new location.`)
  if (chosen.own) {
    // It is kept as any other first message, and its key by what is asked (models/change.ts): asked again it is the same start.
    return startOwnAgent(chosen.own.id, at.id, one.text, (session) => arrive(session, { by: 'core', args: { project: at.id, text: one.text } }))
  }
  // What the tray showed, and who pays. After a change, or an Enter before it is read, that is still the answer to the
  // choices before, so it is asked again.
  const wish = wishOf(chosen)
  const known = (await payerPicked()) ? undefined : seen
  if (!known && at.server === 'local') step('Looking up the agents on this computer. The first time can take up to a minute.')
  const shown = known ?? (await askUsual(at.server, { project: at.id, text: '', ...wish }))
  on()
  const agent = shown.start.agent.value
  tellStart(id, { agent, model: shown.start.model.value })
  step()
  const plan = byPlan ? await payer(id, spec, shown, { start: seen, pay: tray, said }) : null
  on()
  const files = filesOf(box).length > 0
  if (plan && (chosen.base || chosen.review)) throw new Error(NO_BRANCH)
  if (plan && files && !planTakesFiles()) throw new Error(NO_FILES)
  // Said, so that a server that would now take another one starts nothing.
  const provider = ownMachine(shown) ? 'nexus' : (wish.provider ?? (at.server === 'local' ? shown.start.provider.value : undefined))
  if (files) step('Uploading your files')
  // A start on the person's plan is a cloud session, wherever its project is.
  const { ids: attachments } = await upload(box, plan ? 'cloud' : at.server, null)
  on()
  if (repo) at.id = (await making())!
  step()
  // What was shown is what starts, also where the project that told it has an agent of its own.
  const shows = repo && { agent, ...(shown.start.model.from === 'project' && { model: shown.start.model.value }) }
  const text = one.text
  const own: StartArgs = plan
    ? { by: 'plan', args: { project: at.id, agent: agent!, login: plan, model: shown.start.model.value ?? undefined, effort: shown.start.effort.value ?? undefined, mode: shown.start.mode.value ?? undefined, text, ...(attachments.length > 0 && { attachments }) } }
    : { by: 'core', args: { project: at.id, text, ...autoOf(shown), ...shows, ...shown.usual, ...wish, ...(provider && { provider }), attachments, account: shown.account }, ...(spec.notes && at.server === 'cloud' && { notes: spec.notes }) }
  // A failed session that was started again, and nobody answered: the same words are that one.
  const again: Again | undefined = at.server === 'cloud' ? repeats(text, own) : undefined
  const starts = (key?: string) => (own.by === 'plan' ? createOnPlan(own.args, key, tell, made) : createSession(at.server, own.args, key, tell, made, own.notes))
  // Its machine may be there already: it was started while they typed.
  const session = again ? await startOnceMore(again, tell, made) : at.server === 'cloud' ? await startReady({ project: none ? undefined : at.id, onPlan: !!plan }, starts) : await starts()
  keepAgain(undefined)
  keepUsual(shown, wish)
  countStart()
  return session
}

/** The login that pays, null for Nexus. Never another one than the person saw. */
async function payer(id: string, spec: Extract<Spec, { way: 'project' }>, now: Start, { start, pay: tray, said }: ReturnType<typeof shownOf>): Promise<string | null> {
  // They answered it in New session.
  if (spec.login !== undefined) return spec.login
  const agent = now.start.agent.value
  const { plan } = spec.chosen
  const pays = ownMachine(now) ? await payNow(agent, plan) : undefined
  // Another account of the same maker is not the one that was picked.
  if (pays?.kind === 'connect' && pays.other) throw new Error('The account you picked is no longer connected. Pick another one next to the model.')
  if (agent && (pays?.kind === 'connect' || pays?.kind === 'off')) {
    const question = { agent, off: pays.kind === 'off', plan: plan ?? undefined }
    if (startNow(id)) {
      const there = onPage(id)
      giveBack(id)
      usePlanQuestion.setState({ now: question })
      if (!there) notify("Your session hasn't started yet", { description: 'Choose how to pay for it in New session. Your message is there.', stays: true, action: { label: 'New session', run: () => navigate('home', {}) } })
    }
    throw new Asks()
  }
  // One that was picked was seen where it was picked. The usual one is seen in the tray: after an Enter before that, it is
  // said on the page, and then that is what the person saw.
  const seen = said?.seen ?? { agent: start?.start.agent.value, pay: tray }
  if (!sawPayer(seen, { agent, pay: pays }, plan)) throw notSeen(agent, pays)
  return pays?.kind === 'plan' ? pays.login : null
}

