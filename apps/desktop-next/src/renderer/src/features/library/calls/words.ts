import type { Said } from '@shared/rest/pageCalls'

// What a page's code may ask, checked before anything goes out. The names and the codes are an agreement with the
// script that the pages host puts in each page (`window.nexus`): pages that exist depend on them.

/** Why a page got no answer. Its code reads the code; whoever wrote the page reads the words. */
const WHY = {
  bad_request: 'Nexus could not read this call.',
  unknown_method: 'Nexus has no such call.',
  busy: 'This page has too many calls open. Wait until one is done.',
  signed_out: 'The reader has to sign in to Nexus first.',
  denied: "The reader didn't let this page use AI.",
  cancelled: "The reader didn't let this page save data that others see.",
  preview: 'This works in a saved version. This page has changes that are not saved yet.',
  refused: "The reader's organization doesn't allow it.",
  limit: 'The reader has reached a limit. Try again later.',
  failed: "Nexus couldn't do it.",
  unavailable: 'This page has to be open in Nexus, by somebody who is signed in and may read it.',
  file_not_found: 'The page has no file with this name.',
  page_storage_full: 'The page keeps as much as it can (20 MB). Delete something first.',
  page_storage_value_too_large: 'One value can have 5 MB at the most.',
  page_storage_value_invalid: 'A value is text, without the character NUL.',
  page_storage_key_invalid: 'A key has 1 to 200 characters, and no space, slash or quote.',
  page_query_not_found: 'The page has no query with this name.',
  page_query_pending: "The page's owner has to approve this query first.",
  page_query_failed: "The query failed, and there are no rows from before.",
  page_query_unconfigured: "This Nexus can't reach the database of this query.",
  page_queries_off: 'Live data is off for this organization.',
  page_query_params_invalid: 'The query needs a value of the right type for each of its parameters.',
  page_query_unavailable: 'The database of this query is no longer shared with the page.',
}
export type Code = keyof typeof WHY

export class No extends Error {
  constructor(
    readonly code: Code,
    words: string = WHY[code],
  ) {
    super(words)
  }
}
const unreadable = (how: string) => new No('bad_request', how)

type Named = Record<string, unknown>
const isNamed = (value: unknown): value is Named => typeof value === 'object' && value !== null && !Array.isArray(value)
/** With these names and no others: a page that spells one wrong hears of it. */
const hasOnly = (value: Named, names: readonly string[]) => Object.keys(value).every((name) => names.includes(name))
/** Letters as a person counts them, not as JavaScript does. */
const isName = (value: unknown, most: number): value is string => typeof value === 'string' && value !== '' && [...value].length <= most
/** In an address these two would lead to another page's place. */
const climbs = (name: string) => name === '.' || name === '..'

export interface Call {
  id: string | number
  method: string
  params: unknown
}
/** Undefined: this is no call, so nobody waits for an answer. */
export function callOf(said: unknown): Call | undefined {
  if (!isNamed(said) || said.nexus !== 1 || typeof said.method !== 'string') return undefined
  const { id, method, params } = said
  return Number.isSafeInteger(id) || isName(id, 64) ? { id: id as string | number, method, params } : undefined
}

export const MOST = { messages: 50, letters: 50_000, tokens: 4_096, keys: 10_000 }
export function questionOf(params: unknown): { messages: Said[]; maxTokens: number } {
  const no = () => unreadable('Pass a prompt, or { messages: [{ role, content }], maxTokens? }.')
  const asked = typeof params === 'string' ? { messages: [{ role: 'user', content: params }] } : params
  if (!isNamed(asked) || !hasOnly(asked, ['messages', 'maxTokens'])) throw no()
  const { messages, maxTokens = 1_024 } = asked
  if (!Array.isArray(messages) || !messages.length || messages.length > MOST.messages) throw no()
  if (!Number.isInteger(maxTokens) || (maxTokens as number) < 1 || (maxTokens as number) > MOST.tokens) throw no()
  const all = messages.map((one: unknown): Said => {
    if (!isNamed(one) || !hasOnly(one, ['role', 'content']) || typeof one.content !== 'string' || !['system', 'user', 'assistant'].includes(one.role as string)) throw no()
    return { role: one.role as Said['role'], content: one.content }
  })
  const letters = all.reduce((sum, { content }) => sum + content.length, 0)
  if (!letters || letters > MOST.letters) throw no()
  return { messages: all, maxTokens: maxTokens as number }
}

