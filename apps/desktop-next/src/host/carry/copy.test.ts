import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { carry, idHere } from './copy'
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
