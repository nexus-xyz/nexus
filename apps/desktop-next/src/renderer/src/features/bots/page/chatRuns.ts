import { useMemo } from 'react'
import { useQueries, useQuery } from '@tanstack/react-query'
import type { Bot, BotChat, Conversation, Run, RunEvent, RunSteps } from '@shared/rest/bots'
import { failed, notify } from '@/models/notices'
import { samePerson, scopedStore } from '@/models/scope'
import { core } from '@/services/core'
import { call, platform } from '@/services/platform'
import { queryClient } from '@/services/query'
import { answeredWith, runsChanged, startBots } from '../api'
import { stepsOf, withLocalTurns } from '../rules/local'
import { needsComputer } from '../rules/pays'
import { live, sessionOf } from '../rules/runs'
import { endedIn } from '../rules/steps'
import { canStartFresh, canStop, partOf, placeOf } from '../rules/turns'

// The bot's one chat as Gateway keeps it, the steps of its runs, and what the person sends. Followed by the clock while
// something runs, and only while the window is on screen.

const FOLLOW = 3000
const RETRY = 15_000
const REST = 60_000
/** The runs whose steps are read when the chat opens. Older ones wait for a press. */
export const NEWEST = 10
/** History may come up a little after a run ended. */
const LATE = 3
/** A page of history at a time: a long run does not hold the others back for ever. */
const PAGES = 20

const chatKey = (bot: string) => ['bot-chat', bot]
const chatRead = (bot: string) => void queryClient.invalidateQueries({ queryKey: chatKey(bot) })
const changeRuns = (bot: string, change: (runs: Run[]) => Run[]) => queryClient.setQueryData<BotChat>(chatKey(bot), (chat) => chat && { ...chat, runs: change(chat.runs) })
/** What was read of it last. */
export const chatNow = (bot: string) => ({ id: queryClient.getQueryData<string>(['bot-chat-id', bot]), ...queryClient.getQueryData<BotChat>(chatKey(bot)) })

export function useChat({ id: bot, runsOn }: Pick<Bot, 'id' | 'runsOn'>) {
  const chat = useQuery({ queryKey: ['bot-chat-id', bot], queryFn: () => call('bots.openChat', { bot }), staleTime: Infinity })
  const runs = useQuery({
    queryKey: chatKey(bot),
    enabled: !!chat.data,
    queryFn: async () => {
      const was = queryClient.getQueryData<BotChat>(chatKey(bot))?.runs
      const now = await call('bots.chat', { bot, chat: chat.data! })
      // The sidebar's mark says the same as this page.
      if (was && now.runs.map(({ id, status }) => id + status).join() !== was.map(({ id, status }) => id + status).join()) {
        runsChanged(bot)
        void queryClient.invalidateQueries({ queryKey: ['bot-proposals', bot] })
      }
      return now
    },
    refetchInterval: ({ state }) => (state.status === 'error' ? RETRY : state.data?.runs.some(live) ? FOLLOW : REST),
  })
  // A local bot's turns ran in its session on this computer: this computer says where.
  const here = useQuery({
    queryKey: ['bot-local-turns', bot],
    enabled: runsOn === 'local' && platform().has.localEngine,
    queryFn: () => call('local.botTurns', { bot }),
    refetchInterval: runs.data?.runs.some(live) ? FOLLOW : REST,
  }).data
  const all = useMemo(() => runs.data && withLocalTurns(runs.data.runs, here), [runs.data, here])
  const again = () => void (chat.data ? runs.refetch() : chat.refetch())
  return { chat: chat.data, runs: all, talk: runs.data?.conversation, local: here?.session, error: runs.data ? undefined : (chat.error ?? runs.error), again }
}

export type Log = { kind: 'starting' | 'closed' | 'read'; why?: 'refused' | 'history_off'; events: readonly RunEvent[]; /** Reads since the run ended. */ late: number; /** It was read from the event after this one. */ from?: number; /** The end that the last read looked for. */ until?: number }

const stepsKey = (session: string) => ['bot-steps', session]

/** Reads what is new of one run's session. `from`: nothing up to there is wanted. */
export async function readSteps(session: string, ended: boolean, read: (after: number) => Promise<RunSteps> = (after) => call('bots.steps', { session, after }), from = 0, until?: number): Promise<Log> {
  const held = queryClient.getQueryData<Log>(stepsKey(session))
  // An older turn is wanted now than what was read: it starts over from there.
  const was = held && (held.from ?? 0) > from ? undefined : held
  const start = was ? was.from : from || undefined
  let events = was?.events ?? []
  // A turn that ended since is a new end to look for.
  const late = ended ? (was?.until === until ? (was?.late ?? 0) : 0) + 1 : 0
  for (let page = 0; page < PAGES; page++) {
    const found = await read(events.at(-1)?.seq ?? start ?? 0)
    // What was read stays when a later read finds nothing to read.
    if (found.kind !== 'read') return events.length ? { kind: 'read', events, late, from: start, until } : { kind: found.kind, why: found.kind === 'closed' ? found.why : undefined, events, late, from: start, until }
    if (found.events.length) events = [...events, ...found.events]
    if (!found.more || !found.events.length) break
  }
  return { kind: 'read', events, late, from: start, until }
}