export type Stored = { does: 'get' | 'delete'; key: string; shared: boolean } | { does: 'set'; key: string; value: string; shared: boolean } | { does: 'list'; prefix: string; shared: boolean }
/** `does`: what comes after `storage.` */
export function storedOf(does: Stored['does'], params: unknown): Stored {
  const no = () => unreadable('Pass a key, a text to set, and last nothing, true or { shared: true }.')
  if (!isNamed(params) || !hasOnly(params, does === 'list' ? ['prefix', 'options'] : does === 'set' ? ['key', 'value', 'options'] : ['key', 'options'])) throw no()
  const { key, prefix = '', value, options } = params
  // A plain `true` is how other apps with pages like these say it.
  const said = isNamed(options) && hasOnly(options, ['shared']) ? options.shared : options
  if (said !== undefined && typeof said !== 'boolean') throw no()
  const shared = said === true
  if (does === 'list') {
    if (prefix !== '' && !isName(prefix, 200)) throw no()
    return { does, prefix: prefix as string, shared }
  }
  if (!isName(key, 200) || climbs(key)) throw no()
  if (does !== 'set') return { does, key, shared }
  if (typeof value !== 'string') throw no()
  return { does, key, value, shared }
}

/** `text`: as text, whatever kind of file it is. */
export function fileOf(params: unknown): { name: string; text: boolean } {
  const no = () => unreadable("Pass a file's name, and nothing else or { encoding: 'utf8' }.")
  if (!isNamed(params) || !hasOnly(params, ['name', 'options'])) throw no()
  const { name, options } = params
  if (!isName(name, 200) || name.includes('/') || climbs(name)) throw no()
  if (isNamed(options) && !hasOnly(options, ['encoding'])) throw no()
  const encoding = (isNamed(options) ? options.encoding : options) ?? undefined
  if (encoding !== undefined && !(typeof encoding === 'string' && /^utf-?8$/i.test(encoding))) throw no()
  return { name, text: encoding !== undefined }
}

export function queryOf(params: unknown): { name: string; values?: Named } {
  const no = () => unreadable("Pass a query's name, and nothing else or its values by name.")
  if (!isNamed(params) || !hasOnly(params, ['name', 'params'])) throw no()
  const { name, params: values } = params
  if (typeof name !== 'string' || !/^[a-z][a-z0-9_]{0,62}$/.test(name)) throw no()
  if (values === undefined || values === null) return { name }
  if (!isNamed(values)) throw no()
  return { name, values }
}

/** What the page may know of a refusal. Nexus's own words are for the person, never for the page. */
export function whyOf(error: unknown, about: 'ai' | 'storage' | 'query'): No {
  if (error instanceof No) return error
  const { status, code } = (error ?? {}) as { status?: unknown; code?: unknown }
  if (about === 'ai') return new No(status === 401 ? 'signed_out' : status === 403 ? 'refused' : status === 402 || status === 429 ? 'limit' : 'failed')
  if (code === 'page_file_not_found') return new No('file_not_found')
  if (typeof code === 'string' && code in WHY && code.startsWith(about === 'query' ? 'page_quer' : 'page_storage_')) return new No(code as Code)
  if (about === 'query' && (status === 403 || status === 409)) return new No('page_query_unavailable')
  return new No(status === 401 || status === 403 || status === 404 ? 'unavailable' : status === 429 ? 'limit' : 'failed')
}
