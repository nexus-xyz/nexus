import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { carry, idHere, UnknownStore } from './copy'
import { carryPoints } from './points'

// What the other store knows of a session's origin comes along in our own list, and nowhere else. All made up.

const FIRST = `
  create table projects (id text primary key, name text not null, path text not null, added_at integer not null);
  create table threads (id text primary key, project_id text not null, scope text not null, title text not null, agent text not null, model text, permission_mode text not null, via text not null,
    status text not null, cost_usd real, native_id text not null, native_started integer not null, nexus_sessions text not null default '[]', created_at integer not null, updated_at integer not null, archived integer not null default 0);
  create table events (thread_id text not null, seq integer not null, at integer not null, body text not null, primary key (thread_id, seq)) without rowid;
  insert into projects values ('p', 'Shop', '/made-up/shop', 1);`
const MARKS = 'alter table threads add column owner_identity text;'
const PEOPLE = 'create table sign_in_people (identity text primary key, person text not null);'
const SYNCED = 'create table session_sync_threads (thread_id text primary key, scope text not null, owner text not null, sync_id text not null unique);'

let from: string
let to: string
beforeEach(() => {
  const home = mkdtempSync(join(tmpdir(), 'nexus-carry-'))
  ;[from, to] = [join(home, 'old'), join(home, 'new')]
  mkdirSync(from)
})
afterEach(() => vi.restoreAllMocks())

function inside<T>(folder: string, work: (db: DatabaseSync) => T): T {
  const db = new DatabaseSync(join(folder, 'workbench.sqlite3'))
  try {
    return work(db)
  } finally {
    db.close()
  }
}
const old = (sql: string) => inside(from, (db) => db.exec(sql))
const session = (id: string, more: Record<string, string> = {}) => {
  const row = { id, project_id: 'p', scope: 'gw|org_a', title: id, agent: 'claude', permission_mode: 'default', via: 'subscription', status: 'idle', native_id: `n_${id}`, native_started: 1, created_at: 1, updated_at: 1, ...more }
  inside(from, (db) => db.prepare(`insert into threads (${Object.keys(row).join(', ')}) values (${Object.keys(row).map(() => '?').join(', ')})`).run(...Object.values(row)))
}
const bring = () => expect(carry(from, to, { spare: 0 })).toMatchObject({ failed: 0, left: 0 })
const origin = (id: string) => inside(to, (db) => ({ ...db.prepare('select ran_as, ran_person, synced_person from electron_carried where id = ?').get(id) }))
/** What the engine sees of it. */
const engines = (id: string) => inside(to, (db) => db.prepare('select owner_identity as mark from threads where id = ?').get(idHere(id)) as { mark: string | null })
const NOTHING = { ran_as: null, ran_person: null, synced_person: null }

it('keeps the mark of the sign-in and both people, each in its own column, and gives the engine none', () => {
  old(FIRST + MARKS + PEOPLE + SYNCED)
  session('ran', { owner_identity: 'mark-1' })
  session('unasked', { owner_identity: 'mark-2' })
  session('nobody', { owner_identity: 'mark-3' })
  session('synced')
  session('both', { owner_identity: 'mark-1' })
  session('elsewhere')
  session('plain')
  old(`insert into sign_in_people values ('mark-1', 'usr_ada'), ('mark-3', '');
    insert into session_sync_threads values ('synced', 'gw|org_a', 'usr_bob', 's1'), ('both', 'gw|org_a', 'usr_bob', 's2'), ('elsewhere', 'gw|org_b', 'usr_bob', 's3');`)
  bring()
  expect(origin('ran')).toEqual({ ran_as: 'mark-1', ran_person: 'usr_ada', synced_person: null })
  expect(origin('unasked')).toEqual({ ...NOTHING, ran_as: 'mark-2' })
  expect(origin('nobody')).toEqual({ ...NOTHING, ran_as: 'mark-3' })
  expect(origin('synced')).toEqual({ ...NOTHING, synced_person: 'usr_bob' })
  expect(origin('both')).toEqual({ ran_as: 'mark-1', ran_person: 'usr_ada', synced_person: 'usr_bob' })
  // Stored for another organization than the one the session is in.
  expect(origin('elsewhere')).toEqual(NOTHING)
  expect(origin('plain')).toEqual(NOTHING)
  for (const id of ['ran', 'unasked', 'nobody', 'synced', 'both', 'elsewhere', 'plain']) expect(engines(id)).toEqual({ mark: null })
})

it.each([
  ['neither the column nor the tables', '', {}, NOTHING],
  ['the column and no tables', MARKS, { owner_identity: 'mark-1' }, { ...NOTHING, ran_as: 'mark-1' }],
  ['only the table of stored sessions', `${SYNCED} insert into session_sync_threads values ('one', 'gw|org_a', 'usr_bob', 's1');`, {}, { ...NOTHING, synced_person: 'usr_bob' }],
  ['tables of another kind', `${MARKS} create table sign_in_people (name text); create table session_sync_threads (name text);`, { owner_identity: 'mark-1' }, { ...NOTHING, ran_as: 'mark-1' }],
])('a store with %s comes over', (_name, more, row, expected) => {
  old(FIRST + more)
  session('one', row)
  bring()
  expect(origin('one')).toEqual(expected)
  // A second start as well.
  bring()
  expect(origin('one')).toEqual(expected)
})

