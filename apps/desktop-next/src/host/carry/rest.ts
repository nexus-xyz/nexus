import { createHash, randomUUID } from 'node:crypto'
import { existsSync, linkSync, lstatSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, relative, resolve } from 'node:path'
import { DatabaseSync, type SQLInputValue } from 'node:sqlite'

// What else comes over once this app has taken the other one's place (./copy.ts, `whole`): the messages that wait for
// their agent, the schedules, and the sessions of agents that the person added by hand. While both apps can be opened,
// none of it does: a schedule would run twice, and a message would go to two agents.
//
// The other store is only read here too, with one exception (`turnOff`). Each thing comes once: one that the person removed here stays away.

type Row = Record<string, SQLInputValue>
type Obj = Record<string, unknown>

export interface Beside {
  db: DatabaseSync
  from: string
  to: string
  project(id: string): string | undefined
  /** Whether that store has the table with these columns. */
  has(table: string, ...names: string[]): boolean
  /** What both stores' tables have. */
  shared(table: string): string[]
  within(work: () => void): void
  keep(kind: string, id: string, here: string): void
  files(id: string, here: string): void
  idHere(id: string): string
}

const named = (name: string) => `"${name.replaceAll('"', '""')}"`
const known = ({ db }: Beside, key: string) => !!db.prepare('select 1 from main.electron_carried where id = ?').get(key)
const parsed = (text: unknown): Obj => {
  try {
    const value: unknown = JSON.parse(String(text))
    return value && typeof value === 'object' && !Array.isArray(value) ? (value as Obj) : {}
  } catch {
    return {}
  }
}

function insert({ db, shared }: Beside, table: string, row: Row) {
  const names = shared(table).filter((name) => name in row)
  db.prepare(`insert into main.${table} (${names.map(named).join(', ')}) values (${names.map(() => '?').join(', ')})`).run(...names.map((name) => row[name]!))
}

/** The other app's table, where the engine here has not made it yet. The engine adds what is new in it. */
function make({ db }: Beside, table: string) {
  if (db.prepare('select 1 from main.sqlite_master where name = ?').get(table)) return
  const made = db.prepare("select sql from old.sqlite_master where name = ? and type = 'table'").get(table) as { sql: string } | undefined
  if (made) db.exec(made.sql)
}

// ── Messages that wait ──────────────────────────────────────────────────────────────────────────────────────────────

export interface Waits {
  seq: number
  at: number
}

/** What session `id` there still owes its agent. */
function waitingIn({ db, has }: Beside, id: string): Waits[] {
  if (has('queued_turns', 'thread_id', 'seq', 'at')) return db.prepare('select seq, at from old.queued_turns where thread_id = ? order by seq').all(id) as unknown as Waits[]
  // A version before that table: what waits is in the log alone, and an end of the app drops it.
  const events = db.prepare(
    `select seq, at, json_extract(body, '$.kind') as kind, json_extract(body, '$.seq') as about, json_extract(body, '$.held') as held from old.events
     where thread_id = ? and json_extract(body, '$.kind') in ('user', 'turnStart', 'turnEnd', 'queueCancel', 'queueSteer', 'queueNoticeHold', 'rewind') and (json_extract(body, '$.kind') <> 'user' or json_extract(body, '$.from') is null)
     order by seq`,
  )
  return unsent(events.all(id) as unknown as LogRow[])
}
type LogRow = Waits & { kind: string; about?: number | null; held?: number | null }

/** The person's messages that no turn took, by the log of a version that kept no list of them (its queued_delivery.rs). */
export function unsent(log: LogRow[]): Waits[] {
  let waits: Waits[] = []
  const said = new Map<number, Waits>()
  let running = false
  /** Was to start the next turn. */
  let next: Waits | undefined
  const take = (seq: unknown) => {
    waits = waits.filter((one) => one.seq !== seq)
    if (next?.seq === seq) next = undefined
  }
  for (const { kind, seq, at, about, held } of log) {
    if (kind === 'user') {
      said.set(seq, { seq, at })
      if (running) waits.push({ seq, at })
      // One sent to a session at rest starts its turn at once.
      else running = true
    } else if (kind === 'turnStart') {
      running = true
      next = undefined
    } else if (kind === 'turnEnd') {
      next ??= waits.shift()
      running = next !== undefined
    } else if (kind === 'queueNoticeHold' && held) {
      const one = said.get(about!)
      take(about)
      if (one) waits = [...waits, one].sort((a, b) => a.seq - b.seq)
    } else if (kind === 'rewind') {
      waits = []
      next = undefined
      running = false
    } else take(about)
  }
  return next ? [next, ...waits] : waits
}

/**
 * They wait here as they do after a restart of the engine: until the person goes on. `upTo`: the events that came over.
 * Answers the number of the session's last event.
 */
