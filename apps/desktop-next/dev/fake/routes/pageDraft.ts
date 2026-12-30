import { createHash } from 'node:crypto'
import { EventStream, part, Refused, type Routes } from '../routes'
import { sheetProblemOf } from '../sheet'
import { boardProblem } from '../whiteboard'
import type { World } from '../world'
import { newPage, pageNow, textOf, typedText, writeText } from './library'

// The shared draft of a page, as Gateway keeps it: it stores and passes on what editors send, and never reads it.

interface Draft {
  parts: { id: number; seed: number; update: string }[]
  next: number
  /** Who listens to the page now. */
  hears: Set<(event: string) => void>
}
const draftOf = (world: World, id: string) => part(world, `draft:${id}`, (): Draft => ({ parts: [], next: 1, hears: new Set() }))
const shaOf = (text: string) => createHash('sha256').update(text).digest('hex')
export const tell = (world: World, id: string, type: string, data: object) => draftOf(world, id).hears.forEach((hear) => hear(`event: ${type}\ndata: ${JSON.stringify({ pageId: id, ...data })}\n\n`))
const versionOf = (world: World, id: string) => {
  const { latestVersion: version, title, format } = pageNow(world, id)
  return { pageId: id, version, title, format, contentSha256: shaOf(textOf(world, id, version)) }
}
/** Larger than Gateway takes in one update. */
const MOST = 256 * 1024 * (4 / 3)

const looked = (world: World, id: string, text: string) => {
  const { format } = pageNow(world, id)
  const bad = format === 'board' ? boardProblem(text) : format === 'sheet' ? sheetProblemOf(text) : undefined
  if (bad) throw new Refused(422, `page_${format}_invalid`, bad)
}
/** A version, by anybody: every editor and reader hears of it. */
export function write(world: World, id: string, text: string) {
  writeText(world, id, text)
  tell(world, id, 'version', versionOf(world, id))
  return versionOf(world, id)
}

async function* news(world: World, id: string) {
  const waiting = [`event: version\ndata: ${JSON.stringify(versionOf(world, id))}\n\n`]
  let wake = () => {}
  const hear = (event: string) => (waiting.push(event), wake())
  const { hears } = draftOf(world, id)
  hears.add(hear)
  try {
    // As Gateway ends a stream now and then; whoever still listens opens another.
    for (const end = Date.now() + 5 * 60_000; Date.now() < end; ) {
      while (waiting.length) yield waiting.shift()!
      await new Promise<void>((go) => {
        const timer = setTimeout(go, 15_000)
        wake = () => (clearTimeout(timer), go())
      })
      if (!waiting.length) yield ': keep-alive\n\n'
    }
  } finally {
    hears.delete(hear)
  }
}

export default {
  'POST /v1/pages': ({ world, body }) => {
    const { title, format = 'html', content } = body as { title?: string; format?: string; content?: string }
    if (!title?.trim() || title.length > 120 || !content?.trim()) throw new Refused(400, 'invalid_request', 'A page needs a title and content.')
    if (content.includes('refuse me')) throw new Refused(422, 'page_blocked', 'It has something that looks like a password.')
    const bad = format === 'board' ? boardProblem(content) : format === 'sheet' ? sheetProblemOf(content) : undefined
    if (bad) throw new Refused(422, `page_${format}_invalid`, bad)
    const id = newPage(world, title, format)
    return { page: { id, title }, version: write(world, id, content) }
  },
  'GET /v1/pages/:id/doc': ({ world, params }) => {
    pageNow(world, params.id!)
    const { parts } = draftOf(world, params.id!)
    return parts.length ? { seed: parts[0]!.seed, last: parts.at(-1)!.id, updates: parts.map(({ update }) => update) } : { updates: [] }
  },
  'POST /v1/pages/:id/doc': ({ world, params, body }) => {
    const id = params.id!
    const { latestVersion } = pageNow(world, id)
    const draft = draftOf(world, id)
    const { awareness, seed, update, snapshot, upTo } = body as { awareness?: string; seed?: number; update?: string; snapshot?: boolean; upTo?: number }
    if (awareness) return void tell(world, id, 'awareness', { update: awareness })
    if (!seed || seed > latestVersion || !update || !/^[\w-]+$/.test(update)) throw new Refused(400, 'invalid_request', 'This is no update of a draft.')
    if (!snapshot && update.length > MOST) throw new Refused(413, 'page_doc_too_large', 'This update is too large.')
    const now = draft.parts[0]?.seed
    if (now !== undefined && seed < now) throw new Refused(409, 'page_doc_stale', 'This draft started over.', { nexus: { seed: now } })
    draft.parts = draft.parts.filter((one) => one.seed === seed && !(snapshot && upTo !== undefined && one.id <= upTo))
    const made = { id: draft.next++, seed, update }
    draft.parts.push(made)
    if (!snapshot) tell(world, id, 'doc', made)
    return { id: made.id, seed }
  },
  'GET /v1/pages/:id/events': ({ world, params }) => (pageNow(world, params.id!), new EventStream(news(world, params.id!))),
  'PUT /v1/pages/:id/preview': ({ world, params, body }) => {
    const { baseVersion, content } = body as { baseVersion: number; content: string }
    if (baseVersion !== pageNow(world, params.id!).latestVersion) throw new Refused(409, 'page_version_conflict', 'The page has a newer version.')
    looked(world, params.id!, content)
    typedText(world, params.id!, content)
    const said = { version: baseVersion, contentSha256: shaOf(content) }
    tell(world, params.id!, 'preview', said)
    return said
  },
  'GET /v1/pages/:id/versions/latest': ({ world, params }) => versionOf(world, params.id!),
  'POST /v1/pages/:id/versions': ({ world, params, body }) => {
    const id = params.id!
    const { content, baseVersion } = body as { content?: string; baseVersion?: number }
    const { latestVersion, title } = pageNow(world, id)
    if (typeof content !== 'string' || !content.trim()) throw new Refused(400, 'invalid_request', 'A page needs content.')
    if (content.includes('refuse me')) throw new Refused(422, 'page_blocked', 'It has something that looks like a password.')
    if (baseVersion !== undefined && baseVersion !== latestVersion) throw new Refused(409, 'page_version_conflict', 'The page has a newer version.', { latestVersion })
    looked(world, id, content)
    return { page: { id, title }, version: write(world, id, content) }
  },
} satisfies Routes
