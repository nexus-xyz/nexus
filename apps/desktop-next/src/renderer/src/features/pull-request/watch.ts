import type { PullRequestNews, SessionRow } from '@shared/nexus-kit/protocol/types'
import { useDesktop } from '@/models/desktop'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { isOpen, usePullFacts } from '@/models/pullFacts'
import { notePulls } from '@/models/pullNote'
import { setWatch, useWatches } from '@/models/pullWatch'
import { sendMessage, sendOnce, useLists } from '@/models/sessions'
import { offers } from '@/models/workbench/server'
import { call } from '@/services/platform'
import { factsOf } from './core'
import { factOf } from './fact'
import { arrange, follow, looksAt } from './engine'
import { covers, followed, urlsOf } from './follow'
import { type Pull, sendsItself } from './gh'
import { type News, newsSince, troubles } from './news'
import { readPull } from './read'

// The watch on the pull requests of sessions. The engine tells what changed (./follow.ts).
// For a session that it does not cover, the app asks `gh` while it runs: every 2 minutes, waiting longer after an error.

const EVERY = 120_000
const LONGEST = 30 * 60_000

/** What a read has that the one before did not. Undefined: nothing to tell. */
function fresh(session: string, pull: Pull): News[] | undefined {
  const watch = useWatches.getState()[session]
  if (watch?.off) return
  const number = String(pull.number)
  const before = watch?.seen?.[number]
  const now = troubles(pull)
  const keys = now.map((one) => one.key)
  // GitHub works the conflicts out again after each push. Until then the last answer stands.
  if (pull.unknown && before?.includes('conflict')) keys.push('conflict')
  if (keys.join('\n') !== before?.join('\n')) setWatch(session, { seen: { ...watch?.seen, [number]: keys } })
  const news = newsSince(before, now)
  return news.length ? news : undefined
}

/** Tells the person. `taken`: the agent has all of it already, so only somebody who wants to hear every change does. */
function tell(session: string, row: SessionRow, number: number, news: readonly News[], notes: readonly string[], taken: boolean) {
  const prefs = useDesktop.getState().state?.prefs.notify
  if (prefs?.pull === 'off' || (taken && prefs?.pull !== 'every')) return
  const title = `${row.title || 'Session'} · #${number}`
  const body = [...news.map((one) => one.words), ...notes].join('. ')
  const path = `/session/${encodeURIComponent(session)}/pull/${number}`
  if (prefs) void call('app.desktop.tellPull', { session, title, body, path })
  else notify(title, { description: body, action: { label: 'Open', run: () => navigate('pull', { session, number: String(number) }) } })
}

/** Takes a read of `gh` in: what is new is told, and sent to the agent where the person asked for that. */
export function took(session: string, row: SessionRow, pull: Pull) {
  const news = fresh(session, pull)
  if (!news) return
  // Only what is new: a stranger's review does not send the rest again.
  const { message, held } = useWatches.getState()[session]?.send
    ? sendsItself(pull, { checks: news.flatMap((one) => one.check ?? []), reviews: news.flatMap((one) => one.review ?? []) })
    : { held: [] }
  if (message) sendMessage(session, message)
  const notes = held.map(({ author, from }) => `Not sent to the agent: ${from === 'outside' ? `${author} isn't a member of the repository` : `GitHub didn't say whether ${author} is a member`}. Read it, then send it yourself`)
  tell(session, row, pull.number, news, notes, !!message && news.every((one) => one.check || one.review?.from === 'member'))
}

type FailedCheck = Extract<PullRequestNews['news'][number], { kind: 'checkFailed' }>
/** The engine sends the failed checks of one news with this key as well (nexus docs/protocol/README.md). */
const keyOf = (url: string, checks: readonly FailedCheck[]) => ['pullRequestNews', url, ...checks.map((one) => one.url ?? one.name).sort()].join('\n')

/** News of the engine that wait to hear whether the agent got them, by address. It says so right after the change. */
const waiting = new Map<string, { said: (agentTold?: boolean, untold?: readonly FailedCheck[]) => void; timer: ReturnType<typeof setTimeout> }>()
const ANSWER = 10_000

/**
 * Takes in what the engine tells. It sends to the agent itself, and only what members of the repository wrote. It tells
 * each thing once, by the switch as it had it then: one that the person turned on a moment before may not have reached
 * it yet. What it did not send then goes from here, by the same rules as what `gh` says (`sendsItself`).
 */
