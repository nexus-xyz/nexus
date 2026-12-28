import type { CreateSessionArgs } from '@shared/nexus-kit/protocol/types'
import { CONFIRM_DEVICE } from '@shared/planLogins'
import { NONE_STARTED, OTHER_START, type PlanStart, type PlanStarted } from '@shared/rest/planStart'
import { core, type CoreServerName, newKey } from '@/services/core'
import { call } from '@/services/platform'
import { accountPicked, namesAccounts } from '../agents'
import { ask, startOnce } from '../change'
import { loginAt, lookAtPlans, runsOn } from '../cloudPlans'
import { notify } from '../notices'
import { samePerson } from '../scope'
import { notesFor, refusesNotes } from './cloudNotes'
import type { Sent } from './earlyStop'
import { knownSession, showNamed, takeRow, useLists } from './lists'
import { placed, projectOrNone } from './place'
import { startedOn } from './ranOn'

// Makes a session. Apart from ./actions.ts, for only a start needs it: what sends one loads it.

/** Starts a session. Answers its id. The same start after no answer is one session (../change.ts). */
/** `key`: the start is this one, whoever asks. Without it the app finds out by itself (../change.ts). */
/** `made` hears of it just before the lists do. `notes`: the repository whose shared notes go along. */
export async function createSession(server: CoreServerName, args: Omit<CreateSessionArgs, 'idempotencyKey'>, key?: string, tell?: (sent: Sent) => void, made?: (session: string) => void, notes?: string): Promise<string> {
  if (server === 'local') await accountPicked()
  // An engine that is older than the one it was picked on would ignore it, and another account would pay.
  if (args.planAccount != null && !(server === 'local' && namesAccounts())) throw new Error("The account you picked can't be used for this session. Pick an account next to the model again.")
  const wish = { ...placed(args), ...(server === 'cloud' && { project: projectOrNone(args.project) }), ...(key && { idempotencyKey: key }) }
  // What is kept of a start has no note in it.
  const send = (along: Pick<CreateSessionArgs, 'notes'>) => ask(server, 'createSession', { ...wish, ...along }, ({ notes: _, ...args }) => tell?.({ by: 'core', args, ...(notes && { notes }) }))
  const along = notes && server === 'cloud' ? await notesFor(notes) : {}
  const { row, start } = await send(along).catch((error: unknown) => {
    if (along.notes && refusesNotes(error)) return send({})
    throw error
  })
  if (server === 'local') startedOn(row.id, start)
  made?.(row.id)
  takeRow(server, row)
  return row.id
}

/** Starts a cloud session that the person's own plan pays for. Answers its id. */
export async function createOnPlan(args: Omit<PlanStart, 'key'> & { login: string }, key?: string, tell?: (sent: Sent) => void, made?: (session: string) => void): Promise<string> {
  const same = samePerson()
  /** `last`: this key is new because the one before was taken. */
  const start = (key: string, again: boolean, last = false): Promise<PlanStarted> => {
    const sent = { ...args, login: loginAt(args.agent, args.login), key }
    tell?.({ by: 'plan', args: sent, runsOn: args.login })
    return call('planStart.run', sent).catch((error: Error & { code?: string }) => {
      if (error.code === CONFIRM_DEVICE) lookAtPlans(true)
      // The server looked, and no session came of the first start.
      if (error.code === NONE_STARTED && !last) return start(newKey(), true, true)
      if (error.code !== OTHER_START && error.code !== NONE_STARTED) throw error
      // The server holds this key for another start. Only a key that was never sent before made no session of ours.
      // The status is what lets the next try have a new key.
      if (again || last) throw Object.assign(new Error("This session may have started already. Look for it in the sidebar. If it isn't there, send your message again."), { status: 409 })
      return start(newKey(), true, true)
    })
  }
  const { session, before } = await (key ? start(key, true) : startOnce('planStart', args, start))
  if (!same()) throw new Error('The account changed.')
  if (before) notify('This session had already started', { description: 'Your message reached Nexus the first time, so here is that session.' })
  runsOn(session, args.login)
  await listed(session, () => same() && made?.(session))
  return session
}

/** Puts a session that its server only named in the list, which brings it too, a moment later. */
export async function listed(session: string, made?: () => void, server: CoreServerName = 'cloud'): Promise<void> {
  const same = samePerson()
  const row = await core(server).call('getSession', { session }).then(({ row }) => row, () => undefined)
  if (!same()) return
  if (!row) {
    showNamed(session)
    await listHas(session)
  }
  if (!same()) return
  made?.()
  if (row) takeRow(server, row)
}
/** Resolves once a list has it, or when that takes too long. */
const listHas = (session: string) =>
  new Promise<void>((done) => {
    const stop = useLists.subscribe(({ sessions }) => sessions.has(session) && end())
    const timer = setTimeout(() => end(), 15_000)
    const end = () => (stop(), clearTimeout(timer), done())
    if (knownSession(session)) end()
  })
