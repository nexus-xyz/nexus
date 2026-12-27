import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, statSync } from 'node:fs'
import { devNull } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { attachOld } from './copy'
import { asksFirst } from './protected'

// The saved points of a session, from which "Undo" and the changes of each turn come. They are git refs in the person's
// repository, under the session's id. A session that came over (./copy.ts) gets its own names for the same points. The
// names of the other app are read, and never changed or removed: the engine here drops only names under its own ids.
//
// A Mac asks the person before a program may read in Documents and a few other places. Nobody should be asked that because
// the app started, so what is there waits until the person opens a session that works in it.

const POINTS = 'refs/nexus/checkpoints/'
/** A session that rested for longer comes over without its points: each one is a file in the repository. */
const RECENT_MS = 60 * 24 * 60 * 60_000

/** The repository that a folder belongs to: of a worktree, the one it was made from. Undefined too where `skip` says so. */
export function repositoryOf(folder: string, skip: (place: string) => boolean = () => false): string | undefined {
  if (skip(folder)) return undefined
  const git = join(folder, '.git')
  if (!existsSync(git)) return undefined
  if (statSync(git).isDirectory()) return git
  const named = /^gitdir: (.+)$/m.exec(readFileSync(git, 'utf8'))?.[1]
  if (!named) return undefined
  const own = resolve(folder, named.trim())
  if (skip(own)) return undefined
  const common = join(own, 'commondir')
  return existsSync(common) ? resolve(own, readFileSync(common, 'utf8').trim()) : own
}

/** Runs no hook and nothing else that the repository names. */
const git = (repository: string, words: string[], input?: string) =>
  execFileSync('git', [`--git-dir=${repository}`, '-c', `core.hooksPath=${devNull}`, ...words], {
    cwd: dirname(repository),
    input,
    encoding: 'utf8',
    maxBuffer: 256 * 1024 * 1024,
    timeout: 60_000,
    windowsHide: true,
    stdio: ['pipe', 'pipe', 'ignore'],
  })

/**
 * Names what is missing. Safe to stop at any time: the next start goes on. Answers how many. `opened`: only those of this
 * session here, which the person opened. Without it, nothing that a Mac asks about is read.
 */
export function carryPoints(from: string, to: string, { opened, now = Date.now(), skip = opened ? undefined : asksFirst }: { opened?: string; now?: number; skip?: (place: string) => boolean } = {}): number {
  const db = new DatabaseSync(join(to, 'workbench.sqlite3'), { readOnly: true })
  const repositories = new Map<string, Map<string, string>>()
  try {
    attachOld(db, from)
    // One that went on here has points of its own, and an archived one needs none.
    const sessions = db
      .prepare(
        `select c.id, c.here, p.path as project, case when json_valid(t.worktree) then json_extract(t.worktree, '$.path') end as worktree
         from main.electron_carried c join main.threads m on m.id = c.here join theirs t on t.id = c.id join old.projects p on p.id = t.project_id
         where c.kind = 'session' and m.native_started = 0 and m.archived = 0 and (m.id = ?1 or (?1 is null and t.updated_at > ?2))`,
      )
      .all(opened ?? null, now - RECENT_MS) as { id: string; here: string; project: string; worktree: string | null }[]
    const known = new Map<string, string | undefined>()
    const repository = (folder: string) => {
      if (!known.has(folder)) known.set(folder, quietly(() => repositoryOf(folder, skip)))
      return known.get(folder)
    }
    for (const { id, here, project, worktree } of sessions) {
      const place = (worktree && repository(worktree)) || repository(project)
      if (!place || !/^[\w-]+$/.test(id)) continue
      repositories.set(place, (repositories.get(place) ?? new Map<string, string>()).set(id, here))
    }
  } finally {
    db.close()
  }
  let named = 0
  // One repository that cannot be read holds up none of the others.
  for (const [repository, ids] of repositories) named += quietly(() => namePoints(repository, ids)) ?? 0
  return named
}

function namePoints(repository: string, ids: Map<string, string>): number {
  const all = new Map(
    git(repository, ['for-each-ref', '--format=%(objectname) %(refname)', POINTS])
      .split('\n')
      .filter(Boolean)
      .map((line) => [line.slice(line.indexOf(' ') + 1), line.slice(0, line.indexOf(' '))] as const),
  )
  const missing: string[] = []
  for (const [name, object] of all) {
    const [id = '', ...point] = name.slice(POINTS.length).split('/')
    const here = ids.get(id)
    const own = `${POINTS}${here}/${point.join('/')}`
    if (here && !all.has(own)) missing.push(`create ${own} ${object}\n`)
  }
  if (missing.length) git(repository, ['update-ref', '--stdin'], missing.join(''))
  return missing.length
}

function quietly<T>(work: () => T): T | undefined {
  try {
    return work()
  } catch {
    return undefined
  }
}