it('a person who is named later is filled in, and a newer part brings its own mark', () => {
  old(FIRST + MARKS + PEOPLE + SYNCED)
  session('one', { owner_identity: 'mark-1' })
  bring()
  old("insert into sign_in_people values ('mark-1', 'usr_ada'), ('mark-2', 'usr_bob'); insert into session_sync_threads values ('one', 'gw|org_a', 'usr_ada', 's1')")
  bring()
  expect(origin('one')).toEqual({ ran_as: 'mark-1', ran_person: 'usr_ada', synced_person: 'usr_ada' })
  old("update threads set owner_identity = 'mark-2', updated_at = 2")
  bring()
  expect(origin('one')).toEqual({ ran_as: 'mark-2', ran_person: 'usr_bob', synced_person: 'usr_ada' })
  // The person went on with it here: what the other app does later is not in this copy, and neither is who did it.
  inside(to, (db) => db.exec('update threads set native_started = 1'))
  old("update threads set owner_identity = 'mark-1', updated_at = 3")
  bring()
  expect(origin('one')).toEqual({ ran_as: 'mark-2', ran_person: 'usr_bob', synced_person: 'usr_ada' })
  expect(engines('one')).toEqual({ mark: null })
})

it('a list from before these columns gets them', () => {
  old(FIRST + MARKS + PEOPLE)
  session('one', { owner_identity: 'mark-1' })
  bring()
  inside(to, (db) => ['ran_as', 'ran_person', 'synced_person'].forEach((name) => db.exec(`alter table electron_carried drop column ${name}`)))
  bring()
  expect(origin('one')).toEqual(NOTHING)
})

it('no mark and no person is in what is said to the log', () => {
  const said = (['log', 'warn', 'info', 'error'] as const).map((name) => vi.spyOn(console, name))
  old(FIRST + MARKS + PEOPLE)
  session('one', { owner_identity: 'mark-1' })
  old("insert into sign_in_people values ('mark-1', 'usr_ada')")
  const so = carry(from, to, { spare: 0 })
  expect(JSON.stringify([so, said.map((one) => one.mock.calls)])).not.toMatch(/mark-1|usr_ada/)
})

it('leaves a repository that the system asks about alone, until the person opens a session in it', () => {
  const shop = join(from, '..', 'Documents', 'shop')
  mkdirSync(shop, { recursive: true })
  const git = (...words: string[]) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...words], { cwd: shop, encoding: 'utf8' })
  git('init', '-q')
  git('commit', '-q', '--allow-empty', '-m', 'First')
  for (const id of ['one', 'two']) git('update-ref', `refs/nexus/checkpoints/${id}/1`, 'HEAD')
  old(FIRST)
  old(`update projects set path = '${shop}'`)
  session('one', { updated_at: String(Date.now()) })
  session('two', { updated_at: '1' })
  bring()
  const points = () => git('for-each-ref', '--format=%(refname)', 'refs/nexus/checkpoints').trim().split('\n').length
  const asked: string[] = []
  expect(carryPoints(from, to, { skip: (place) => asked.push(place) > 0 })).toBe(0)
  expect(asked).toEqual([shop])
  expect(points()).toBe(2)
  // An old one too, when it is opened, and no other.
  expect(carryPoints(from, to, { opened: idHere('two') })).toBe(1)
  expect(carryPoints(from, to, { opened: idHere('two') })).toBe(0)
  expect(points()).toBe(3)
  expect(carryPoints(from, to)).toBe(1)
  expect(points()).toBe(4)
})

// Layout 2 of the store also names the person of a session (crates/nexus-workbench/src/store/person.rs).
const WHOSE = `create table session_people (thread_id text primary key, person text, sign_in text);
  create index session_people_sign_in on session_people (sign_in) where sign_in is not null;`
const layout = (number: number, atLeast: number) => `create table if not exists store_layout (id integer primary key check (id = 1), min_writer integer not null); insert or replace into store_layout values (1, ${atLeast}); pragma user_version = ${number};`
const whose = (id: string) => inside(to, (db) => ({ ...db.prepare('select person, sign_in from session_people where thread_id = ?').get(idHere(id)) }))

it('each session of layout 2 keeps its person, and one without stays without', () => {
  old(FIRST + WHOSE + layout(2, 1))
  for (const id of ['ada', 'bob', 'unnamed', 'plain']) session(id)
  old("insert into session_people values ('ada', 'usr_ada', null), ('bob', 'usr_bob', null), ('unnamed', null, 'mark-1')")
  bring()
  expect(whose('ada')).toEqual({ person: 'usr_ada', sign_in: null })
  expect(whose('bob')).toEqual({ person: 'usr_bob', sign_in: null })
  expect(whose('unnamed')).toEqual({ person: null, sign_in: 'mark-1' })
  expect(whose('plain')).toEqual({})
  // The engine that opens it next must not make the table a second time, and finds its index.
  inside(to, (db) => {
    expect(db.prepare('pragma user_version').get()).toEqual({ user_version: 2 })
    expect(db.prepare('select min_writer from store_layout').get()).toEqual({ min_writer: 1 })
    expect(db.prepare("select name from sqlite_master where name = 'session_people_sign_in'").all()).toHaveLength(1)
  })
  // The server says later whose the sign-in is. A person that is named already does not change.
  old("update session_people set person = 'usr_eve', sign_in = null where thread_id in ('unnamed', 'ada')")
  bring()
  expect([whose('unnamed'), whose('ada')]).toEqual([{ person: 'usr_eve', sign_in: null }, { person: 'usr_ada', sign_in: null }])
})

