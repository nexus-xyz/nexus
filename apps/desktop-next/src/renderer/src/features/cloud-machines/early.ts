import { ask, forgetKey } from '@/models/change'
import { flushKept } from '@/models/kept'
import { notify, working } from '@/models/notices'
import { samePerson } from '@/models/scope'
import { readBack } from '@/features/home'
import { byHere, startNow, windowThere } from '@/models/sessions'
import { takeRow } from '@/models/sessions/lists'
import { dropEarlyStop, keepEarlyStop, keyOf, mayRun, type Sent, useEarlyStops } from '@/models/sessions/earlyStop'
import { call } from '@/services/platform'
import { stopStart } from './leave'

// Stop, pressed before the server has answered the start. Only the start's own answer says which session to delete, and
// "not found" or silence proves nothing. So the same start is asked for again, with its key, until the server says which
// session it made or that it made none. Until then nothing is called stopped.

/** What says that a stopped start is waited for, by the start's key. */
const told = new Map<string, () => void>()
const over = (sent: Sent) => (told.get(keyOf(sent))?.(), told.delete(keyOf(sent)))

/** The press. What was typed and attached is in New session at once, and stays there. */
export async function stopEarly(id: string) {
  const one = startNow(id)
  if (!one || one.failed || one.session) return
  const { giveBack } = await readBack()
  // Its session is there by now, and has a Stop of its own.
  const now = startNow(id)
  if (!now || now.session) return
  const { sent } = now
  if (sent && now.server === 'cloud') {
    keepEarlyStop(sent)
    // The same words sent after this are a new start, not this one.
    forgetKey(keyOf(sent))
    told.set(keyOf(sent), working('Stopping. Waiting for the cloud to say which machine to delete.'))
  }
  giveBack(id)
  // On the disk before anything else happens: the app can go now.
  flushKept()
  if (!sent) notify('Start stopped', { description: `${now.machine ? 'No cloud machine was started. ' : ''}Your message is in New session.` })
}

/** The start was answered with its session: that one is deleted, as any start that is stopped. */
export function stopFound(sent: Sent, session: string) {
  over(sent)
  const stopping = stopStart(session)
  // From here on the session's own mark says that it goes, also after a quit.
  dropEarlyStop(keyOf(sent))
  flushKept()
  return stopping
}

/** The start failed. True: the server said no, so there is nothing to stop. */
export function stopFailed(sent: Sent, error: unknown): boolean {
  over(sent)
  forgetKey(keyOf(sent))
  if (!mayRun(sent, error, true)) {
    none(sent)
    return true
  }
  notify("Nexus hasn't confirmed that the start is stopped", { tone: 'error', description: 'No reply yet, so a cloud machine may be starting and may cost money. Nexus keeps asking, and deletes it as soon as it can. Your message is in New session.', stays: true })
  void finishEarly(sent)
  return false
}

function none(sent: Sent) {
  dropEarlyStop(keyOf(sent))
  notify('Start stopped', { description: 'No cloud machine was started. Your message is in New session.' })
}

async function again(sent: Sent): Promise<string> {
  if (sent.by === 'core') {
    const { row } = await ask('cloud', 'createSession', sent.args)
    takeRow('cloud', row)
    return row.id
  }
  const { session } = await call('planStart.run', sent.args)
  await ask('cloud', 'getSession', { session }).then(({ row }) => takeRow('cloud', row), () => {})
  return session
}

const asking = new Set<string>()
const LONGEST = 60_000
/** Asks until it is known. The person hears how it ended. */
async function finishEarly(sent: Sent) {
  const key = keyOf(sent)
  if (asking.has(key)) return
  asking.add(key)
  const same = samePerson()
  try {
    for (let wait = 2_000; same() && useEarlyStops.getState()[key]; wait = Math.min(wait * 2, LONGEST)) {
      try {
        const session = await again(sent)
        if (same()) await stopFound(sent, session)
        return
      } catch (error) {
        if (!same()) return
        if (!mayRun(sent, error)) return none(sent)
      }
      await new Promise((go) => setTimeout(go, wait))
    }
  } finally {
    asking.delete(key)
  }
}

/** Those of a window that is gone: the app quit in the middle. */
let looks = false
export async function lookEarly() {
  if (looks) return
  looks = true
  try {
    for (const one of Object.values(useEarlyStops.getState())) {
      if (!one || byHere(one) || (await windowThere(one))) continue
      const run = () => finishEarly(one.sent)
      // In one window only.
      if (navigator.locks) void navigator.locks.request(`nexus.stops-early.${keyOf(one.sent)}`, { ifAvailable: true }, (mine) => (mine ? run() : undefined))
      else void run()
    }
  } finally {
    looks = false
  }
}
