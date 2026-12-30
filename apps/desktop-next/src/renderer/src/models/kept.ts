import { create, type StoreApi, type UseBoundStore } from 'zustand'
import { forget, keysUnder, onOtherWindow, readJson, writeJson } from '@/services/persist'
import { beforeLeaving, type Unkept } from '@/services/leaving'
import { call } from '@/services/platform'
import type { AuthState } from '@shared/contract'
import { OUT, scopeKey, useAccount, WITHOUT } from './account'
import { isPrivate } from './incognito'
import { onScopeReset } from './scope'

// What this device keeps for one person in one organization: drafts, unsent messages, the sidebar's arrangement, what
// is open beside a session. Each entry is a key of its own in the storage, so windows (tabs, on the web) never write
// over each other's entries, and each hears at once what another changed. Another person or organization has entries
// of their own. While nobody is known, entries live in memory only. The words among them are the person's once the app
// knows who opened it.
//
// Never a token, and no message text but the person's own unsent words.

interface Options<T> {
  /** The person's own words. They are written a moment later, not at each key, and only where an administrator lets the app keep them (`AllowLocalCache`). */
  words?: boolean
  /** The session an entry is about. When the person deletes that session, the entry goes too. */
  session?(id: string, value: T): string | undefined
  /** It is about one sign-in, and does not come along when somebody without an account signs in. */
  stays?: boolean
  /** By entry, where earlier versions kept it for the whole device. It goes to the first person known here, once. */
  was?: Readonly<Record<string, string>>
}

type Entries<T> = Readonly<Record<string, T | undefined>>
export type Kept<T> = UseBoundStore<StoreApi<Entries<T>>> & {
  /** Keeps `value` as the entry `id`. Undefined drops the entry. Never `setState`: that stays in this window. */
  put(id: string, value: T | undefined): void
  /** Many at once: the views draw one time. */
  putAll(entries: Entries<T>): void
}

interface Store extends Kept<unknown> {
  options: Options<unknown>
}
const stores = new Map<string, Store>()

/** For an entry whose id is its session's. */
export const bySession = (id: string) => id

/** Whose entries the stores hold. */
let scope = scopeKey()
/** The folder of `name`, or undefined while nobody is known. */
const folder = (name: string) => (scope === undefined ? undefined : `kept/${encodeURIComponent(scope)}/${name}/`)

// One enumeration per scope, also for stores imported later. Each store takes its keys only once.
function index() {
  const groups = new Map<string, Set<string>>()
  if (scope !== undefined) {
    for (const key of keysUnder('kept/' + encodeURIComponent(scope) + '/')) {
      const slash = key.indexOf('/')
      if (slash < 0) continue
      const name = key.slice(0, slash)
      if (!groups.has(name)) groups.set(name, new Set())
      groups.get(name)!.add(key.slice(slash + 1))
    }
  }
  return groups
}
let indexed = index()

function read(name: string, { was = {}, words }: Pick<Options<unknown>, 'was' | 'words'>): Record<string, unknown> {
  const at = folder(name)
  if (at === undefined) return {}
  const ids = indexed.get(name) ?? new Set<string>()
  // Until the policy arrives, keep even unreadable keys so they can be erased.
  if (!words || allowed) indexed.delete(name)
  // Signed out is nobody: the entry waits for a person.
  if (scope !== OUT)
    for (const [id, key] of Object.entries(was)) {
      const value = readJson<unknown>(key, null)
      if (value === null) continue
      if (readJson<unknown>(at + id, null) !== null || writeJson(at + id, value)) {
        ids.add(id)
        forget(key)
      }
    }
  return Object.fromEntries([...ids].flatMap((id) => {
    const value = readJson<unknown>(at + id, null)
    return value === null ? [] : [[id, value]]
  }))
}

export function kept<T>(name: string, options: Options<T> = {}): Kept<T> {
  if (stores.has(name)) throw new Error(`Two parts keep "${name}".`)
  const store: Store = Object.assign(create<Entries<unknown>>(() => read(name, options)), {
    options: options as Options<unknown>,
    put: (id: string, value: unknown) => store.putAll({ [id]: value }),
    putAll(entries: Entries<unknown>) {
      take(store, entries)
      const at = folder(name)
      if (at === undefined) return
      // An incognito entry stays in this window: what an earlier write left of it goes.
      const quiet = (id: string, value: unknown) => !!options.words && value !== undefined && isPrivate(id, options.session?.(id, value as T), value)
      for (const [id, value] of Object.entries(entries)) waiting.set(at + id, { value: quiet(id, value) ? undefined : value, words: !!options.words })
      if (!options.words) return flushKept()
      void ask()
      // Not after a pause but while the person types too: a kill then takes no more than the last moment.
      timer ??= setTimeout(flushKept, 400)
    },
  })
  stores.set(name, store)
  if (options.words && allowed === false) applyPolicy(name, store)
  return store as unknown as Kept<T>
}