export function bringWaiting(way: Beside, id: string, here: string, upTo: number, last: number): number {
  const { db } = way
  db.exec('create table if not exists main.queued_turns (thread_id text not null, seq integer not null, at integer not null, primary key (thread_id, seq))')
  const held = db.prepare(
    `select json_extract(body, '$.held') as held from main.events where thread_id = ? and json_extract(body, '$.kind') = 'queueNoticeHold' and json_extract(body, '$.seq') = ? order by seq desc limit 1`,
  )
  let seq = last
  for (const one of waitingIn(way, id)) {
    if (one.seq > upTo) continue
    db.prepare('insert or ignore into main.queued_turns (thread_id, seq, at) values (?, ?, ?)').run(here, one.seq, one.at)
    if ((held.get(here, one.seq) as { held: number } | undefined)?.held) continue
    db.prepare('insert into main.events (thread_id, seq, at, body) values (?, ?, ?, ?)').run(here, ++seq, Date.now(), JSON.stringify({ kind: 'queueNoticeHold', seq: one.seq, held: true }))
  }
  return seq
}

// ── Schedules ───────────────────────────────────────────────────────────────────────────────────────────────────────

/**
 * Answers how many came. Nothing of the other app may run them any more. `off`: a second copy of that app is somewhere
 * on this computer, and could be opened later. So they are turned off there, the one thing that is ever written there,
 * as that app's own Settings do from outside (its schedules/elsewhere.rs).
 */
export function bringSchedules(way: Beside, off = false): number {
  const { db, has } = way
  if (!has('schedules', 'id', 'scope', 'project_id', 'body')) return 0
  let came = 0
  way.within(() => {
    make(way, 'schedules')
    for (const row of db.prepare('select * from old.schedules').all() as Row[]) {
      const key = `schedule:${String(row.id)}`
      if (known(way, key)) continue
      const body = schedule(way, parsed(row.body))
      // Its id is random, and its webhook's address has it.
      if (!db.prepare('select 1 from main.schedules where id = ?').get(row.id!)) {
        insert(way, 'schedules', { ...row, project_id: way.project(row.project_id as string) ?? row.project_id!, body: JSON.stringify(body) })
        came++
      }
      way.keep('schedule', key, row.id as string)
    }
    nameSchedules(way)
  })
  if (off) turnOff(way)
  return came
}

/**
 * The person of each schedule that came: whom the other store names, else the engine's own rule for a store that names
 * nobody (`FILL` in crates/nexus-workbench/src/store/schedule_person.rs; rest.test.ts holds the two against each other).
 * One without a person is everyone's in its organization, so this looks again at each start. Where the table is not
 * there yet, the engine makes it and names them by itself.
 */
export function nameSchedules({ db, has }: Beside) {
  if (!db.prepare("select 1 from main.sqlite_master where name = 'schedule_people'").get()) return
  const came = "main.electron_carried c join main.schedules s on s.id = c.here"
  if (has('schedule_people', 'schedule_id', 'person', 'sign_in')) {
    db.exec(
      `insert into main.schedule_people (schedule_id, person, sign_in)
         select s.id, p.person, p.sign_in from ${came} join old.schedule_people p on p.schedule_id = s.id where c.kind = 'schedule'
         on conflict (schedule_id) do update set person = excluded.person, sign_in = excluded.sign_in
         where schedule_people.person is null and excluded.person is not null`,
    )
    return
  }
  if (!has('sign_in_people', 'identity', 'person') || !has('threads', 'owner_identity')) return
  // A store of layout 1 names no session's person either: ./copy.ts named those that came.
  const made = has('session_people', 'thread_id', 'person')
    ? 'old.session_people made on made.thread_id = t.id'
    : "main.electron_carried k on k.kind = 'session' and k.id = t.id left join main.session_people made on made.thread_id = k.here"
  db.exec(
    `insert or ignore into main.schedule_people (schedule_id, person)
       select s.id, one.person from ${came} join (
         select scope, min(person) as person from (
           select t.scope, made.person from old.threads t left join ${made} where made.person is not null
           union all
           select t.scope, coalesce(ran.person, '') from old.threads t left join ${made} left join old.sign_in_people ran on ran.identity = t.owner_identity
             where t.owner_identity is not null or made.person is null
           union all
           select saved.scope, coalesce(kept.person, '') from old.schedules saved
             left join old.sign_in_people kept on kept.identity = case when json_valid(saved.body) then json_extract(saved.body, '$.keptBy') end
         )
         where scope not in ('', '|') group by scope having min(person) <> '' and min(person) = max(person)
       ) one on one.scope = s.scope
       where c.kind = 'schedule'`,
  )
}

function turnOff({ db, from }: Beside) {
  const there = new DatabaseSync(join(from, 'workbench.sqlite3'))
  try {
    there.exec('pragma busy_timeout = 5000')
    const pause = there.prepare("update schedules set body = json_set(body, '$.enabled', json('false'), '$.nextRunAt', null) where id = ? and json_valid(body) and json_extract(body, '$.enabled') = 1")
    for (const { here } of db.prepare("select here from main.electron_carried where kind = 'schedule'").all() as { here: string }[]) pause.run(here)
  } finally {
    there.close()
  }
}

