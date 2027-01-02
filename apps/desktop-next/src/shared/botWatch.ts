import { type BotAsk, type BotNews, type BotsNews, NO_BOTS } from './botNews'
import { statusOf } from './botStatus'
import type { Bot, NewBotProposal, Proposal, Run } from './rest/bots'

// The person's bots as main needs them while every window is closed: which of them wait on the person, and which
// failed. Gateway has no stream of bots, so the host reads it by the clock (src/host/index.ts). The made-up page of
// `dev:web` runs it too. It never drops what it knew for a read that failed: a bot that waited waits on in the news
// until Gateway says otherwise.

/** How often it looks. */
export const TICK_MS = 30_000
/** A bot that neither works nor waits is read this seldom. */
export const QUIET_MS = 120_000
/** Its setup proposals are read when its newest run changed, or this seldom. */
const SETUP_MS = 10 * 60_000
/** The most bots whose runs one look reads: a company with many bots is read in turns. */
export const READS_PER_LOOK = 12
/** After failed looks it waits longer each time, up to this. */
export const REST_MS = 10 * 60_000
/** Runs that say how a bot is: a queued run waits behind the one that runs. */
const NEWEST = 5

/** Gateway's calls that the watch makes (src/shared/rest/bots.ts). */
export interface BotReads {
  list(): Promise<Bot[]>
  runs(bot: string): Promise<Run[]>
  proposals(bot: string): Promise<Proposal[]>
  newProposals(): Promise<NewBotProposal[]>
}

interface Known {
  runs?: Run[]
  readAt: number
  /** The newest run as it was when its setup was read, and when. */
  setupOf?: string
  setupAt: number
  setup: Proposal[]
}

type Clock = { now(): number; later(run: () => void, ms: number): () => void }
const realClock: Clock = {
  now: () => Date.now(),
  later(run, ms) {
    const timer = setTimeout(run, ms)
    // In the host it must not keep the process alive. A page's timer has no such call.
    ;(timer as { unref?: () => void }).unref?.()
    return () => clearTimeout(timer)
  },
}

export class BotWatch {
  #reads: BotReads | undefined
  #known = new Map<string, Known>()
  #news: BotsNews = NO_BOTS
  #said = ''
  #fails = 0
  #cancel: (() => void) | undefined
  #looking: Promise<void> | undefined
  /** Each person gets a number: a look for the one before tells nothing. */
  #turn = 0

  constructor(
    private readonly tell: (news: BotsNews) => void,
    private readonly warn: (message: string) => void = () => {},
    private readonly clock: Clock = realClock,
  ) {}

  now = () => this.#news

  /** Another person, or nobody (`reads` undefined): what was known goes, and the news says so at once. */
  turnTo(reads: BotReads | undefined) {
    this.#turn++
    this.#cancel?.()
    this.#reads = reads
    this.#known.clear()
    this.#fails = 0
    this.#looking = undefined
    this.#say(NO_BOTS)
    if (reads) void this.look()
  }

