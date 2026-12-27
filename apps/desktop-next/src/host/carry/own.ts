import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { CallError } from '@shared/nexus-kit/protocol/client'
import { newIdempotencyKey } from '@shared/nexus-kit/idempotency-key'
import type { LocalService } from '../local'
import { log } from '../log'

// A session that came over (./copy.ts) works in the folder that the installed app made, and only borrows it: Delete
// leaves it alone. Once an update has replaced that app, nobody else would ever delete these folders. Then the engine
// makes them the sessions' own, and Delete asks about them as about every other. It has no way back, so `replaced` must
// be certain. In every other case nothing is called, and the folders stay borrowed.
//
// Nothing from ./copy.ts here: the bundler would take what both use out of the worker's one file.

interface Way {
  from: string | null
  to: string
  /** This build is one that is installed over the other app, and that app is not there any more. */
  replaced: boolean
  engine: Pick<LocalService, 'offers' | 'ask'>
}

const AT_ONCE = 200
let under: Promise<void> | undefined

/** Never fails. What it could not do, it does when the engine is there the next time. */
export const ownFolders = (way: Way): Promise<void> => (under ??= run(way).catch((error: Error) => log('warn', `folders of the installed app: ${error.message}`)).finally(() => (under = undefined)))

async function run({ from, to, replaced, engine }: Way) {
  if (!replaced || !from || !engine.offers('ownWorktrees')) return
  const all = borrowing(from, to)
  let owned = 0
  const left: string[] = []
  for (let at = 0; at < all.length; at += AT_ONCE) {
    try {
      const said = await engine.ask('ownSessionWorktrees', { otherData: from, sessions: all.slice(at, at + AT_ONCE), idempotencyKey: newIdempotencyKey() })
      note(to, said.owned)
      owned += said.owned.length
      left.push(...said.left.map(({ what }) => what))
    } catch (error) {
      if (!(error instanceof CallError) || error.code !== 'other_app_running') throw error
      // It may still have agents at work. It goes by itself when they are done, and nobody here stops it.
      return log('info', 'folders of the installed app: it still runs, so they stay as they are')
    }
  }
  if (all.length) log('info', `folders of the installed app: ${owned} are the sessions' own, left: ${left.join(', ') || 'none'}`)
}

/** The sessions in a folder of the other app that is not known to be their own. None when that app was used after others became so. */
function borrowing(from: string, to: string): { session: string; was: string }[] {
  const [here, there] = [to, from].map((folder) => join(folder, 'workbench.sqlite3')) as [string, string]
  if (!existsSync(here) || !existsSync(there)) return []
  return reading(here, (db) => {
    if (!db.prepare("select 1 from pragma_table_info('electron_carried') where name = 'owned'").get()) return []
    const { since } = db.prepare('select min(owned) as since from electron_carried').get() as { since: number | null }
    if (since !== null && reading(there, (old) => (old.prepare('select max(updated_at) as last from threads').get() as { last: number | null }).last ?? 0) > since) {
      log('warn', 'folders of the installed app: it was used after this app took its place, so they stay as they are')
      return []
    }
    return db
      .prepare(
        `select m.id as session, c.id as was from electron_carried c join threads m on m.id = c.here
         where c.kind = 'session' and c.home = ? and c.owned is null and json_valid(m.worktree) and json_extract(m.worktree, '$.path') = c.folder`,
      )
      .all(from) as { session: string; was: string }[]
  })
}

function reading<T>(store: string, read: (db: DatabaseSync) => T): T {
  const db = new DatabaseSync(store, { readOnly: true })
  try {
    db.exec('pragma busy_timeout = 5000')
    return read(db)
  } finally {
    db.close()
  }
}

/** Else the next start would mark them as borrowed again (`#markAgain`). */
function note(to: string, sessions: string[]) {
  const db = new DatabaseSync(join(to, 'workbench.sqlite3'))
  try {
    db.exec('pragma busy_timeout = 5000')
    db.prepare("update electron_carried set owned = ? where kind = 'session' and here in (select value from json_each(?))").run(Date.now(), JSON.stringify(sessions))
  } finally {
    db.close()
  }
}
