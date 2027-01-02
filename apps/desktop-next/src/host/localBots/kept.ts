import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { configDir } from '../paths'

// What this computer keeps of its local bots, by person: the one session of each bot, where each turn is in it, and the
// turn it holds now. It keeps no words of any message: those are in the engine's session.

export type Ended = 'done' | 'failed' | 'stopped'

/** The bot as a claim names it. */
export interface ClaimBot {
  id: string
  name?: string
  agent?: string
  model?: string
  effort?: string
}

/** A turn this app holds a lease on. */
export interface Held {
  run: string
  /** The lease's token. It stops counting when the turn ends. */
  token: string
  leaseUntilMs: number
  bot: ClaimBot
  inputId: string
  generation: number
  /** The turn opens a new conversation. */
  opening: boolean
  prompt: string
  /** This computer claimed the turn before, and may have started it. */
  resumed?: boolean
  /** The server heard `turnStart`: the turn is never given to another computer. */
  began?: boolean
  /** The engine's session and turn, once it took the message. `start`: the seq of its first event. */
  session?: string
  turn?: string
  start?: number
  /** The server heard `user`: the engine has the message. */
  told?: boolean
  /** How it ended, until the server heard `turnEnd`. */
  ended?: { status: Ended; reason?: string }
}

/** Where a turn is in its bot's session, by event seq. No `end`: it runs, or this app closed before it ended. */
export interface TurnPlace {
  start: number
  end?: number
}
export interface BotSession {
  session: string
  generation: number
  turns: Record<string, TurnPlace>
}
export interface Book {
  held?: Held
  bots: Record<string, BotSession>
}
export interface Store {
  read(scope: string): Book
  write(scope: string, book: Book): void
}

/** People of this computer whose bots are remembered. */
const PEOPLE = 5
/** Turns of one bot whose place is remembered. */
const TURNS = 200

export const emptyBook = (): Book => ({ bots: {} })

/** Keeps the newest `TURNS` places of a bot. */
export function withTurn(book: Book, bot: string, session: string, generation: number, run: string, place: TurnPlace): Book {
  const was = book.bots[bot]
  const turns = was && was.session === session ? was.turns : {}
  const all = Object.entries({ ...turns, [run]: { ...turns[run], ...place } }).slice(-TURNS)
  return { ...book, bots: { ...book.bots, [bot]: { session, generation, turns: Object.fromEntries(all) } } }
}

export function fileStore(file = () => join(configDir(), 'local-bots.json')): Store {
  const readAll = (): Record<string, Book> => {
    try {
      const all = JSON.parse(readFileSync(file(), 'utf8')) as unknown
      return all && typeof all === 'object' ? (all as Record<string, Book>) : {}
    } catch {
      return {}
    }
  }
  return {
    read: (scope) => {
      const book = readAll()[scope]
      return book && typeof book.bots === 'object' ? book : emptyBook()
    },
    write(scope, book) {
      const { [scope]: _was, ...others } = readAll()
      const next = Object.fromEntries([...Object.entries(others), [scope, book]].slice(-PEOPLE))
      const path = file()
      mkdirSync(configDir(), { recursive: true, mode: 0o700 })
      // Whole or not at all: a lease's token is in it.
      writeFileSync(`${path}.new`, JSON.stringify(next), { mode: 0o600 })
      renameSync(`${path}.new`, path)
    },
  }
}

export function memoryStore(): Store & { all: Record<string, Book> } {
  const all: Record<string, Book> = {}
  return { all, read: (scope) => structuredClone(all[scope] ?? emptyBook()), write: (scope, book) => void (all[scope] = structuredClone(book)) }
}