export function heard(session: string, row: SessionRow, pull: Pull, tellsAgent: boolean) {
  const news = fresh(session, pull)
  if (!news) return
  const on = () => !!useWatches.getState()[session]?.send
  const asked = tellsAgent || on()
  const reviews = news.filter((one) => one.review).length
  // `agentTold` undefined: no word came, so the agent may have it, such as from while the app was closed. `untold`: the
  // failed checks that this word is about. Any other may be with the agent already, and nothing goes twice.
  const said = (agentTold?: boolean, untold: readonly FailedCheck[] = []) => {
    waiting.delete(pull.url)
    // One that was put away hears no news: only the person brings it back.
    const failed = asked && on() && !row.archived && !row.listing?.settled ? news.flatMap((one) => (one.check && untold.some(({ name }) => name === one.check) ? one.check : [])) : []
    const { message } = sendsItself(pull, { checks: failed, reviews: [] })
    if (message) sendOnce(session, message, keyOf(pull.url, untold))
    const some = agentTold || !!message
    // With one thing new, the agent got exactly that. With more, a review of a stranger may have been left out.
    const all = message ? news.length === failed.length : !!agentTold && (!reviews || news.length === 1)
    const note = !some ? 'Not sent to the agent. Read it, then send it yourself' : message ? 'Only the failed checks were sent to the agent' : 'Sent to the agent, but not what people outside the repository wrote'
    tell(session, row, pull.number, news, asked && agentTold !== undefined && !all ? [note] : [], all)
  }
  if (!asked) return said(false)
  const before = waiting.get(pull.url)
  if (before) {
    clearTimeout(before.timer)
    before.said()
  }
  waiting.set(pull.url, { said, timer: setTimeout(() => said(), ANSWER) })
}
export function answered({ url, agentTold, news }: Pick<PullRequestNews, 'url' | 'agentTold' | 'news'>) {
  const one = waiting.get(url)
  clearTimeout(one?.timer)
  one?.said(agentTold, agentTold ? [] : news.flatMap((item) => (item.kind === 'checkFailed' ? item : [])))
}

const next = new Map<string, { at: number; wait: number }>()
const numberOf = (url: string) => /(\d+)\/?$/.exec(url)?.[1]

/**
 * This computer's sessions that the watch does not look at, such as one not used for 3 days, are read now and then, so
 * that their row does not keep a state from long ago: each one that was open at its last read, or that nobody read, once
 * in 30 minutes, and only a few at once. Merged and closed are final, so those are not read again.
 */
const STALE = 30 * 60_000
const AT_ONCE = 2
export function isStale(session: string, row: SessionRow, facts = usePullFacts.getState()[session], now = Date.now()): boolean {
  if (row.archived || row.where.kind !== 'local') return false
  return urlsOf(row).some((url) => {
    const fact = facts?.[url]
    return !fact || (isOpen(fact.state) && now - fact.at > STALE)
  })
}

async function look(session: string, row: SessionRow) {
  try {
    for (const number of urlsOf(row).map(numberOf)) if (number) took(session, row, await readPull(session, number))
    next.set(session, { at: Date.now() + EVERY, wait: EVERY })
  } catch {
    const wait = Math.min((next.get(session)?.wait ?? EVERY) * 2, LONGEST)
    next.set(session, { at: Date.now() + wait, wait })
  }
}

/** Reads only where they stand, for the sidebar (`readPull` keeps it): an old session is no news. */
async function refresh(session: string, row: SessionRow) {
  try {
    for (const url of urlsOf(row)) {
      const number = numberOf(url)
      if (number) await readPull(session, number, url)
    }
    next.set(session, { at: Date.now() + STALE, wait: STALE })
  } catch {
    const wait = Math.min(Math.max(next.get(session)?.wait ?? 0, STALE) * 2, 4 * STALE)
    next.set(session, { at: Date.now() + wait, wait })
  }
}

function tick() {
  const { sessions } = useLists.getState()
  for (const { session, pullRequests, asked } of followed()) {
    const row = sessions.get(session)?.row
    if (row) for (const one of pullRequests) heard(session, row, factsOf(one), asked.tellsAgent)
  }
  let spare = AT_ONCE
  for (const [session, { row }] of sessions) {
    if (urlsOf(row).length) arrange(session, row)
    // Only this computer's: asking a cloud machine would wake it.
    const looks = looksAt(session, row)
    if (covers(session) || (!looks && (!spare || !isStale(session, row)))) continue
    if ((next.get(session)?.at ?? 0) > Date.now() || !offers(session, 'sharedCommands')) continue
    next.set(session, { at: Infinity, wait: next.get(session)?.wait ?? EVERY })
    if (looks) void look(session, row)
    else {
      spare--
      void refresh(session, row)
    }
  }
}

/** Every window follows, for what it shows. One tells the person, whichever holds the lock. */
export function startWatch() {
  let mine = false
  follow(
    () => void (mine && tick()),
    (news) => void (mine && answered(news)),
    (state, at) => notePulls(state.session, Object.fromEntries(state.pullRequests.map((one) => [one.url, factOf(factsOf(one), at)]))),
  )
  const run = () => {
    // The lists come a moment after the app opens: the first look is then, not half a minute later.
    const first = setInterval(() => {
      if (!useLists.getState().sessions.size) return
      clearInterval(first)
      mine = true
      tick()
      // A switch that the person turned, in any window.
      useWatches.subscribe((now, was) => {
        if (Object.keys(now).some((id) => now[id]?.off !== was[id]?.off || now[id]?.send !== was[id]?.send)) tick()
      })
    }, 2000)
    setInterval(() => void (mine && tick()), 30_000)
    return new Promise<never>(() => {})
  }
  if (navigator.locks) void navigator.locks.request('nexus.pull-watch', run)
  else void run()
}