/** Puts entries in the window's copy. */
function take(store: Store, entries: Entries<unknown>) {
  const next = { ...store.getState(), ...entries }
  for (const [id, value] of Object.entries(entries)) if (value === undefined) delete next[id]
  store.setState(next, true)
}

const waiting = new Map<string, { value: unknown; words: boolean }>()
let timer: ReturnType<typeof setTimeout> | undefined

/** Writes what waits, now. */
export function flushKept() {
  clearTimeout(timer)
  timer = undefined
  let any = false
  for (const [key, { value, words }] of waiting) {
    // Nobody said yet whether words may be kept here.
    if (words && allowed === undefined) continue
    waiting.delete(key)
    any = true
    unwritten.delete(key)
    if (words) wroteWords.set(key, Date.now())
    if (value === undefined || (words && !allowed)) forget(key)
    else {
      const written = writeJson(key, value)
      if (words) full = !written
      if (words && !written) unwritten.set(key, value)
    }
  }
  if (any) toDisk()
}
/** When this window last wrote the person's words, by key. */
const wroteWords = new Map<string, number>()
/**
 * This long after that, the window the person is in keeps its own words over another window's. That window can write an
 * older copy before it heard of the newer one, and the letters typed in between would be gone.
 */
const STILL_TYPING = 1_000
const typingHere = (key: string) => Date.now() - (wroteWords.get(key) ?? -Infinity) < STILL_TYPING && typeof document !== 'undefined' && document.hasFocus()

let resting = false
let more = false
/** The storage's writes reach the disk now, at most twice a second. */
function toDisk() {
  if (resting) return void (more = true)
  resting = true
  void Promise.resolve().then(() => call('app.keepStorage')).catch(() => {})
  setTimeout(() => {
    resting = false
    if (more) toDisk()
    more = false
  }, 500)
}
if (typeof window !== 'undefined') window.addEventListener('pagehide', flushKept)

/** Whether this device may keep the person's words. Undefined until the app says. */
let allowed: boolean | undefined
/** The last words did not fit in the storage. */
let full = false
/** Whether the words typed now would be there after a reload. */
export const wordsLast = () => allowed === true && scope !== undefined && !full
/** The words that did not fit, by their key. Only this window has them. */
const unwritten = new Map<string, unknown>()
/** Whether the entry `id` of `name` would be there after a reload. */
export const isWritten = (name: string, id: string) => {
  const at = folder(name)
  return at !== undefined && allowed === true && !waiting.has(at + id) && !unwritten.has(at + id)
}
let asked: Promise<void> | undefined
/** Once, the first time it matters: the platform has started by then. */
function ask() {
  asked ??= Promise.resolve()
    .then(() => call('app.info'))
    .then(
      ({ localSaving }) => {
        allowed = localSaving !== false
        for (const [name, store] of stores) if (store.options.words) applyPolicy(name, store)
        flushKept()
      },
      () => void (asked = undefined),
    )
  return asked
}
/** Whether this device may keep the person's own things, such as the bytes of a file they attached. */
export const mayKeep = () => ask().then(() => allowed === true)
/** What an earlier run kept goes too. This window still has it. */
function applyPolicy(name: string, store: Store) {
  const at = folder(name)
  if (!allowed && at) {
    const ids = indexed.get(name) ?? new Set<string>()
    for (const id of Object.keys(store.getState())) ids.add(id)
    for (const id of ids) forget(at + id)
  }
  indexed.delete(name)
}

/**
 * Somebody without an account signed in: what they kept here is theirs now. An entry that they have already stays as
 * it is. Their unsent words move, so that none of them can go out twice; the rest is also there without the account.
 */
function carryOver(to: string) {
  for (const [name, { options }] of stores) {
    if (options.stays) continue
    const [from, into] = [WITHOUT, to].map((one) => `kept/${encodeURIComponent(one)}/${name}/`) as [string, string]
    const has = new Set(keysUnder(into))
    for (const id of keysUnder(from)) {
      const value = has.has(id) ? null : readJson<unknown>(from + id, null)
      if (value !== null && writeJson(into + id, value) && options.words) forget(from + id)
    }
  }
}

/** What was typed before the app knew who types, with what they had. Neither takes the other's place. */
function both(had: unknown, typed: unknown): unknown {
  if (typeof had === 'string' && typeof typed === 'string') return had.trim() && typed !== had ? `${had}\n\n${typed}` : typed
  return Array.isArray(had) && Array.isArray(typed) ? [...(had as unknown[]), ...(typed as unknown[])] : typed
}

/** Words typed before the app found that nobody is signed in. In this window's memory only, and for one person only. */
let early: Map<string, Entries<unknown>> | undefined
/** Who was signed in here last: `[gateway, user]`. */
const LAST_PERSON = 'last-person'