function schedule(way: Beside, body: Obj): Obj {
  const { db, idHere } = way
  const runs = (Array.isArray(body.runs) ? (body.runs as Obj[]) : []).map((run) => (typeof run.threadId === 'string' ? { ...run, threadId: idHere(run.threadId) } : run))
  const turnedOn = body.turnedOn as Obj | undefined
  const next: Obj = {
    ...body,
    projectId: way.project(String(body.projectId)) ?? body.projectId,
    ...(typeof body.createdBy === 'string' && { createdBy: idHere(body.createdBy) }),
    ...(body.runs !== undefined && { runs }),
    ...(turnedOn && typeof turnedOn.session === 'string' && { turnedOn: { ...turnedOn, session: idHere(turnedOn.session) } }),
  }
  // Runs that were under way there ended with that app.
  delete next.active
  delete next.queued
  // Whose it is, as the engine would find it: by the sign-in that ran it last, when the server named its person. The
  // engine starts it for them alone, also after a new sign-in. Else it runs while one person uses this computer.
  const last = (Array.isArray(body.runs) ? (body.runs as Obj[]) : []).filter((run) => typeof run.threadId === 'string').sort((a, b) => Number(b.at) - Number(a.at))[0]
  if (!body.keptBy && last && way.has('sign_in_people', 'identity', 'person') && way.has('threads', 'owner_identity')) {
    const who = db.prepare("select p.identity from old.threads t join old.sign_in_people p on p.identity = t.owner_identity where t.id = ? and p.person <> ''").get(last.threadId as string) as { identity: string } | undefined
    if (who) next.keptBy = who.identity
  }
  if (way.has('sign_in_people', 'identity', 'person')) {
    make(way, 'sign_in_people')
    db.exec('insert or ignore into main.sign_in_people (identity, person) select identity, person from old.sign_in_people')
  }
  return next
}

// ── Sessions of agents that the person added by hand ────────────────────────────────────────────────────────────────

/**
 * The engine shows these only to the installation that made them (crates/nexus-desktop-core/src/local_acp/storage.rs),
 * so they get the mark of this one. The agent itself is not approved with that: the person is asked before it starts.
 */
export function bringCustom(way: Beside, home = homedir()): number {
  const { db, has } = way
  if (process.platform === 'win32' || !has('custom_threads', 'id', 'scope', 'installation', 'owner', 'project_id', 'status') || !has('custom_events', 'thread_id', 'seq', 'at', 'body')) return 0
  const all = (db.prepare('select * from old.custom_threads').all() as Row[]).filter((row) => !known(way, `custom:${String(row.id)}`))
  if (!all.length) return 0
  const own = installation(home, way.to)
  if (!own) throw new Error('this installation has no mark for sessions of added agents')
  way.within(() => {
    make(way, 'custom_threads')
    make(way, 'custom_events')
  })
  let came = 0
  for (const row of all) {
    const id = row.id as string
    way.within(() => {
      if (!db.prepare('select 1 from main.custom_threads where id = ?').get(id)) {
        way.files(id, id)
        const taken = has('custom_threads', 'name') && row.name && db.prepare('select 1 from main.custom_threads where lower(name) = lower(?)').get(row.name)
        insert(way, 'custom_threads', {
          ...row,
          installation: own,
          project_id: way.project(row.project_id as string) ?? row.project_id!,
          status: ['starting', 'running', 'approval'].includes(row.status as string) ? 'interrupted' : row.status!,
          run_token: null,
          ...(taken && { name: null }),
        })
        db.prepare('insert or ignore into main.custom_events (thread_id, seq, at, body) select thread_id, seq, at, replace(body, ?, ?) from old.custom_events where thread_id = ?').run(inJson(way.from, id), inJson(way.to, id), id)
        came++
      }
      way.keep('custom', `custom:${id}`, id)
    })
  }
  return came
}
const inJson = (of: string, id: string) => JSON.stringify(join(of, 'attachments', id)).slice(1, -1)

/** The mark of the installation whose data is in `data`, made as the engine makes it where there is none yet. */
export function installation(home: string, data: string): Buffer | null {
  const real = realpathSync(home)
  const inside = relative(resolve(home), resolve(data))
  const path = inside && !inside.startsWith('..') ? join(real, inside) : resolve(data)
  const registry = join(real, '.nexus', 'local-acp')
  const folder = join(registry, createHash('sha256').update(path).digest('hex'))
  for (const one of [join(real, '.nexus'), registry, folder]) {
    if (!existsSync(one)) mkdirSync(one, { mode: 0o700 })
    // The engine refuses them too: a link, or a folder that others may write in.
    const found = lstatSync(one)
    if (!found.isDirectory() || found.uid !== process.getuid!() || found.mode & (one === join(real, '.nexus') ? 0o022 : 0o077)) return null
  }
  const file = join(folder, 'installation')
  if (!existsSync(file)) {
    const made = join(folder, `.${randomUUID()}`)
    writeFileSync(made, randomUUID(), { mode: 0o600, flag: 'wx' })
    try {
      linkSync(made, file)
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error
    } finally {
      rmSync(made, { force: true })
    }
  }
  const id = readFileSync(file, 'utf8').trim()
  return /^[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}$/i.test(id) ? Buffer.from(id.replaceAll('-', ''), 'hex') : null
}