it('goes on when the installed app moves from layout 1 to 2: what is new comes, and nothing twice', () => {
  old(FIRST + layout(1, 1))
  session('one')
  session('two')
  bring()
  // Both apps are updated: the engine makes the table here, and names nobody.
  inside(to, (db) => db.exec(WHOSE + layout(2, 1)))
  old(`${WHOSE + layout(2, 1)} insert into session_people values ('one', 'usr_ada', null), ('three', 'usr_bob', null); update threads set title = 'changed', updated_at = 2 where id = 'two'`)
  session('three')
  bring()
  bring()
  expect(inside(to, (db) => db.prepare('select id, title from threads order by title').all().map((row) => ({ ...row })))).toEqual([{ id: idHere('two'), title: 'changed' }, { id: idHere('one'), title: 'one' }, { id: idHere('three'), title: 'three' }])
  expect([whose('one'), whose('two'), whose('three')]).toEqual([{ person: 'usr_ada', sign_in: null }, {}, { person: 'usr_bob', sign_in: null }])
})

it('from an installed app of layout 1, names the people that its next version would, and nobody in doubt', () => {
  old(FIRST + MARKS + PEOPLE + SYNCED)
  bring()
  inside(to, (db) => db.exec(WHOSE + layout(2, 1)))
  // One person alone in org_a, two in org_b, and one of org_c who never got a name.
  const made = { a1: ['org_a', 'ada'], a2: ['org_a', 'ada-2'], b1: ['org_b', 'ada'], b2: ['org_b', 'bob'], b3: ['org_b', 'ada'], c1: ['org_c', 'ada'], c2: ['org_c', 'new'] }
  for (const [id, [org, mark]] of Object.entries(made)) session(id, { scope: `gw|${org}`, owner_identity: mark! })
  session('signed out', { scope: '', owner_identity: 'ada' })
  old("insert into sign_in_people values ('ada', 'usr_ada'), ('ada-2', 'usr_ada'), ('bob', 'usr_bob'); insert into session_sync_threads values ('b3', 'gw|org_b', 'usr_bob', 's1')")
  bring()
  const names = Object.fromEntries([...Object.keys(made), 'signed out'].map((id) => [id, whose(id).person]))
  expect(names).toEqual({ a1: 'usr_ada', a2: 'usr_ada', b1: undefined, b2: undefined, b3: 'usr_bob', c1: undefined, c2: undefined, 'signed out': undefined })
})

it('a layout from after this app comes only when it says that this app may read it', () => {
  old(FIRST + layout(7, 7))
  session('one')
  expect(() => carry(from, to, { spare: 0 })).toThrow(UnknownStore)
  expect(inside(to, (db) => db.prepare("select name from sqlite_master where type = 'table'").all())).toEqual([])
  old(layout(7, 6))
  expect(carry(from, to, { spare: 0 })).toMatchObject({ added: 1, newer: 7 })
})

it('an incognito session never comes over', () => {
  old(FIRST + 'create table incognito_sessions (thread_id text primary key, deleted integer not null default 0);')
  session('kept')
  session('private')
  inside(from, (db) => db.prepare('insert into incognito_sessions (thread_id) values (?)').run('private'))
  bring()
  const here = (id: string) => inside(to, (db) => !!db.prepare('select 1 from threads where id = ?').get(idHere(id)))
  expect([here('kept'), here('private')]).toEqual([true, false])
})

it('a session that the key pays for until the plan resets comes over as the plan’s', () => {
  old(FIRST + 'create table plan_back (thread_id text primary key, body text not null);')
  for (const id of ['stands in', 'picked another', 'chose the key']) session(id, { via: 'nexus', model: id === 'picked another' ? 'claude-haiku-5-5' : 'claude-opus-5-6' })
  const back = (id: string) => inside(from, (db) => db.prepare('insert into plan_back values (?, ?)').run(id, JSON.stringify({ resetsAt: 1, agent: 'claude', account: null, model: null, named: 'claude-opus-5-6', fast: false })))
  back('stands in')
  back('picked another')
  bring()
  const pays = (id: string) => inside(to, (db) => ({ ...db.prepare('select via, model from threads where id = ?').get(idHere(id)) }))
  expect(pays('stands in')).toEqual({ via: 'subscription', model: null })
  expect(pays('picked another')).toEqual({ via: 'subscription', model: 'claude-haiku-5-5' })
  expect(pays('chose the key')).toEqual({ via: 'nexus', model: 'claude-opus-5-6' })
})
