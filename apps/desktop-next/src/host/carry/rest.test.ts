import { existsSync, mkdirSync, mkdtempSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { beforeEach, expect, it, vi } from 'vitest'
import { carry, idHere, type Options } from './copy'
import { installation, unsent } from './rest'

// What only one of two apps may have comes over once this one took the other's place. All made up.

const FIRST = `
  create table projects (id text primary key, name text not null, path text not null, added_at integer not null);
  create table threads (id text primary key, project_id text not null, scope text not null, title text not null, agent text not null, model text, permission_mode text not null, via text not null,
    status text not null, cost_usd real, native_id text not null, native_started integer not null, nexus_sessions text not null default '[]', created_at integer not null, updated_at integer not null, archived integer not null default 0, owner_identity text);
  create table events (thread_id text not null, seq integer not null, at integer not null, body text not null, primary key (thread_id, seq)) without rowid;
  create table schedules (id text primary key, scope text not null, project_id text not null, body text not null, token text);
  insert into projects values ('p', 'Shop', '/made-up/shop', 1);`
const OWED = 'create table queued_turns (thread_id text not null, seq integer not null, at integer not null, primary key (thread_id, seq));'
const CUSTOM = `
  create table custom_threads (id text primary key not null, scope text not null, installation blob not null, owner blob not null, profile text not null, revision text not null, native_id text, project_id text not null,
    title text not null, status text not null, run_token blob, created_at integer not null default 0, updated_at integer not null default 0, archived integer not null default 0, pinned integer not null default 0, name text, acted_at integer,
    unique(scope,installation,owner,profile,native_id));
  create table custom_events (thread_id text not null, seq integer not null, at integer not null, body text not null, primary key(thread_id,seq));`

let home: string
let from: string
let to: string
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'nexus-rest-'))
  vi.stubEnv('HOME', home)
  ;[from, to] = [join(home, 'old'), join(home, 'new')]
  mkdirSync(from)
})

function inside<T>(folder: string, work: (db: DatabaseSync) => T): T {
  const db = new DatabaseSync(join(folder, 'workbench.sqlite3'))
  try {
    return work(db)
  } finally {
    db.close()
  }
}
const old = (sql: string) => inside(from, (db) => db.exec(sql))
const here = <T>(sql: string, ...args: string[]) => inside(to, (db) => db.prepare(sql).all(...args).map((row) => ({ ...row })) as T[])
const session = (id: string, events: Record<string, unknown>[], status = 'idle') =>
  inside(from, (db) => {
    db.prepare("insert into threads (id, project_id, scope, title, agent, permission_mode, via, status, native_id, native_started, created_at, updated_at) values (?, 'p', 'gw|org', ?, 'claude', 'default', 'subscription', ?, ?, 1, 1, 1)").run(id, id, status, `n_${id}`)
    events.forEach((event, at) => say(db, id, at + 1, event))
  })
const say = (db: DatabaseSync, id: string, seq: number, event: Record<string, unknown>) => db.prepare('insert into events values (?, ?, ?, ?)').run(id, seq, 100 + seq, JSON.stringify(event))
const bring = (more: Options = {}) => carry(from, to, { spare: 0, whole: true, ...more })
const user = (text: string) => ({ kind: 'user', text })
const start = { kind: 'turnStart', turnId: 'a' }
const end = { kind: 'turnEnd', turnId: 'a', status: 'completed' }
const waits = (id: string) => here<{ seq: number }>('select seq from queued_turns where thread_id = ? order by seq', id).map(({ seq }) => seq)
const log = (id: string) => here<{ seq: number; body: string }>('select seq, body from events where thread_id = ? order by seq', id).map(({ seq, body }) => ({ at: seq, ...(JSON.parse(body) as Record<string, unknown>) }) as Record<string, unknown>)
const line = [user('one'), start, user('two'), user('three')]