  /** After sleep, or a window asked: at once. */
  woke() {
    if (this.#reads) void this.look()
  }

  look(): Promise<void> {
    return (this.#looking ??= this.#look(this.#turn).finally(() => (this.#looking = undefined)))
  }

  async #look(turn: number) {
    const reads = this.#reads
    if (!reads) return
    this.#cancel?.()
    let wait = TICK_MS
    try {
      await this.#read(reads, turn)
      this.#fails = 0
    } catch (error) {
      if (turn !== this.#turn) return
      const { status } = error as { status?: number }
      // Bots are off here, or this person may not read them: nothing waits, and it looks again much later.
      if (status === 403 || status === 404) this.#say({ loaded: true, bots: [] })
      if (this.#fails++ === 0) this.warn(`the bots could not be read${status ? `: ${status}` : ''}`)
      wait = status === 403 || status === 404 ? REST_MS : Math.min(REST_MS, TICK_MS * 2 ** this.#fails)
    }
    if (turn === this.#turn) this.#cancel = this.clock.later(() => void this.look(), wait)
  }

  async #read(reads: BotReads, turn: number) {
    const now = this.clock.now()
    const [bots, proposals] = await Promise.all([reads.list(), reads.newProposals().catch(() => undefined)])
    if (turn !== this.#turn) return
    for (const id of this.#known.keys()) if (!bots.some((bot) => bot.id === id)) this.#known.delete(id)
    const due = bots.filter((bot) => !bot.nexus && this.#due(bot, now)).sort((a, b) => (this.#known.get(a.id)?.readAt ?? 0) - (this.#known.get(b.id)?.readAt ?? 0))
    await Promise.all(due.slice(0, READS_PER_LOOK).map((bot) => this.#readBot(reads, bot, now)))
    if (turn !== this.#turn) return
    // A failed read of the new bots keeps the asks that were known.
    const open = proposals ? proposals.filter(({ state }) => state === 'open') : undefined
    this.#say({ loaded: true, bots: bots.map((bot) => this.#newsOf(bot, open, now)) })
  }

  #due(bot: Bot, now: number) {
    const known = this.#known.get(bot.id)
    if (!known?.runs) return !bot.paused || !known
    const status = statusOf(bot, known.runs, now)
    return status === 'running' || status === 'you' || now - known.readAt >= QUIET_MS
  }

  /** A read that fails keeps what was known of the bot. */
  async #readBot(reads: BotReads, bot: Bot, now: number) {
    const known: Known = this.#known.get(bot.id) ?? { readAt: 0, setupAt: -Infinity, setup: [] }
    this.#known.set(bot.id, known)
    try {
      known.runs = await reads.runs(bot.id)
      known.readAt = now
    } catch {
      return
    }
    const newest = known.runs[0] && `${known.runs[0].id}/${known.runs[0].status}`
    if (newest === known.setupOf && now - known.setupAt < SETUP_MS) return
    try {
      known.setup = await reads.proposals(bot.id)
      known.setupOf = newest
      known.setupAt = now
    } catch {
      // An older Gateway, or a bot whose setup this person can't read.
    }
  }

  #newsOf(bot: Bot, proposals: NewBotProposal[] | undefined, now: number): BotNews {
    const before = this.#news.bots.find(({ id }) => id === bot.id)
    const known = this.#known.get(bot.id)
    const runs = known?.runs
    const company = bot.owner === 'company'
    // Made by a bot: a failed read keeps those that were known.
    const made: BotAsk[] = proposals
      ? proposals.filter(({ from }) => from === bot.id).map(({ id, name }) => ({ id: `new:${id}`, kind: 'proposal', summary: `Proposes a new bot: ${name}` }))
      : (before?.asks.filter(({ id }) => id.startsWith('new:')) ?? [])
    // Its runs were never read: it is as it was.
    if (!runs && !bot.nexus && before) return { ...before, name: bot.name, avatar: bot.avatar, company, status: bot.paused ? 'paused' : before.status, asks: [...before.asks.filter(({ id }) => !id.startsWith('new:')), ...made] }
    const status = bot.nexus ? 'idle' : statusOf(bot, runs, now)
    const newest = runs?.[0]
    const asks: BotAsk[] = []
    if (status === 'you' && newest) asks.push({ id: `run:${newest.id}`, kind: 'decision', summary: newest.outcome ?? '' })
    for (const { id, state, outdated } of known?.setup ?? []) if (state === 'open' && !outdated) asks.push({ id: `setup:${id}`, kind: 'proposal', summary: 'Wants to change its setup' })
    asks.push(...made)
    const error = status === 'failed' ? (newest?.outcome ?? null) : null
    return { id: bot.id, name: bot.name, avatar: bot.avatar, company, status, asks, error }
  }

  #say(news: BotsNews) {
    const words = JSON.stringify(news)
    this.#news = news
    if (words === this.#said) return
    this.#said = words
    this.tell(news)
  }
}

/** The watch's reads through the app's REST calls: the same shapes that the windows get. */
export const restReads = (call: (method: 'bots.list' | 'bots.runs' | 'bots.proposals' | 'bots.newProposals', params: unknown) => Promise<unknown>): BotReads => ({
  list: () => call('bots.list', undefined) as Promise<Bot[]>,
  runs: async (bot) => ((await call('bots.runs', { bot, limit: NEWEST })) as { runs: Run[] }).runs,
  proposals: (bot) => call('bots.proposals', { bot }) as Promise<Proposal[]>,
  newProposals: () => call('bots.newProposals', undefined) as Promise<NewBotProposal[]>,
})