/** When to read a run's steps again. False: never by itself. */
export function readAgain(run: Pick<Run, 'status'>, log: Log | undefined, broke: boolean): number | false {
  if (live(run)) return FOLLOW
  if (broke || log?.kind === 'closed' || (log && (endedIn(log.events) || log.late >= LATE))) return false
  return FOLLOW
}

/** The same for a session that holds many turns: the end of an earlier turn says nothing of the newest. Pure. */
export function readTalkAgain({ live: goes, from, end }: { live: boolean; from: number; end: number | undefined }, log: Log | undefined, broke: boolean): number | false {
  if (goes) return log && (log.from ?? 0) > from ? 1 : FOLLOW
  if (broke) return false
  if (log && ((log.from ?? 0) > from || log.until !== end)) return 1
  if (log?.kind === 'closed' || (log && log.late >= LATE)) return false
  return end !== undefined && (log?.events.at(-1)?.seq ?? 0) >= end ? false : FOLLOW
}

const parts = new WeakMap<readonly RunEvent[], Map<string, readonly RunEvent[]>>()
/** The same part of the same events is the same list, so its rows are made once. */
function partIn(events: readonly RunEvent[], turn: NonNullable<Run['turn']>, next: number | undefined) {
  const made = parts.get(events) ?? new Map<string, readonly RunEvent[]>()
  parts.set(events, made)
  const key = `${turn.start} ${turn.end ?? next}`
  if (!made.has(key)) made.set(key, partOf(events, turn, next))
  return made.get(key)!
}

/** The sessions to read for `wanted`, each once. The turns of a conversation are all in one. Pure. */
export function readsOf(wanted: readonly Run[], talk: Conversation | undefined) {
  const reads = new Map<string, { session: string; turns: boolean; live: boolean; from: number; end: number | undefined }>()
  for (const run of wanted) {
    const session = run.turn ? placeOf(run, talk) : sessionOf(run)
    // The bot's machine has not taken this turn yet.
    if (!session || (run.turn && run.turn.start === undefined)) continue
    const was = reads.get(session)
    const from = run.turn ? run.turn.start! - 1 : 0
    reads.set(session, { session, turns: !!run.turn, live: !!was?.live || live(run), from: Math.min(was?.from ?? Infinity, from), end: run.turn?.end === undefined ? was?.end : Math.max(was?.end ?? 0, run.turn.end) })
  }
  return [...reads.values()]
}

/** Reads a session of the engine on this computer, a page at a time. */
const readHere = (session: string) => async (after: number) => {
  const { events, head } = await core('local').call('listSessionEvents', { session, after, limit: 100 })
  return stepsOf(events, head)
}

/** The steps of the runs that `want` picks, by the run's id. `local`: the bot's session on this computer. */
export function useSteps(runs: readonly Run[], want: (run: Run, at: number) => boolean, talk?: Conversation, local?: string) {
  const reads = readsOf(runs.filter(want), talk)
  const found = useQueries({
    queries: reads.map((one) => ({
      queryKey: stepsKey(one.session),
      queryFn: () => readSteps(one.session, !one.live, one.session === local ? readHere(one.session) : undefined, one.from, one.end),
      staleTime: one.live ? 0 : Infinity,
      retry: false,
      refetchInterval: ({ state: { data: log, status } }: { state: { data?: Log; status: string } }) =>
        one.turns ? readTalkAgain(one, log, status === 'error') : readAgain({ status: one.live ? 'running' : 'done' }, log, status === 'error'),
    })),
  })
  const steps = new Map<string, { log: Log | undefined; broke: boolean; again(): void }>()
  reads.forEach(({ session }, at) => {
    const { data: log, isError, refetch } = found[at]!
    const same = { broke: isError && !log, again: () => void refetch() }
    const here = runs.filter((run) => (run.turn ? placeOf(run, talk) : sessionOf(run)) === session)
    for (const [n, run] of here.entries()) {
      const { turn } = run
      if (!turn) steps.set(run.id, { log, ...same })
      // One that was not asked for and is not in what was read waits for a press.
      else if (turn.start !== undefined && (!log || turn.start > (log.from ?? 0))) {
        const next = Math.min(...here.flatMap((other) => (other.turn?.start !== undefined && other.turn.start > turn.start! ? other.turn.start : [])))
        // That the session cannot be read is said once, under the newest.
        const closed = log?.kind === 'closed' && n > 0
        steps.set(run.id, { log: log && { ...log, kind: closed ? 'read' : log.kind, events: partIn(log.events, turn, Number.isFinite(next) ? next : undefined) }, ...same })
      }
    }
  })
  return steps
}
export type Steps = ReturnType<typeof useSteps>