it('a message that waits is held here until the person goes on, and only once this app took the place', () => {
  old(FIRST + OWED + "insert into queued_turns values ('s', 3, 103), ('s', 4, -104);")
  session('s', [...line, { kind: 'queueNoticeHold', seq: 4, held: true }], 'running')
  bring({ whole: false })
  const s = idHere('s')
  expect(here("select 1 from sqlite_master where name = 'queued_turns'")).toEqual([])
  bring()
  expect(waits(s)).toEqual([3, 4])
  // The person's own hold stays theirs.
  expect(here('select at from queued_turns order by seq')).toEqual([{ at: 103 }, { at: -104 }])
  expect(log(s).slice(5)).toEqual([
    { at: 6, kind: 'turnEnd', turnId: 'a', status: 'interrupted', costUsd: null, durationMs: 0, error: null },
    { at: 7, kind: 'queueNoticeHold', seq: 3, held: true },
  ])
  expect(here('select delivered_seq as at from threads')).toEqual([{ at: 7 }])
  // Removed here: it does not come back.
  inside(to, (db) => db.exec('delete from queued_turns where seq = 3'))
  bring()
  expect(waits(s)).toEqual([4])
})

it('more was said there: the line is that of the newer log', () => {
  old(FIRST + OWED + "insert into queued_turns values ('s', 3, 103), ('s', 4, 104);")
  session('s', line, 'running')
  bring()
  inside(from, (db) => {
    ;[{ kind: 'queueDelivered', seq: 3 }, end, { kind: 'turnStart', turnId: 'b' }, user('four')].forEach((event, at) => say(db, 's', 5 + at, event))
    db.exec("update threads set updated_at = 2; delete from queued_turns where seq = 3; insert into queued_turns values ('s', 8, 108)")
  })
  bring()
  expect(waits(idHere('s'))).toEqual([4, 8])
  expect(log(idHere('s')).filter(({ kind }) => kind === 'queueNoticeHold')).toHaveLength(2)
})

it('gone on with in both apps: what was said there after comes as a session of its own', () => {
  old(FIRST + OWED)
  session('s', [user('one'), start, end])
  bring({ whole: false })
  inside(to, (db) => db.exec('update threads set native_started = 1'))
  inside(from, (db) => {
    ;[user('two'), { ...start, turnId: 'b' }, user('three')].forEach((event, at) => say(db, 's', 4 + at, event))
    db.exec("update threads set updated_at = 2; insert into queued_turns values ('s', 6, 106)")
  })
  expect(bring()).toMatchObject({ failed: 0, updated: 1 })
  expect(here('select native_started as own from threads order by own')).toEqual([{ own: 0 }, { own: 1 }])
  expect(waits(idHere('s:3'))).toEqual([6])
  // And no third one at the next start.
  bring()
  expect(here('select 1 from threads')).toHaveLength(2)
})

it.each([
  ['sent into a turn that runs', line, [3, 4]],
  ['the turn ended with the app, and the first of them never started', [...line, end], [3, 4]],
  ['the next one started', [...line, end, start], [4]],
  ['taken back, and sent into the turn', [...line, { kind: 'queueCancel', seq: 3 }, { kind: 'queueSteer', seq: 4 }], []],
  ['all were answered', [...line, end, start, end, start, end], []],
  ['from another session', [user('one'), start, { ...user('x'), from: { kind: 'session' } }], []],
  ['held for the agent', [...line, end, { kind: 'queueNoticeHold', seq: 3, held: true }], [3, 4]],
  ['gone back to before them', [...line, { kind: 'rewind', before: 3 }], []],
])('a store from before the list: %s', (_name, events, left) => {
  old(FIRST)
  session('s', events)
  expect(bring()).toMatchObject({ failed: 0 })
  expect(waits(idHere('s'))).toEqual(left)
})

it('one that was sent to a session at rest does not wait', () => expect(unsent([{ seq: 1, at: 1, kind: 'user' }])).toEqual([]))

const body = {
  id: 'one', projectId: 'p', title: 'Morning', prompt: 'Look at the shop', agent: 'claude', permissionMode: 'acceptEdits', via: 'subscription', worktree: true, when: { kind: 'interval', minutes: 60 }, enabled: true, maxRunsPerDay: 12, catchUp: true,
  createdAt: 1, createdBy: 's', anchor: 1, nextRunAt: 5, day: 3, runsOnDay: 2, webhook: true, runs: [{ at: 4, trigger: 'time', status: 'started', threadId: 's' }], active: [{ threadId: 's', at: 4 }], queued: { slot: 4, boot: 'x' }, newField: { kept: true },
}
const schedules = () => here<{ id: string; body: string; token: string }>('select * from schedules').map((row) => ({ ...row, body: JSON.parse(row.body) as Record<string, unknown> }))