/** They are given to whoever signs in next only when that is the person who was signed in here last: those are the ones who
 *  open the app and type. Anybody else gets nothing of them, and neither does a later sign-in. */
function earlyFor(auth: AuthState): Map<string, Entries<unknown>> | undefined {
  if (auth.status !== 'signed-in' || !auth.account.user) return undefined
  const who = JSON.stringify([auth.account.gateway, auth.account.user])
  const theirs = JSON.stringify(readJson<unknown>(LAST_PERSON, null)) === who ? early : undefined
  if (JSON.stringify(readJson<unknown>(LAST_PERSON, null)) !== who) writeJson(LAST_PERSON, JSON.parse(who))
  return theirs
}

/** The words of an entry, to show them. */
function wordsIn(value: unknown): string {
  if (typeof value === 'string') return value
  if (Array.isArray(value)) return value.map(wordsIn).filter(Boolean).join('\n\n')
  const text = (value as { text?: unknown } | null)?.text
  return typeof text === 'string' ? text : ''
}
beforeLeaving(async () => {
  flushKept()
  await mayKeep()
  // Room can have come since.
  for (const [key, value] of [...unwritten]) if (writeJson(key, value)) unwritten.delete(key)
  // While nobody is known, and where the browser may keep nothing, all of them are only here.
  const only = scope === undefined || !allowed ? [...stores.values()].flatMap(({ options, getState }) => (options.words ? Object.values(getState()) : [])) : [...unwritten.values()]
  return only.flatMap((value): Unkept[] => (wordsIn(value).trim() ? [{ name: 'An unsent message', text: wordsIn(value) }] : []))
})

onScopeReset((first) => {
  const { auth } = useAccount.getState()
  // They signed out on the website, which has the browser forget them (services/forgetPerson.ts).
  if (auth.status === 'signed-out' && auth.leaves) waiting.clear()
  flushKept()
  const was = scope
  scope = scopeKey()
  if (scope !== was) unwritten.clear()
  if (was === WITHOUT && scope !== undefined && auth.status === 'signed-in') carryOver(scope)
  indexed = index()
  // A start that finds nobody signed in shows the sign-in, and whoever comes then may be another person: `earlyFor`.
  const theirs = first && was === undefined && scope !== undefined && (auth.status === 'signed-in' || scope === WITHOUT)
  const held = earlyFor(auth)
  early = first && was === undefined && auth.status === 'signed-out' && !auth.none ? new Map([...stores].flatMap(([name, store]) => (store.options.words ? [[name, store.getState()] as const] : []))) : undefined
  for (const [name, store] of stores) {
    const typed = !store.options.words ? {} : theirs ? store.getState() : (held?.get(name) ?? {})
    const entries = read(name, store.options)
    // One draw, and never one without the words: the box would show it empty.
    const more = Object.fromEntries(Object.entries(typed).flatMap(([id, one]) => (one === undefined ? [] : [[id, both(entries[id], one)]])))
    store.setState({ ...entries, ...more }, true)
    if (Object.keys(more).length) store.putAll(more)
    if (store.options.words && allowed === false) applyPolicy(name, store)
    if (store.options.words) void ask()
  }
})

onOtherWindow((key) => {
  // What this window is about to write is newer.
  if (waiting.has(key)) return
  unwritten.delete(key)
  const prefix = scope === undefined ? undefined : 'kept/' + encodeURIComponent(scope) + '/'
  if (prefix && key.startsWith(prefix)) {
    const slash = key.indexOf('/', prefix.length)
    const name = key.slice(prefix.length, slash)
    if (slash >= 0 && !stores.has(name)) {
      if (!indexed.has(name)) indexed.set(name, new Set())
      indexed.get(name)!.add(key.slice(slash + 1))
    }
  }
  for (const [name, store] of stores) {
    const at = folder(name)
    if (at === undefined || !key.startsWith(at)) continue
    const id = key.slice(at.length)
    if (!typingHere(key)) take(store, { [id]: readJson<unknown>(key, null) ?? undefined })
    // Only one window has the person, so two never write back at each other.
    else if (store.getState()[id] === undefined) forget(key)
    else writeJson(key, store.getState()[id])
  }
})

/**
 * The person deleted `session` here: all that this device keeps about it for them goes. Nothing else drops an entry.
 * That a server does not know a session, or that no list has it, is no reason: it can be out of reach for a while, and
 * words that are gone do not come back. An entry that stays costs next to nothing.
 */
export function dropAbout(session: string) {
  for (const store of stores.values()) {
    const about = Object.entries(store.getState()).filter(([id, value]) => value !== undefined && store.options.session?.(id, value) === session)
    if (about.length) store.putAll(Object.fromEntries(about.map(([id]) => [id, undefined])))
  }
  flushKept()
}