/** The runs that the person asked to stop, until they end. */
export const useStopping = scopedStore<Record<string, true | undefined>>(() => ({}))
export async function stopRun(bot: string, run: Run) {
  const session = sessionOf(run)
  if ((run.turn ? !canStop(run.turn) : !session) || useStopping.getState()[run.id]) return
  const same = samePerson()
  useStopping.setState({ [run.id]: true })
  try {
    // The session of a turn is the whole conversation's.
    await (run.turn ? call('bots.stopTurn', { bot, run: run.id }) : call('bots.stop', { session: session! }))
    if (same()) chatRead(bot)
  } catch (error) {
    if (!same()) return
    useStopping.setState({ [run.id]: undefined })
    failed("Couldn't stop the run")(error)
  }
}

/** The messages being taken back, and whether this Gateway can do it at all. */
export const useTakingBack = scopedStore<{ runs: Record<string, true | undefined>; cannot: boolean }>(() => ({ runs: {}, cannot: false }))
/** Answers whether it was taken back. */
export async function takeBack(bot: Bot, run: Run): Promise<boolean> {
  if (useTakingBack.getState().runs[run.id]) return false
  const same = samePerson()
  const mark = (on: true | undefined) => useTakingBack.setState(({ runs }) => ({ runs: { ...runs, [run.id]: on } }))
  mark(true)
  try {
    await call('bots.takeBack', { bot: bot.id, run: run.id })
    if (!same()) return false
    changeRuns(bot.id, (runs) => runs.map((one) => (one.id === run.id ? { ...one, status: 'cancelled' } : one)))
    return true
  } catch (error) {
    if (!same()) return false
    const status = answeredWith(error)
    if (status === 409) notify("The run already started, so the message wasn't cancelled.")
    else if (status === 404 || status === 405 || status === 501) {
      useTakingBack.setState({ cannot: true })
      notify("This message can't be cancelled here.")
    } else failed("Couldn't cancel the message")(error)
    return false
  } finally {
    if (same()) {
      mark(undefined)
      chatRead(bot.id)
    }
  }
}

/** The waiting events being skipped, by the first run of them. */
export const useSkipping = scopedStore<Record<string, true | undefined>>(() => ({}))
export async function skipEvents(bot: string, run: string) {
  if (useSkipping.getState()[run]) return
  const same = samePerson()
  useSkipping.setState({ [run]: true })
  await call('bots.skip', { bot, run }).catch((error: unknown) => same() && failed("Couldn't skip these events")(error))
  if (!same()) return
  await queryClient.invalidateQueries({ queryKey: chatKey(bot) })
  if (same()) useSkipping.setState({ [run]: undefined })
}

export const mayStartFresh = (bot: string) => {
  const { id, runs, conversation } = chatNow(bot)
  return !!id && !!runs && canStartFresh(runs, conversation) && !runs.some((run) => useSkipping.getState()[run.id] || (live(run) && useStopping.getState()[run.id]))
}
export async function startFresh(bot: Bot) {
  const { id } = chatNow(bot.id)
  if (!id || !mayStartFresh(bot.id)) return
  await call('bots.fresh', { bot: bot.id, chat: id })
  chatRead(bot.id)
}

/** The key of a message that got no answer: sent again with the same words, it is the same message, and starts one run. */
const unanswered = new Map<string, { text: string; key: string }>()
export async function sendTo(bot: string, chat: string, text: string) {
  const same = samePerson()
  const before = unanswered.get(bot)
  const key = before?.text === text ? before.key : crypto.randomUUID()
  unanswered.set(bot, { text, key })
  try {
    const run = await call('bots.send', { bot, chat, text, key })
    unanswered.delete(bot)
    if (!same()) return
    if (run) changeRuns(bot, (runs) => (runs.some(({ id }) => id === run.id) ? runs : [run, ...runs]))
    chatRead(bot)
    runsChanged(bot)
    const current = queryClient.getQueryData<Bot>(['bot', bot])
    if (current && needsComputer(current)) startBots(false)
  } catch (error) {
    // Gateway said no: nothing began, and the next try is a new message.
    const status = answeredWith(error) ?? 0
    if (status >= 400 && status < 500) unanswered.delete(bot)
    throw error
  }
}