it('a schedule comes once, with its webhook and its next time, and without the runs that ended there', () => {
  old(FIRST + "create table sign_in_people (identity text primary key, person text not null); insert into sign_in_people values ('mark', 'usr_ada');")
  session('s', [])
  old("update threads set owner_identity = 'mark'")
  inside(from, (db) => db.prepare("insert into schedules values ('one', 'gw|org', 'p', ?, 'secret')").run(JSON.stringify(body)))
  expect(bring({ whole: false }).schedules).toBe(0)
  expect(bring().schedules).toBe(1)
  const { active: _active, queued: _queued, ...rest } = body
  expect(schedules()).toEqual([{ id: 'one', scope: 'gw|org', project_id: 'p', token: 'secret', body: { ...rest, createdBy: idHere('s'), runs: [{ ...body.runs[0], threadId: idHere('s') }], keptBy: 'mark' } }])
  expect(here('select * from sign_in_people')).toEqual([{ identity: 'mark', person: 'usr_ada' }])
  // The other store keeps it as it was, and one that the person deleted here stays away.
  expect(inside(from, (db) => db.prepare('select body from schedules').get())).toEqual({ body: JSON.stringify(body) })
  inside(to, (db) => db.exec('delete from schedules'))
  expect(bring().schedules).toBe(0)
  expect(schedules()).toEqual([])
})

// Whose a schedule is. One that names nobody is everyone's in its organization.
const PEOPLE = 'create table sign_in_people (identity text primary key, person text not null); create table session_people (thread_id text primary key, person text, sign_in text);'
const THIRD = 'create table schedule_people (schedule_id text primary key, person text, sign_in text);'
const plan = (id: string, scope: string, keptBy?: string) => `insert into schedules values ('${id}', '${scope}', 'p', '${JSON.stringify({ projectId: 'p', enabled: true, ...(keptBy && { keptBy }) })}', null);`
const ran = (id: string, scope: string, by: string | null, made: string | null) => {
  session(id, [user('one'), start, end])
  old(`update threads set scope = '${scope}', owner_identity = ${by ? `'${by}'` : 'null'} where id = '${id}'; ${made ? `insert into session_people (thread_id, person) values ('${id}', '${made}');` : ''}`)
}
const whose = (folder = to) => inside(folder, (db) => db.prepare('select schedule_id as id, person, sign_in from schedule_people order by id').all().map((row) => ({ ...row })))

it('a schedule keeps the person that the older app names, also one that is named later', () => {
  old(FIRST + PEOPLE + THIRD + plan('ada', 'gw|org') + plan('later', 'gw|org') + plan('nobody', 'gw|org') + "insert into schedule_people values ('ada', 'usr_ada', null), ('later', null, 'mark');")
  bring()
  expect(whose()).toEqual([{ id: 'ada', person: 'usr_ada', sign_in: null }, { id: 'later', person: null, sign_in: 'mark' }])
  old("update schedule_people set person = 'usr_bob', sign_in = null where schedule_id = 'later'")
  // Deleted here: its person does not come back without it.
  inside(to, (db) => db.exec("delete from schedules where id = 'ada'; delete from schedule_people where schedule_id = 'ada'"))
  bring()
  expect(whose()).toEqual([{ id: 'later', person: 'usr_bob', sign_in: null }])
})

