import { app } from 'electron'
import { createHash } from 'node:crypto'
import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { log } from '../log'
import { person } from '../news'
import { webUrl } from '../security'

// Which pages each session's Browser had, so that they come back after a restart: their addresses and nothing else.
// What a website keeps is in its own store (partition.ts), and a yes for the agent is never kept. One file for each
// person.

export interface SavedPages {
  urls: string[]
  /** The one on screen. */
  active: number
}
/** The sessions whose pages changed last. */
const MOST = 200

const file = (who: string) => join(app.getPath('userData'), 'web-tabs', `${createHash('sha256').update(who).digest('hex').slice(0, 32)}.json`)

/** What the file says, whatever is in it. */
export function readPages(text: string): Map<string, SavedPages> {
  let all: unknown
  try {
    all = JSON.parse(text)
  } catch {
    return new Map()
  }
  return new Map(
    (Array.isArray(all) ? all : []).flatMap((one): [string, SavedPages][] => {
      const [session, pages] = Array.isArray(one) ? one : []
      if (typeof session !== 'string' || !Array.isArray((pages as SavedPages | undefined)?.urls)) return []
      const { urls, active } = pages as SavedPages
      const good = urls.flatMap((url) => webUrl(url) ?? []).slice(0, 20)
      return good.length ? [[session, { urls: good, active: Math.max(0, good.indexOf(webUrl(urls[active]) ?? '')) }]] : []
    }),
  )
}

/** The files read, by whose they are: a Browser of another organization of the person's still keeps its pages there. */
const read = new Map<string, Map<string, SavedPages>>()
function mine(who = person()) {
  if (!who) return
  let pages = read.get(who)
  if (!pages) {
    let text = ''
    try {
      text = readFileSync(file(who), 'utf8')
    } catch {}
    pages = readPages(text)
    read.set(who, pages)
  }
  return { who, pages }
}

export const savedPages = (session: string) => mine()?.pages.get(session)

/** Keeps the session's pages, in the file of `who`. None: forgets the session. */
export function savePages(session: string, pages: SavedPages | undefined, who = person()) {
  const own = mine(who)
  if (!own || JSON.stringify(own.pages.get(session)) === JSON.stringify(pages)) return
  own.pages.delete(session)
  if (pages) own.pages.set(session, pages)
  const to = file(own.who)
  try {
    mkdirSync(join(app.getPath('userData'), 'web-tabs'), { recursive: true, mode: 0o700 })
    // A crash while writing keeps the old file.
    writeFileSync(`${to}.new`, JSON.stringify([...own.pages].slice(-MOST)), { mode: 0o600 })
    renameSync(`${to}.new`, to)
  } catch (error) {
    log('warn', `the Browser's pages were not saved: ${(error as Error).message}`)
  }
}

/** With everything the websites saved. */
export function forgetPages() {
  const own = mine()
  if (!own) return
  own.pages.clear()
  rmSync(file(own.who), { force: true })
}
