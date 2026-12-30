import { createHash, randomUUID } from 'node:crypto'
import { accessSync, chmodSync, closeSync, constants, copyFileSync, existsSync, mkdirSync, openSync, readdirSync, realpathSync, renameSync, rmSync, statfsSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { DatabaseSync, type SQLInputValue } from 'node:sqlite'
import { pathToFileURL } from 'node:url'
import { bringCustom, bringSchedules, bringWaiting, nameSchedules, type Beside } from './rest'

// Brings the sessions and projects of the installed Nexus app (GPUI) into this app's own store. The other app's store is
// opened for reading only, also while that app runs, and none of its files is ever written.
//
// What comes over is named here, column by column: nothing else of that store does. It also holds tokens, trust
// decisions and the marks by which an engine goes on with its work, and a second engine that has those would act on
// them. Its schedules and waiting messages come only once this app has taken that one's place (./rest.ts). A session here is a copy with an id of its own: deleting it takes nothing of the
// other app's from the repository, and going on with it branches the agent's conversation.
//
// This file runs in a worker (./worker.ts) and imports nothing but Node and ./rest.ts, so that the worker is one file.

const STORE = 'workbench.sqlite3'
/**
 * The layout of the store that this knows (crates/nexus-workbench/src/store/layout.rs). Layout 3 names the person of a
 * schedule (./rest.ts, `nameSchedules`). Layout 4 keeps the way back to the plan of a session that the organization's
 * key pays for meanwhile (`#payer`). Layout 5 keeps the sites that the person let the agent's browser use: they are
 * trust decisions, so none comes over. Layout 6 lists the incognito
 * sessions, which never come over (`attachOld`).
 */
const LAYOUT = 6

/** The other store is not one that this app can read. Its sessions stay where they are, and the person hears of it. */
export class UnknownStore extends Error {}
/** Left free on the disk. */
const SPARE = 1024 ** 3
/** The most that an agent is told of an earlier conversation, as the engine's own forks do. */
const MOST_SAID = 24 * 1024

/** Without these it is no store that this knows. */
const ALWAYS = ['id', 'project_id', 'scope', 'title', 'agent', 'model', 'permission_mode', 'via', 'status', 'native_id', 'native_started', 'created_at', 'updated_at', 'archived']
/**
 * What the engine added to a session later (crates/nexus-workbench/src/store.rs, `Store::init`). A store that an older
 * app wrote has some of them not, and its sessions come over with what the engine puts there for them.
 */
const TEXT = ['effort', 'worktree', 'account', 'fork_from', 'seed', 'provider', 'parent_thread_id', 'spawned_by', 'group_id', 'halt', 'source_thread_id', 'limit_stop', 'name', 'pull_requests', 'handoff_from', 'merged_head', 'created_pull_requests', 'owner_identity']
const TIME = ['listed_at', 'snoozed_until', 'settled_at', 'settled_by', 'handoff_at', 'acted_at']
const NUMBER = ['account_pinned', 'automatic_title', 'depth', 'delivered_seq', 'orchestration', 'pinned', 'keep_listed', 'side_chat', 'fast', 'cross_project', 'idle_reaped']
const LATER: Record<string, string> = Object.fromEntries([...TEXT.map((name) => [name, 'text']), ...TIME.map((name) => [name, 'integer']), ...NUMBER.map((name) => [name, 'integer not null default 0'])])
const INSTEAD: Record<string, string> = { listed_at: 'updated_at', acted_at: 'created_at', ...Object.fromEntries(NUMBER.map((name) => [name, '0'])) }

/**
 * What the other store knows about the origin of a session, each from its own place there. Only kept, in our list of what
 * came over, and for `#surely`. It is never shown, logged or sent, and the engine's own columns do not get it.
 */
const ORIGIN = {
  /** `threads.owner_identity`: the mark of the sign-in that ran it last. Never the sign-in itself. */
  ran_as: 'text',
  /** `sign_in_people.person`: whom the server named for that mark. */
  ran_person: 'text',
  /** `session_sync_threads.owner`: whom the session was stored on the server for. */
  synced_person: 'text',
}

/** Whether something was done in the other app (`theirs`) after the first of its folders became ours (./own.ts). */
const USED_SINCE = '(select max(updated_at) from theirs) > (select min(owned) from main.electron_carried)'

type Row = Record<string, SQLInputValue>

export interface Carried {
  added: number
  updated: number
  /** Not all: the time was up, or one could not be read. */
  left: number
  failed: number
  /** The files that came with messages, and their size. */
  files: number
  bytes: number
  /** Files that could not be read. Their sessions are here without them. */
  missing: number
  /** A layout from after this app. It says that this app may read it, so its sessions came. */
  newer?: number
  /** Only with `whole`. */
  schedules: number
  custom: number
}

export interface Options {
  /** The signed-in organization as the store names it. Its sessions come first. */
  scope?: string
  /** After each session. False: stop here. The next start goes on. */
  goOn?(so: Carried): boolean
  /** Whether sessions that are here already may change. Not while an engine works with them. */
  mayUpdate?(): boolean
  /** This app took the other one's place, and nothing of that one runs any more: also what only one of two may have. */
  whole?: boolean
  /** With `whole`: that app is also installed in a second place (./rest.ts). */
  second?: boolean
  /** A disk with less room than this and the copy is left as it is. For tests. */
  spare?: number
}

/** The id here of a session of the other app's. The same one each time, and as long. */
export const idHere = (id: string) => `t_${createHash('sha256').update(`carried:${id}`).digest('hex').slice(0, 12)}`

/** A name for SQL. Only names that the store itself has get here. */
const named = (name: string) => `"${name.replaceAll('"', '""')}"`

const columns = (db: DatabaseSync, table: string, store: string) => (db.prepare('select name from pragma_table_info(?, ?)').all(table, store) as { name: string }[]).map(({ name }) => name)

/** Opens the other app's store as `old`, for reading only, and its sessions as `theirs`, with every column that this names. */
export function attachOld(db: DatabaseSync, from: string) {
  const source = join(from, STORE)
  const attach = (more = '') => db.exec(`attach '${`${pathToFileURL(source).href}?mode=ro${more}`.replaceAll("'", "''")}' as old`)
  try {
    attach()
    db.prepare('select 1 from old.sqlite_master').get()
  } catch (error) {
    // SQLite keeps two files beside a store while it is read, and may not make them in this folder. Where nobody can
    // write, nothing changes under the reader. What only the log beside the store holds would be missing: then not.
    if (canWrite(from) || (statSync(`${source}-wal`, { throwIfNoEntry: false })?.size ?? 0) > 0) throw error
    if (db.prepare("select 1 from pragma_database_list where name = 'old'").get()) db.exec('detach old')
    attach('&immutable=1')
  }
  const has = columns(db, 'threads', 'old')
  if (!has.length) return
  const lost = ALWAYS.filter((name) => !has.includes(name))
  if (lost.length) throw new UnknownStore(`the installed app's store is of a kind this app does not know (no ${lost.join(', ')})`)
  const missing = Object.keys(LATER).filter((name) => !has.includes(name))
  // An incognito session keeps nothing: it never comes over.
  const incognito = db.prepare("select 1 from old.sqlite_master where name = 'incognito_sessions'").get()
  const kept = incognito ? ' where id not in (select thread_id from old.incognito_sessions)' : ''
  db.exec(`create temp view theirs as select ${['*', ...missing.map((name) => `${INSTEAD[name] ?? 'null'} as ${name}`)].join(', ')} from old.threads${kept}`)
}

function canWrite(folder: string): boolean {
  try {
    accessSync(folder, constants.W_OK)
    return true
  } catch {
    return false
  }
}

export function carry(from: string, to: string, { scope = '', goOn = () => true, mayUpdate = () => true, whole = false, second = false, spare = SPARE }: Options = {}): Carried {
  const so: Carried = { added: 0, updated: 0, left: 0, failed: 0, files: 0, bytes: 0, missing: 0, schedules: 0, custom: 0 }
  const source = join(from, STORE)
  if (!existsSync(source)) return so
  if (existsSync(to) && realpathSync(from) === realpathSync(to)) return so
  mkdirSync(to, { recursive: true, mode: 0o700 })
  const path = join(to, STORE)
  // Only this person may read it: made so before anything is in it.
  if (!existsSync(path)) closeSync(openSync(path, 'a', 0o600))
  const db = new DatabaseSync(path)
  try {
    db.exec('pragma busy_timeout = 5000; pragma journal_mode = wal; pragma synchronous = normal')
    attachOld(db, from)
    return new Copy(db, from, to, so, spare, whole, second).run(scope, goOn, mayUpdate)
  } finally {
    db.close()
  }
}

class Copy {
  readonly #columns: Record<string, string[]>

  constructor(
    private readonly db: DatabaseSync,
    private readonly from: string,
    private readonly to: string,
    private readonly so: Carried,
    private readonly spare: number,
    private readonly whole: boolean,
    private readonly second: boolean,
  ) {
    this.#columns = {}
  }

  run(scope: string, goOn: (so: Carried) => boolean, mayUpdate: () => boolean): Carried {
    if (!this.#readable()) return this.so
    this.#makeTables()
    const old = this.db
      .prepare(
        `select t.id, json_array(t.updated_at, t.title, t.archived, t.pinned) as mark, c.mark as known
         from theirs t left join main.electron_carried c on c.id = t.id
         where t.agent <> 'acp' and (c.id is null or c.mark <> json_array(t.updated_at, t.title, t.archived, t.pinned))
         order by ${this.whole && this.#has('queued_turns', 'thread_id') ? 'not exists (select 1 from old.queued_turns q where q.thread_id = t.id), ' : ''}c.id is null, t.scope <> ?, t.updated_at desc`,
      )
      .all(scope) as { id: string; mark: string; known: string | null }[]
    this.#projects()
    this.#wentOn()
    this.#origins()
    this.#whose()
    if (mayUpdate()) this.#markAgain()
    if (this.whole) this.#rest()
    this.so.left = old.length
    if (!this.#room()) return this.so
    for (const { id, known } of old) {
      if (!goOn(this.so)) break
      if (known !== null && !mayUpdate()) continue
      try {
        this.#within(() => (known === null ? this.#add(id) : this.#update(id, known)))
        if (known === null) this.so.added++
        else this.so.updated++
        this.so.left--
      } catch (error) {
        // One that cannot be read holds up none of the others. The next start tries it again.
        this.so.failed++
        if (full(error)) break
      }
    }
    this.#whose()
    if (this.whole) nameSchedules(this.#beside)
    return this.so
  }

  /** Whether this knows how that store is laid out. One that a newer app changed is left alone. */
  #readable(): boolean {
    const { user_version: layout } = this.db.prepare('pragma old.user_version').get() as { user_version: number }
    const has = (name: string) => !!this.db.prepare('select 1 from old.sqlite_master where name = ?').get(name)
    if (!['projects', 'threads', 'events'].every(has)) return false
    if (layout > LAYOUT) {
      // The engine asks the same of a newer store: which layout must an app know at least?
      const needs = this.#has('store_layout', 'min_writer') ? (this.db.prepare('select min_writer from old.store_layout').get() as { min_writer: number } | undefined)?.min_writer : undefined
      if (needs === undefined || needs > LAYOUT) throw new UnknownStore(`the installed app's store has layout ${layout}, and this app knows ${LAYOUT}`)
      this.so.newer = layout
    }
    return true
  }

  /**
   * Before the first engine here the tables are not there. They are made as the other store has them, and the engine
   * adds the rest at its start. The mark of what came over is in the same file, so that both change in one step.
   */
  #makeTables() {
    this.#within(() => {
      const fresh = !this.db.prepare("select 1 from main.sqlite_master where name = 'threads'").get()
      for (const name of ['projects', 'threads', 'events', 'project_defaults', 'events_fts']) {
        if (this.db.prepare('select 1 from main.sqlite_master where name = ?').get(name)) continue
        const made = this.db.prepare("select sql from old.sqlite_master where name = ? and type = 'table'").get(name) as { sql: string } | undefined
        if (made) this.db.exec(made.sql)
      }
      if (fresh) this.#makePeople()
      const has = columns(this.db, 'threads', 'main')
      for (const [name, kind] of Object.entries(LATER)) if (!has.includes(name)) this.db.exec(`alter table main.threads add column ${name} ${kind}`)
      // The list of what came over, also for the day when this app replaces the other one: which session is a copy of which,
      // from what home, whose folder it works in, and whether the person went on with it here.
      this.db.exec('create table if not exists main.electron_carried (id text primary key, kind text not null, here text not null, seq integer not null, own_seq integer not null, mark text not null, home text not null, folder text, went_on integer not null default 0, owned integer)')
      const kept = columns(this.db, 'electron_carried', 'main')
      for (const [name, kind] of [...Object.entries(ORIGIN), ['owned', 'integer'] as const]) if (!kept.includes(name)) this.db.exec(`alter table main.electron_carried add column ${name} ${kind}`)
    })
    // Only what both have. Of a session, `theirs` has all.
    for (const name of ['projects', 'project_defaults']) {
      const theirs = new Set(columns(this.db, name, 'old'))
      this.#columns[name] = columns(this.db, name, 'main').filter((column) => theirs.has(column))
    }
    this.#columns.threads = columns(this.db, 'threads', 'main')
  }

  /**
   * The table of each session's person (crates/nexus-workbench/src/store/person.rs), which is layout 2. The engine makes
   * it when it opens a store of an earlier layout, so it is made here with the layout's number, as the engine writes it.
   * Only in a new store: in any other the engine names the people of what is there already.
   */
  #makePeople() {
    if (!this.#has('session_people', 'thread_id', 'person', 'sign_in')) return
    const made = this.db.prepare("select sql from old.sqlite_master where tbl_name = 'session_people' and sql is not null order by type = 'index'").all() as { sql: string }[]
    for (const { sql } of made) this.db.exec(sql)
    // Layout 3 is the same for schedules. Without it the engine makes the table, and names whose they are.
    const three = this.#has('schedule_people', 'schedule_id', 'person', 'sign_in')
    if (three) this.db.exec((this.db.prepare("select sql from old.sqlite_master where name = 'schedule_people' and type = 'table'").get() as { sql: string }).sql)
    this.db.exec(`create table main.store_layout (id integer primary key check (id = 1), min_writer integer not null); insert into main.store_layout (id, min_writer) values (1, 1); pragma main.user_version = ${three ? 3 : 2}`)
  }

  /**
   * The person of each session is the one that the other store names, or the mark of a sign-in whose person is not known
   * yet. So the engine shows a session here to whom that app shows it. One that names nobody is everyone's in its
   * organization, there and here.
   */
  #whose(id?: string) {
    if (!columns(this.db, 'session_people', 'main').length) return
    if (!this.#has('session_people', 'thread_id', 'person', 'sign_in')) return id === undefined ? this.#surely() : undefined
    this.db
      .prepare(
        `insert into main.session_people (thread_id, person, sign_in)
           select c.here, p.person, p.sign_in from main.electron_carried c join old.session_people p on p.thread_id = c.id
           where c.kind = 'session' ${id === undefined ? '' : 'and c.id = ?'} and exists (select 1 from main.threads t where t.id = c.here)
           on conflict (thread_id) do update set person = excluded.person, sign_in = excluded.sign_in
           where session_people.person is null and excluded.person is not null`,
      )
      .run(...(id === undefined ? [] : [id]))
  }

  /**
   * An installed app of layout 1 names nobody. The engine names the people of such a store once, when it makes the table
   * (`FILL` in crates/nexus-workbench/src/store/person.rs). What comes over after that gets its person here by the same
   * rule: the one it was stored on the server for, or the only one who can have made it. Any doubt leaves it without.
   */
  #surely() {
    this.db.exec(
      `insert or ignore into main.session_people (thread_id, person)
         select c.here, c.synced_person from main.electron_carried c join main.threads t on t.id = c.here
         where c.kind = 'session' and c.synced_person is not null and t.scope not in ('', '|')`,
    )
    if (!this.#has('sign_in_people', 'identity', 'person')) return
    const synced = this.#has('session_sync_threads', 'thread_id', 'scope', 'owner')
    this.db.exec(
      `insert or ignore into main.session_people (thread_id, person)
         select c.here, one.person from main.electron_carried c join main.threads t on t.id = c.here join (
           select other.scope, min(ran.person) as person from theirs other
             left join old.sign_in_people ran on ran.identity = other.owner_identity
             ${synced ? "left join old.session_sync_threads made on made.thread_id = other.id and made.scope = other.scope and made.owner <> ''" : ''}
           where other.scope not in ('', '|')
           group by other.scope
           having count(ran.person) = count(*) and min(ran.person) <> '' and min(ran.person) = max(ran.person)
             ${synced ? 'and total(made.owner <> ran.person) = 0' : ''}
         ) one on one.scope = t.scope
         where c.kind = 'session'`,
    )
  }

  #within(work: () => void) {
    this.db.exec('begin immediate')
    try {
      work()
      this.db.exec('commit')
    } catch (error) {
      if (this.db.isTransaction) this.db.exec('rollback')
      throw error
    }
  }

  #insert(table: string, row: Row) {
    const names = this.#columns[table]!.filter((name) => name in row)
    this.db.prepare(`insert into main.${table} (${names.map(named).join(', ')}) values (${names.map(() => '?').join(', ')})`).run(...names.map((name) => row[name]!))
  }

  #carried = (kind: string, id: string) => this.db.prepare('select here, seq, own_seq from main.electron_carried where id = ? and kind = ?').get(id, kind) as { here: string; seq: number; own_seq: number } | undefined
  #keep = (kind: string, id: string, here: string, seq = 0, own = 0, mark = '', folder: string | null = null) =>
    this.db
      .prepare(
        `insert into main.electron_carried (id, kind, here, seq, own_seq, mark, home, folder) values (?, ?, ?, ?, ?, ?, ?, ?)
         on conflict (id) do update set seq = excluded.seq, own_seq = excluded.own_seq, mark = excluded.mark, folder = coalesce(excluded.folder, folder)`,
      )
      .run(id, kind, here, seq, own, mark, this.from, folder)

  /** All that are new. One that the person removed here stays away. */
  #projects() {
    this.#within(() => {
      for (const row of this.db.prepare('select * from old.projects').all() as Row[]) {
        const id = row.id as string
        if (this.#carried('project', id)) continue
        const mine = this.db.prepare('select id from main.projects where path = ?').get(row.path!) as { id: string } | undefined
        const here = mine?.id ?? (this.db.prepare('select 1 from main.projects where id = ?').get(id) ? randomUUID() : id)
        if (!mine) {
          this.#insert('projects', { ...row, id: here })
          this.#defaults(id, here)
        }
        this.#keep('project', id, here)
      }
    })
  }

  /** The agent and model that new sessions of the project start with. Not how much it may do without asking. */
  #defaults(id: string, here: string) {
    if (!this.#columns.project_defaults!.length) return
    const kept = this.db.prepare('select defaults_json from old.project_defaults where project_id = ?').get(id) as { defaults_json: string } | undefined
    if (!kept) return
    const { agent, model, workspace } = json(kept.defaults_json)
    if (agent) this.#insert('project_defaults', { project_id: here, defaults_json: JSON.stringify({ agent, model, workspace }) })
  }

  /** Before the sessions, and also on a full disk: a schedule that is in neither app would not run. */
  #rest() {
    this.so.schedules = bringSchedules(this.#beside, this.second)
    // A session that came while both apps were there: what waits in it comes now.
    const before = this.db.prepare("select c.id, c.here, c.seq, c.own_seq as own from main.electron_carried c join main.threads m on m.id = c.here where c.kind = 'session' and not exists (select 1 from main.electron_carried w where w.id = 'waiting:' || c.id)").all() as { id: string; here: string; seq: number; own: number }[]
    for (const { id, here, seq, own } of before) {
      this.#within(() => {
        const last = this.#last(here)
        const now = this.#waiting(id, here, seq, last)
        if (last !== own || now === last) return
        this.db.prepare("update main.electron_carried set own_seq = ? where id = ? and kind = 'session'").run(now, id)
        this.db.prepare('update main.threads set delivered_seq = ? where id = ?').run(now, here)
      })
    }
    try {
      this.so.custom = bringCustom(this.#beside)
    } catch (error) {
      // The others come all the same, and the next start tries these again.
      this.so.failed++
      if (full(error)) throw error
    }
  }

  #waiting(id: string, here: string, upTo: number, last: number): number {
    if (!this.whole) return last
    this.#keep('waiting', `waiting:${id}`, here)
    return bringWaiting(this.#beside, id, here, upTo, last)
  }

  get #beside(): Beside {
    return {
      db: this.db,
      from: this.from,
      to: this.to,
      project: (id) => this.#carried('project', id)?.here,
      has: this.#has,
      shared: (table) => {
        const theirs = new Set(columns(this.db, table, 'old'))
        return columns(this.db, table, 'main').filter((name) => theirs.has(name))
      },
      within: (work) => this.#within(work),
      keep: (kind, id, here) => this.#keep(kind, id, here),
      files: (id, here) => this.#files(id, here),
      idHere,
    }
  }

  /** Writes down which sessions the person went on with here: from their first turn on. */
  #wentOn() {
    this.db.exec(
      `update main.electron_carried as c set went_on = 1 where kind = 'session' and went_on = 0
         and exists (select 1 from main.events where thread_id = c.here and seq > c.own_seq and json_extract(body, '$.kind') = 'turnStart')`,
    )
  }

  /** Whether the other store has this. An older one does not. */
  #has = (table: string, ...names: string[]) => {
    const all = columns(this.db, table, 'old')
    return names.every((name) => all.includes(name))
  }
  /** Finds the person of `c.ran_as`, and of the session `c.id`, in the other store. */
  get #people() {
    return {
      ran: this.#has('sign_in_people', 'identity', 'person') ? "(select nullif(person, '') from old.sign_in_people where identity = c.ran_as)" : 'null',
      synced: this.#has('session_sync_threads', 'thread_id', 'scope', 'owner') ? "(select nullif(s.owner, '') from old.session_sync_threads s join theirs t on t.id = s.thread_id and t.scope = s.scope where s.thread_id = c.id)" : 'null',
    }
  }

  /** Of a session that comes over, or whose newer part does. */
  #origin(id: string) {
    const { ran, synced } = this.#people
    this.db.prepare("update main.electron_carried set ran_as = (select nullif(owner_identity, '') from theirs where id = ?1) where id = ?1 and kind = 'session'").run(id)
    this.db.prepare(`update main.electron_carried as c set ran_person = ${ran}, synced_person = coalesce(${synced}, synced_person) where id = ? and kind = 'session'`).run(id)
  }
  /** The other app can hear of a person later, and its session does not change with that. */
  #origins() {
    const { ran, synced } = this.#people
    this.db.exec(`update main.electron_carried as c set ran_person = coalesce(ran_person, ${ran}), synced_person = coalesce(synced_person, ${synced}) where kind = 'session' and (ran_person is null or synced_person is null)`)
  }

  /**
   * An engine that does not know `borrowed` drops the word when it saves a session. One moved to its own worktree is left,
   * and so is one whose folder became its own (./own.ts), unless the other app was used after that: then it is in use still.
   */
  #markAgain() {
    this.db.exec(
      `update main.threads set worktree = json_set(worktree, '$.removed', json('true'), '$.borrowed', json('true'))
       where json_valid(worktree) and json_extract(worktree, '$.borrowed') is not 1
         and exists (select 1 from main.electron_carried c
                     where c.here = main.threads.id and c.folder = json_extract(main.threads.worktree, '$.path')
                       and (c.owned is null or ${USED_SINCE}))`,
    )
  }

  #add(id: string, here = idHere(id)) {
    const row = this.db.prepare('select * from theirs where id = ?').get(id) as Row
    if (this.db.prepare('select 1 from main.threads where id = ?').get(here)) throw new Error('its id is taken')
    this.#files(id, here)
    const seq = this.#events(id, here, 0)
    const own = this.#waiting(id, here, seq, this.#close(here, seq, row.status as string))
    const next = this.#thread(row, here)
    this.#insert('threads', { ...next, delivered_seq: own })
    this.#keep('session', id, here, seq, own, this.#mark(id), folderOf(next))
    this.#origin(id)
    this.#whose(id)
  }

  /** What was said there since. Not to a session that the person went on with here, or deleted. */
  #update(id: string, known: string) {
    const { here, seq: was, own_seq: own } = this.#carried('session', id)!
    const mine = this.db.prepare('select native_started, title, archived, pinned, (select coalesce(max(seq), 0) from main.events where thread_id = ?1) as seq from main.threads where id = ?1').get(here) as Row | undefined
    if (!mine || mine.native_started !== 0 || mine.seq !== own) {
      if (mine && this.whole && this.#saidSince(id, was)) return this.#again(id, was)
      return void this.#keep('session', id, here, was, own, this.#mark(id))
    }
    // The end that this app gave a turn that was still going, and what it put in the line.
    if (this.whole && this.#mainHas('queued_turns')) this.db.prepare('delete from main.queued_turns where thread_id = ?').run(here)
    this.db.prepare('delete from main.events where thread_id = ? and seq > ?').run(here, was)
    this.#files(id, here)
    const row = this.db.prepare('select * from theirs where id = ?').get(id) as Row
    const seq = this.#events(id, here, was)
    const next = this.#thread(row, here)
    const now = this.#waiting(id, here, seq, this.#close(here, seq, row.status as string))
    // A name, a pin or an archive that the person changed here stays.
    const [, title, archived, pinned] = JSON.parse(known) as SQLInputValue[]
    if (mine.title !== title) delete next.title
    if (mine.archived !== archived) delete next.archived
    if (mine.pinned !== pinned) delete next.pinned
    for (const same of ['id', 'project_id', 'name', 'native_id']) delete next[same]
    next.delivered_seq = now
    const names = this.#columns.threads!.filter((name) => name in next)
    this.db.prepare(`update main.threads set ${names.map((name) => `${named(name)} = ?`).join(', ')} where id = ?`).run(...names.map((name) => next[name]!), here)
    this.#keep('session', id, here, seq, now, this.#mark(id), folderOf(next))
    this.#origin(id)
  }

  #mainHas = (table: string) => !!this.db.prepare('select 1 from main.sqlite_master where name = ?').get(table)

  #saidSince = (id: string, was: number) =>
    !!this.db.prepare("select 1 from old.events where thread_id = ? and seq > ? and json_extract(body, '$.kind') = 'user' and json_extract(body, '$.from') is null limit 1").get(id, was)

  /**
   * The person went on with it in both apps. The other one is gone, so what they said there comes as a session of its
   * own, beside the one that went on here.
   */
  #again(id: string, was: number) {
    this.db.prepare("delete from main.electron_carried where id in (?, 'waiting:' || ?)").run(id, id)
    this.#add(id, idHere(`${id}:${was}`))
  }

  /** Another session of that store, by its id here. One that does not come over is none. */
  #other = (id: SQLInputValue | undefined) => (typeof id === 'string' && this.db.prepare("select 1 from theirs where id = ? and agent <> 'acp'").get(id) ? idHere(id) : null)

  #mark = (id: string) => (this.db.prepare('select json_array(updated_at, title, archived, pinned) as mark from theirs where id = ?').get(id) as { mark: string }).mark

  /** The session as it is here. A column that is not named does not come over. */
  #thread(row: Row, here: string): Row {
    const same = ['scope', 'title', 'agent', 'model', 'via', 'cost_usd', 'context_tokens', 'context_window', 'created_at', 'updated_at', 'archived', 'effort', 'group_id', 'depth', 'orchestration', 'listed_at', 'pinned', 'snoozed_until', 'settled_at', 'settled_by', 'keep_listed', 'side_chat', 'pull_requests', 'fast', 'acted_at', 'provider', 'handoff_at', 'cross_project', 'merged_head', 'created_pull_requests']
    const project = this.#carried('project', row.project_id as string)?.here ?? row.project_id!
    const taken = row.name && this.db.prepare('select 1 from main.threads where lower(name) = lower(?)').get(row.name)
    return {
      ...Object.fromEntries(same.filter((name) => name in row).map((name) => [name, row[name]!])),
      id: here,
      project_id: project,
      name: taken ? null : (row.name ?? null),
      // Full access was given to the other app's session, not to this one.
      permission_mode: row.permission_mode === 'plan' ? 'plan' : 'default',
      status: row.status === 'error' ? 'error' : BUSY.has(row.status as string) ? 'interrupted' : row.status!,
      worktree: borrowed(row.worktree as string | null),
      parent_thread_id: this.#other(row.parent_thread_id),
      source_thread_id: this.#other(row.source_thread_id),
      spawned_by: this.#other(row.spawned_by),
      handoff_from: typeof row.handoff_from === 'string' ? renamed(row.handoff_from) : null,
      // Its own conversation with the agent begins with the first message here.
      native_id: randomUUID(),
      native_started: 0,
      ...this.#goesOnFrom(row),
      ...this.#payer(row),
      nexus_sessions: '[]',
      account: null,
      account_pinned: 0,
      automatic_title: 0,
      halt: null,
      limit_stop: null,
      // The engine never goes on by itself with one that has this.
      idle_reaped: 2,
      owner_identity: null,
    }
  }

  /** A session that the organization's key pays for until the plan resets is the plan's here. The engine sees to the rest. */
  #payer(row: Row): Row {
    if (row.via !== 'nexus' || !this.#has('plan_back', 'thread_id', 'body')) return {}
    const back = this.db.prepare("select body ->> '$.agent' as agent, body ->> '$.model' as model, body ->> '$.named' as named from old.plan_back where thread_id = ? and json_valid(body)").get(row.id!) as Row | undefined
    if (!back || back.agent !== row.agent) return {}
    return { via: 'subscription', ...(back.named === row.model && { model: back.model! }) }
  }

  /**
   * What the agent knows when the person goes on here. An agent that keeps its conversations in the person's own
   * folder branches the one it has. Any other is told what was said.
   */
  #goesOnFrom(row: Row): Row {
    const own = row.via === 'subscription' && !row.account && !row.provider && (row.agent === 'claude' || row.agent === 'codex')
    if (own && row.native_started) return { fork_from: row.native_id!, seed: null }
    if (own && row.fork_from) return { fork_from: row.fork_from, seed: null }
    return { fork_from: null, seed: this.#said(row.id as string) }
  }

  #said(id: string): string | null {
    const lines: string[] = []
    let size = 0
    const events = this.db.prepare(
      `select json_extract(body, '$.kind') as kind, json_extract(body, '$.text') as text from old.events
       where thread_id = ? and json_extract(body, '$.kind') in ('user', 'text') and json_extract(body, '$.parent') is null order by seq desc`,
    )
    for (const { kind, text } of events.iterate(id) as Iterable<{ kind: string; text: string | null }>) {
      if (!text) continue
      const line = `${kind === 'user' ? 'User' : 'Assistant'}: ${text}`.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')
      const room = MOST_SAID - size
      lines.unshift(line.length > room ? `${line.slice(0, room)}…` : line)
      size += line.length
      if (size >= MOST_SAID) break
    }
    if (!lines.length) return null
    return `This conversation goes on from one in another app. The files may have changed since. What was said, the latest part:\n\n<conversation>\n${lines.join('\n')}\n</conversation>\n\nThe new message follows.\n\n`
  }

  /** Copies the log after `after` and what search finds of it. Answers the number of the last event there. */
  #events(id: string, here: string, after: number): number {
    const related = this.#related.get(id) ?? []
    // Files are named by their whole path, as it is in JSON.
    const folder = (of: string, session: string) => JSON.stringify(join(of, 'attachments', session)).slice(1, -1)
    const names = [...(existsSync(join(this.to, 'attachments', here)) ? [[folder(this.from, id), folder(this.to, here)]] : []), ...[...related].map((other) => [other, idHere(other)])]
    const body = names.reduce((sql) => `replace(${sql}, ?, ?)`, 'body')
    this.db.prepare(`insert into main.events (thread_id, seq, at, body) select ?, seq, at, ${body} from old.events where thread_id = ? and seq > ? order by seq`).run(here, ...names.flat(), id, after)
    // A store from before search has no index to copy. The engine makes it of all events when it starts.
    if (!this.db.prepare("select 1 from main.sqlite_master where name = 'events_fts'").get()) return this.#last(here)
    this.db
      .prepare(
        `insert into main.events_fts (text, thread_id, seq) select json_extract(body, '$.text'), thread_id, seq from main.events
         where thread_id = ? and seq > ?
           and ((json_extract(body, '$.kind') = 'user' and json_extract(body, '$.from') is null) or (json_extract(body, '$.kind') = 'text' and json_extract(body, '$.parent') is null))
           and coalesce(json_extract(body, '$.text'), '') <> ''`,
      )
      .run(here, after)
    return this.#last(here)
  }

  /** The sessions that each one's log can name: the ones it came from and the ones it started. Read once, as it reads all. */
  get #related(): Map<string, Set<string>> {
    if (this.#families) return this.#families
    this.#families = new Map()
    const add = (one: string, other: string | null) => {
      if (other) this.#families!.set(one, (this.#families!.get(one) ?? new Set<string>()).add(other))
    }
    for (const { id, parent, source } of this.db.prepare('select id, parent_thread_id as parent, source_thread_id as source from theirs where parent_thread_id is not null or source_thread_id is not null').all() as { id: string; parent: string | null; source: string | null }[])
      for (const from of [parent, source]) {
        add(id, from)
        if (from) add(from, id)
      }
    return this.#families
  }
  #families: Map<string, Set<string>> | undefined

  #last = (here: string) => (this.db.prepare('select coalesce(max(seq), 0) as seq from main.events where thread_id = ?').get(here) as { seq: number }).seq

  /** A turn that is still going there ends here: no agent of ours works on it, and none may go on with it by itself. */
  #close(here: string, last: number, status: string): number {
    const events = this.db.prepare(`select json_extract(body, '$.kind') as kind, json_extract(body, '$.turnId') as turn from main.events where thread_id = ? and json_extract(body, '$.kind') in ('turnStart', 'turnEnd') order by seq desc limit 1`).get(here) as { kind: string; turn: string } | undefined
    const open = events?.kind === 'turnStart' ? events.turn : undefined
    if (!open && !BUSY.has(status)) return last
    const asked = this.db
      .prepare(
        `select json_extract(body, '$.requestId') as id from main.events e where thread_id = ?1 and json_extract(body, '$.kind') = 'approval'
           and not exists (select 1 from main.events a where a.thread_id = ?1 and a.seq > e.seq and json_extract(a.body, '$.kind') = 'approvalResolved' and json_extract(a.body, '$.requestId') = json_extract(e.body, '$.requestId'))`,
      )
      .all(here) as { id: string }[]
    const add = this.db.prepare('insert into main.events (thread_id, seq, at, body) values (?, ?, ?, ?)')
    let seq = last
    const say = (event: Record<string, unknown>) => add.run(here, ++seq, Date.now(), JSON.stringify(event))
    for (const { id: requestId } of asked) say({ kind: 'approvalResolved', requestId, decision: 'expired', message: null })
    if (open) say({ kind: 'turnEnd', turnId: open, status: 'interrupted', costUsd: null, durationMs: 0, error: null })
    return seq
  }

  /**
   * The files that came with messages. A copy on the same disk takes no room where the disk can do that. They are kept
   * here, so that they are still there without the other app.
   */
  #files(id: string, here: string) {
    if (/^[\w-]{1,80}$/.test(id)) this.#folder(join(this.from, 'attachments', id), join(this.to, 'attachments', here))
  }
  #folder(from: string, to: string) {
    if (!existsSync(from)) return
    mkdirSync(to, { recursive: true, mode: 0o700 })
    for (const one of readdirSync(from, { withFileTypes: true })) {
      const [there, here] = [join(from, one.name), join(to, one.name)]
      if (one.isDirectory()) this.#folder(there, here)
      // No link is followed: it could lead anywhere.
      else if (one.isFile() && !existsSync(here)) {
        try {
          // Under its name only once it is whole.
          copyFileSync(there, `${here}.part`, constants.COPYFILE_FICLONE)
          chmodSync(`${here}.part`, 0o600)
          renameSync(`${here}.part`, here)
          this.so.files++
          this.so.bytes += statSync(here).size
        } catch (error) {
          rmSync(`${here}.part`, { force: true })
          if (full(error)) throw error
          this.so.missing++
        }
      }
    }
  }

  #room(): boolean {
    const { bavail, bsize } = statfsSync(this.to)
    return bavail * bsize > statSync(join(this.from, STORE)).size + this.spare
  }
}