it('an older app that names nobody: the same people as the engine finds in that store', () => {
  old(FIRST + PEOPLE + "insert into sign_in_people values ('a', 'usr_ada'), ('a2', 'usr_ada'), ('b', 'usr_bob'), ('none', '');")
  ran('s1', 'gw|sure', 'a', 'usr_ada')
  ran('s2', 'gw|two', 'a', 'usr_ada')
  ran('s3', 'gw|two', 'b', null)
  ran('s4', 'gw|unknown', null, null)
  ran('s5', 'gw|kept', 'a', 'usr_ada')
  ran('s6', '|', 'a', 'usr_ada')
  old([plan('sure', 'gw|sure', 'a2'), plan('two', 'gw|two', 'a'), plan('unknown', 'gw|unknown', 'a'), plan('kept', 'gw|kept', 'none'), plan('local', '|', 'a')].join(''))
  // This app's store has the table already, so its engine does not look again.
  mkdirSync(to, { recursive: true })
  inside(to, (db) => db.exec(FIRST.replace(/insert into projects.*/, '') + PEOPLE.replace(/create table sign_in_people[^;]*;/, '') + THIRD))
  expect(bring()).toMatchObject({ failed: 0, schedules: 5 })
  const rule = readFileSync(new URL('../../../../../crates/nexus-workbench/src/store/schedule_person.rs', import.meta.url), 'utf8')
  const [, fill] = /const FILL: &str = "([^"]+)"/.exec(rule)!
  old(THIRD + fill)
  expect(whose(from)).toEqual([{ id: 'sure', person: 'usr_ada', sign_in: null }])
  expect(whose()).toEqual(whose(from))
})

it('with a second copy of the older app somewhere, they are off there', () => {
  old(FIRST)
  inside(from, (db) => db.prepare("insert into schedules values ('one', 'gw|org', 'p', ?, null)").run(JSON.stringify(body)))
  bring({ second: true })
  expect(schedules()[0]!.body.enabled).toBe(true)
  expect(JSON.parse((inside(from, (db) => db.prepare('select body from schedules').get()) as { body: string }).body)).toEqual({ ...body, enabled: false, nextRunAt: null })
})

it('schedules come also where there is no room for the sessions', () => {
  old(FIRST)
  session('s', [])
  inside(from, (db) => db.prepare("insert into schedules values ('one', 'gw|org', 'p', ?, null)").run(JSON.stringify(body)))
  expect(bring({ spare: Number.MAX_SAFE_INTEGER })).toMatchObject({ schedules: 1, added: 0, left: 1 })
})

it('a session of an added agent comes under the mark of this installation, with what was said', () => {
  old(FIRST + CUSTOM)
  mkdirSync(join(from, 'attachments', 'c1'), { recursive: true })
  writeFileSync(join(from, 'attachments', 'c1', 'a.png'), 'x')
  inside(from, (db) => {
    db.prepare("insert into custom_threads (id, scope, installation, owner, profile, revision, native_id, project_id, title, status, run_token, created_at) values ('c1', 'gw|org', ?, ?, 'mine', '1', 'n', 'p', 'Mine', 'running', ?, 5)").run(Buffer.alloc(16, 1), Buffer.alloc(16, 2), Buffer.alloc(16, 3))
    db.prepare("insert into custom_events values ('c1', 1, 1, ?)").run(JSON.stringify({ kind: 'user', text: 'hello', images: [{ path: join(from, 'attachments', 'c1', 'a.png') }] }))
  })
  expect(bring({ whole: false }).custom).toBe(0)
  expect(bring()).toMatchObject({ custom: 1, failed: 0 })
  const own = installation(home, to)!
  const [row] = inside(to, (db) => db.prepare('select id, installation, owner, status, run_token from custom_threads').all()) as { installation: Uint8Array; owner: Uint8Array }[]
  expect({ ...row, installation: Buffer.from(row!.installation).toString('hex'), owner: Buffer.from(row!.owner).toString('hex') }).toEqual({ id: 'c1', installation: own.toString('hex'), owner: '02'.repeat(16), status: 'interrupted', run_token: null })
  const said = JSON.parse(here<{ body: string }>('select body from custom_events')[0]!.body) as { images: { path: string }[] }
  expect(readFileSync(said.images[0]!.path, 'utf8')).toBe('x')
  expect(said.images[0]!.path.startsWith(to)).toBe(true)
  expect(bring().custom).toBe(0)
})

it('the mark of an installation is made once, and only this person can read it', () => {
  mkdirSync(to)
  const made = installation(home, to)!
  expect(made).toHaveLength(16)
  expect(installation(home, to)).toEqual(made)
  expect(installation(home, from)).not.toEqual(made)
  expect(statSync(join(home, '.nexus', 'local-acp')).mode & 0o777).toBe(0o700)
  expect(existsSync(join(home, '.nexus'))).toBe(true)
})