const BUSY = new Set(['starting', 'running', 'approval'])
const full = (error: unknown) => /disk is full|ENOSPC/.test(String(error))
const renamed = (from: string) => {
  const value = json(from)
  return typeof value.threadId === 'string' ? JSON.stringify({ ...value, threadId: idHere(value.threadId) }) : null
}
function json(text: string): Record<string, unknown> {
  try {
    const value: unknown = JSON.parse(text)
    return value && typeof value === 'object' ? (value as Record<string, unknown>) : {}
  } catch {
    return {}
  }
}

/** The other app's folder that a session works in. */
const folderOf = ({ worktree }: Row) => {
  const value = json((worktree as string | null) ?? '')
  return value.borrowed === true ? (value.path as string) : null
}

/**
 * The other app's worktree, marked twice. An engine that knows `borrowed` works in it and never removes the folder, its
 * branch or the saved points. One that does not sees a worktree that is gone: the session can be read, and Delete finds
 * nothing to remove.
 */
function borrowed(worktree: string | null): string | null {
  const value = json(worktree ?? '')
  // The other app removed it itself.
  if (value.removed === true) return worktree
  return typeof value.path === 'string' && typeof value.branch === 'string' ? JSON.stringify({ ...value, removed: true, borrowed: true }) : null
}
