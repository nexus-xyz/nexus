import { strict as assert } from 'node:assert'
import { appendFileSync, chmodSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { ask, bakery, begin, change, dataDir, folderOf, GATEWAY, git, gotten, installed, logged, other, ours, points, refs, runSteps, said, searchMessages, signIn, starts, theirRefs, told, until, wait, whole } from './carry-rig'

// The sessions of the installed Nexus app are there in this one, and nothing of that app changes. Two real engines, one
// as that app runs it and one as this app does, each in a made-up home. `steps-agent.mjs` plays Claude Code: no account,
// no model, no window.
//
//   NEXUS_HOST_BINARY=<nexus-host> npx tsx --tsconfig tsconfig.node.json dev/core-carry.ts [words of the steps to run]

/** One session in the other app, which is closed then. Answers what was said. */
async function closedApp(name: string, text: string) {
  const theirs = await installed()
  const { project } = await theirs.call('addProject', { folder: bakery(name), picked: true })
  const id = await theirs.start(project.id, text, 'Closed')
  await theirs.idle(id)
  const talk = await said(theirs, id)
  await theirs.end()
  change('select 1')
  return talk
}
/** A first start here: the session is there with all that was said, search finds it, and it can go on. */
async function same(talk: string[], text: string, goOn = false) {
  const mine = await ours()
  const { id } = await mine.one('Closed')
  assert.deepEqual(await said(mine, id), talk)
  assert.ok((await searchMessages((call, args) => mine.local!.v1(call, args), text)).some(({ session }) => session === id), 'search')
  if (goOn) {
    await mine.say(id, 'and on')
    assert.ok(starts().at(-1)!.args.includes('--fork-session'))
  }
  await mine.end()
  rmSync(dataDir(), { recursive: true, force: true })
}

const steps: Record<string, () => Promise<void>> = {
  'the sessions are there while the other app works, and nothing of it changes': async () => {
    const theirs = await installed()
    const folder = bakery('shop')
    const { project } = await theirs.call('addProject', { folder, picked: true })
    const list = await theirs.call('uploadAttachment', { upload: 'u1', name: 'prices.txt', mediaType: 'text/plain', data: Buffer.from('bread 2\n').toString('base64'), done: true })
    const gone = await theirs.call('uploadAttachment', { upload: 'u2', name: 'gone.txt', mediaType: 'text/plain', data: Buffer.from('gone\n').toString('base64'), done: true })
    const plain = await theirs.start(project.id, 'hello from the shop', 'Plain', { attachments: [list.attachment!, gone.attachment!] })
    await theirs.idle(plain)
    // A turn that failed would test nothing.
    assert.ok(JSON.stringify(await theirs.events(plain)).includes('All done.'), JSON.stringify(await theirs.events(plain)))
    await theirs.call('updateSession', { session: plain, pinned: true })
    const tree = await theirs.start(project.id, 'hello from a worktree', 'In a worktree', { worktree: true })
    await theirs.idle(tree)
    const place = folderOf(tree)
    writeFileSync(join(place, 'cake.txt'), 'cake\n')
    git(place, 'add', '.')
    git(place, 'commit', '-q', '-m', 'Cake')
    const old = await theirs.start(project.id, 'an old one', 'Archived')
    await theirs.idle(old)
    await theirs.call('updateSession', { session: old, archived: true })
    const busy = await theirs.start(project.id, 'take 25 seconds', 'Working')
    await until('a turn', async () => !!(await theirs.live(busy)).turn, 60_000, () => `${starts().length} agents, ${told('take 25')} told, ${gotten()}`)
    await theirs.call('sendSessionMessage', { session: busy, text: 'after that', delivery: 'wait' })
    await wait(500)

    // One that is lost already holds up nothing.
    const files = join(other, 'attachments', plain)
    const names = readdirSync(files, { recursive: true }) as string[]
    assert.ok(names.some((name) => name.endsWith('prices.txt')), names.join())
    rmSync(join(files, names.find((name) => name.endsWith('gone.txt'))!))
    const talk = await said(theirs, plain)

    const [before, was, agents] = [whole(), refs(folder), starts().length]
    let mine = await ours()
    const changed = whole()
    assert.deepEqual(changed.files, before.files, 'files of the other app')
    assert.deepEqual(changed.rows, before.rows, 'rows of the other app')
    assert.deepEqual((await mine.rows()).map(({ title }) => title).toSorted(), ['Archived', 'In a worktree', 'Plain', 'Working'])
    const [here, inTree, stopped] = [await mine.one('Plain'), await mine.one('In a worktree'), await mine.one('Working')]
    assert.equal(here.listing?.pinned, true)
    assert.equal((await mine.one('Archived')).archived, true)
    assert.notEqual(here.id, plain)
    assert.deepEqual(await said(mine, here.id), talk.map((one) => one.replaceAll(files, join(dataDir(), 'attachments', here.id))))
    const kepts = readdirSync(join(dataDir(), 'attachments', here.id), { recursive: true }) as string[]
    const prices = kepts.find((name) => name.endsWith('prices.txt'))!
    assert.equal(readFileSync(join(dataDir(), 'attachments', here.id, prices), 'utf8'), 'bread 2\n')
    assert.ok(!(await said(mine, here.id)).join().includes(other), 'it names a file of the other app')
    const kinds = (id: string) => ask<{ worktree: string }>(dataDir(), 'select worktree from threads where id = ?', id).map(({ worktree }) => JSON.parse(worktree) as { path: string; branch: string; removed: boolean; borrowed: boolean })[0]!
    assert.deepEqual([kinds(inTree.id).path, kinds(inTree.id).removed, kinds(inTree.id).borrowed], [place, true, true])
    // Its saved points have names of their own, and the ones of the other app are as they were.
    const ids = (await mine.rows()).map(({ id }) => id)
    for (const [there, copy] of [[plain, here.id], [tree, inTree.id]] as const) {
      assert.ok(points(folder, there), 'no saved points to look at')
      await until('the saved points', () => points(folder, copy) === points(folder, there))
    }
    assert.equal(theirRefs(folder, ids), was.trim())
    // Nothing goes on by itself, and nothing is sent twice.
    await wait(3_000)
    assert.equal((await mine.live(stopped.id)).turn ?? undefined, undefined, 'it works here too')
    assert.deepEqual((await mine.live(stopped.id)).queue ?? [], [])
    assert.equal(starts().length, agents, 'an agent was started')
    const found = await searchMessages((call, args) => mine.local!.v1(call, args), 'hello from the shop')
    assert.ok(found.some(({ session }) => session === here.id), JSON.stringify(found))

    // The person goes on here. The agent branches its conversation.
    await mine.say(here.id, 'and now here')
    const { args, cwd } = starts().at(-1)!
    assert.ok(args.includes('--fork-session') && args.includes('--resume'), args.join(' '))
    assert.equal(cwd, folder)
    assert.ok(!args.join(' ').includes('bypassPermissions'), args.join(' '))
    assert.deepEqual(await said(theirs, plain), talk, 'the old conversation')
    assert.deepEqual(whole().rows.threads, before.rows.threads, 'the old sessions')
    // And there.
    await theirs.say(plain, 'and now there')
    await theirs.idle(busy)
    await until('what waited is sent', () => told('after that') > 0)
    await theirs.idle(busy)
    assert.equal(told('after that'), 1)

    // Archiving and deleting here leaves that app's worktree, branch and saved points.
    const kept = theirRefs(folder, ids)
    const branch = kinds(inTree.id).branch
    // The other app works meanwhile, and may add points of its own.
    const allThere = (after: string) => assert.deepEqual(kept.split('\n').filter((line) => !refs(folder).includes(line)), [], `gone from the repository after ${after}`)
    await mine.call('updateSession', { session: inTree.id, archived: true })
    await wait(1_000)
    assert.ok(existsSync(join(place, 'cake.txt')))
    allThere('an archive')
    await mine.call('deleteSession', { session: inTree.id, discardUncommitted: true })
    await mine.call('deleteSession', { session: (await mine.one('Archived')).id })
    assert.ok(existsSync(join(place, 'cake.txt')))
    allThere('a delete')
    assert.ok(git(folder, 'branch', '--list', branch).trim(), 'the branch')
    assert.equal(points(folder, inTree.id), '', 'its own saved points stay')
    assert.ok(git(folder, 'worktree', 'list').includes(place))

    // Later: a new one there, one that went on, and a name that the person changed here.
    await mine.call('updateSession', { session: stopped.id, title: 'My name for it' })
    await mine.end()
    await theirs.start(project.id, 'a new one', 'Later').then(theirs.idle)
    mine = await ours()
    assert.deepEqual((await mine.rows()).map(({ title }) => title).toSorted(), ['Later', 'My name for it', 'Plain'])
    assert.deepEqual(await said(mine, stopped.id), await said(theirs, busy))
    const mixed = (await said(mine, here.id)).join()
    assert.ok(mixed.includes('and now here') && !mixed.includes('and now there'), 'one that went on in both')
    // It can still go on.
    await mine.say(stopped.id, 'one more')
    await mine.end()
    await (await ours()).end()
    // What the real update needs to know: which is a copy of which, from where, and whether the person went on with it.
    const carried = ask<{ id: string; here: string; home: string; folder: string | null; went_on: number }>(dataDir(), "select id, here, home, folder, went_on from electron_carried where kind = 'session'")
    const of = (id: string) => carried.find((one) => one.id === id)
    assert.deepEqual({ ...of(plain) }, { id: plain, here: here.id, home: other, folder: null, went_on: 1 })
    assert.deepEqual({ ...of(tree) }, { id: tree, here: inTree.id, home: other, folder: place, went_on: 0 })
    assert.equal(of(busy)!.went_on, 1)
    assert.equal(carried.length, 5)

    // The other app closed: the same.
    await theirs.end()
    const closed = whole()
    mine = await ours()
    assert.equal((await mine.rows()).length, 3)
    await mine.end()
    assert.deepEqual(whole().rows, closed.rows)
  },
  'the other app is closed, also in a folder that nobody can write to': async () => {
    const talk = await closedApp('closed', 'the closed shop')
    assert.deepEqual(readdirSync(other).filter((name) => /sqlite3-(wal|shm)$/.test(name)), [])
    const before = readdirSync(other, { recursive: true }).toSorted()
    chmodSync(other, 0o500)
    try {
      await same(talk, 'the closed shop')
      assert.deepEqual(readdirSync(other, { recursive: true }).toSorted(), before, 'files in a folder that nobody can write to')
    } finally {
      chmodSync(other, 0o700)
    }
    // SQLite's two files are there while a store is read. They hold nothing, and the other app takes them away.
    await same(talk, 'the closed shop')
    const left = readdirSync(other, { recursive: true }).filter((name) => !before.some((one) => String(one) === String(name)))
    assert.deepEqual(left.filter((name) => !/^workbench\.sqlite3-(wal|shm)$/.test(String(name))), [], 'new files')
    if (left.length) assert.equal(statSync(join(other, 'workbench.sqlite3-wal')).size, 0)
    change('select 1')
    assert.deepEqual(readdirSync(other, { recursive: true }).toSorted(), before)
  },
  'the other app is of an older version': async () => {
    const talk = await closedApp('older', 'the older shop')
    // As the first versions had it: no column, table or index that came later.
    const db = new DatabaseSync(join(other, 'workbench.sqlite3'))
    for (const { type, name } of db.prepare("select type, name from sqlite_master where type in ('index', 'trigger') and sql is not null").all() as { type: string; name: string }[]) db.exec(`drop ${type} if exists "${name}"`)
    for (const name of ['events_fts', 'project_defaults', 'store_layout']) db.exec(`drop table if exists ${name}`)
    const base = ['id', 'project_id', 'scope', 'title', 'agent', 'model', 'permission_mode', 'via', 'status', 'cost_usd', 'native_id', 'native_started', 'nexus_sessions', 'context_tokens', 'context_window', 'created_at', 'updated_at', 'archived']
    for (const [table, keep] of [['threads', base], ['projects', ['id', 'name', 'path', 'added_at']]] as const)
      for (const { name } of db.prepare('select name from pragma_table_info(?)').all(table) as { name: string }[]) if (!keep.some((one) => one === name)) db.exec(`alter table ${table} drop column ${name}`)
    db.exec('pragma user_version = 0')
    db.close()
    await same(talk, 'the older shop', true)

    // One that this cannot read is left alone, and said so. The next start brings it, once it can be read.
    for (const [spoil, mend, why] of [
      ['alter table threads rename column via to via2', 'alter table threads rename column via2 to via', 'no via'],
      // Far ahead, so a step that this engine gains does not make it readable.
      ['pragma user_version = 99; create table if not exists store_layout (id integer primary key check (id = 1), min_writer integer not null); insert or replace into store_layout values (1, 99)', 'pragma user_version = 1; update store_layout set min_writer = 1', 'layout 99'],
    ] as const) {
      change(spoil)
      let mine = await ours()
      assert.deepEqual([(await mine.rows()).length, (await mine.call('listProjects', {})).projects.length], [0, 0], why)
      await mine.end()
      assert.ok(logged().includes(why), logged())
      change(mend)
      mine = await ours()
      assert.deepEqual(await said(mine, (await mine.one('Closed')).id), talk)
      await mine.end()
      rmSync(dataDir(), { recursive: true, force: true })
    }
  },
  'a session of an organization that is not signed in shows nowhere': async () => {
    await closedApp('mine', 'the secret cake')
    change(`update threads set scope = '${GATEWAY}|org_other'`)
    const mine = await ours()
    assert.equal(ask<{ n: number }>(dataDir(), 'select count(*) as n from threads where scope like ?', '%|org_other')[0]!.n, 1, 'it did not come over')
    const find = () => searchMessages((call, args) => mine.local!.v1(call, args), 'secret cake')
    assert.deepEqual([await mine.rows(), await find()], [[], []])
    // Not of the store's making: signed in to that organization it is there.
    await mine.client.call('signInEngine', { ...signIn, org: 'org_other' })
    assert.equal((await mine.rows()).length, 1)
    assert.equal((await find()).length, 1)
    await mine.end()
  },
  'another person of the organization sees their own sessions only': async () => {
    await closedApp('two', 'the cake of two')
    // An engine from before layout 2 names nobody, so everyone sees all.
    if (!ask(other, "select 1 from sqlite_master where name = 'session_people'").length) return
    const [made] = ask<{ person: string | null; sign_in: string | null }>(other, 'select person, sign_in from session_people')
    assert.ok(made?.person ?? made?.sign_in, 'the other engine did not say whose it is')
    change("update session_people set person = 'u_ana', sign_in = null")
    let mine = await ours()
    const find = () => searchMessages((call, args) => mine.local!.v1(call, args), 'cake of two')
    assert.deepEqual([await mine.rows(), await find()], [[], []])
    await mine.end()
    // Not lost: it shows to its person.
    const db = new DatabaseSync(join(dataDir(), 'workbench.sqlite3'))
    assert.equal(db.prepare("update session_people set person = ?, sign_in = ? where person = 'u_ana'").run(made!.person, made!.sign_in).changes, 1)
    db.close()
    mine = await ours()
    await mine.one('Closed')
    assert.equal((await find()).length, 1)
    await mine.end()
  },
  'a schedule keeps its person, and nobody else sees it': async () => {
    const theirs = await installed()
    const { project } = await theirs.call('addProject', { folder: bakery('schedules'), picked: true })
    await theirs.call('addSchedule', { project: project.id, prompt: 'Count the bread', title: 'Every day', when: { kind: 'weekly', days: [1], minute: 540 } })
    await theirs.end()
    change('select 1')
    // An engine from before layout 3 names nobody.
    if (!ask(other, "select 1 from sqlite_master where name = 'schedule_people'").length) return
    const [made] = ask<{ person: string | null; sign_in: string | null }>(other, 'select person, sign_in from schedule_people')
    assert.ok(made?.person ?? made?.sign_in, 'the other engine did not say whose it is')
    const titles = async () => {
      const mine = await ours(undefined, undefined, undefined, true)
      const { schedules } = await mine.call('listSchedules', {})
      await mine.end()
      return schedules.map(({ title }) => title)
    }
    assert.deepEqual(await titles(), ['Every day'])
    rmSync(dataDir(), { recursive: true, force: true })
    change("update schedule_people set person = 'u_ana', sign_in = null")
    assert.deepEqual(await titles(), [])
    // Not lost: it shows to its person.
    const db = new DatabaseSync(join(dataDir(), 'workbench.sqlite3'))
    assert.equal(db.prepare("update schedule_people set person = ?, sign_in = ? where person = 'u_ana'").run(made!.person, made!.sign_in).changes, 1)
    db.close()
    assert.deepEqual(await titles(), ['Every day'])
  },
  'thousands of sessions: the start waits for the newest only, and a stop halfway goes on': async () => {
    const theirs = await installed()
    const { project } = await theirs.call('addProject', { folder: bakery('big'), picked: true })
    const first = await theirs.start(project.id, 'long shift 1 of 6', 'The pattern')
    await theirs.idle(first)
    await theirs.end()
    const MANY = 3_000
    const db = new DatabaseSync(join(other, 'workbench.sqlite3'))
    const columns = (db.prepare("select name from pragma_table_info('threads')").all() as { name: string }[]).map(({ name }) => name)
    db.exec('begin')
    for (let n = 0; n < MANY; n++) {
      const id = `t_${n.toString(16).padStart(12, '0')}`
      const but: Record<string, string> = { id: `'${id}'`, title: `'Many ${n}'`, updated_at: `updated_at - ${n + 1} * 1000`, native_id: `'n-${n}'`, name: 'null' }
      db.exec(`insert into threads (${columns.join(', ')}) select ${columns.map((name) => but[name] ?? name).join(', ')} from threads where id = '${first}'`)
      db.exec(`insert into events (thread_id, seq, at, body) select '${id}', seq, at, body from events where thread_id = '${first}'`)
    }
    db.exec('commit')
    const { size } = db.prepare('select page_count * page_size as size from pragma_page_count, pragma_page_size').get() as { size: number }
    db.close()
    rmSync(dataDir(), { recursive: true, force: true })
    mkdirSync(dataDir(), { recursive: true, mode: 0o700 })

    // Stopped after a moment, as when the computer goes off.
    const cut = begin({ from: other, to: dataDir(), scope: `${GATEWAY}|org_acme`, first: 1_500 })
    const count = () => {
      const db = new DatabaseSync(join(dataDir(), 'workbench.sqlite3'), { readOnly: true })
      try {
        return db.prepare('select (select count(*) from threads) as threads, (select count(*) from electron_carried where kind = \'session\') as carried, (select count(distinct thread_id) from events) as logs').get() as Record<string, number>
      } finally {
        db.close()
      }
    }
    await until('the first sessions', () => {
      try {
        return count().threads! > 0
      } catch {
        return false
      }
    }, 60_000)
    await cut.terminate()
    const half = count()
    assert.ok(half.threads! > 0 && half.threads! < MANY, `after the stop: ${JSON.stringify(half)}`)
    assert.ok(half.threads === half.carried && half.threads === half.logs, JSON.stringify(half))

    let late = false
    const started = performance.now()
    const mine = await ours(() => (late = true))
    const ready = Math.round(performance.now() - started)
    const there = (await mine.rows()).length
    // The person works meanwhile.
    const newest = await mine.one('The pattern')
    const saying = performance.now()
    await mine.say(newest.id, 'while the rest comes')
    const answered = Math.round(performance.now() - saying)
    await until('the rest', () => late || count().carried === MANY + 1, 170_000, () => JSON.stringify(count()))
    const all = Math.round(performance.now() - started)
    mine.client.reconnect()
    assert.equal(new Set((await mine.rows()).map(({ id }) => id)).size, MANY + 1)
    await mine.end()
    const again = performance.now()
    const next = await ours()
    const second = Math.round(performance.now() - again)
    assert.equal((await next.rows()).length, MANY + 1)
    await next.end()
    const line = `  ${MANY} sessions, ${Math.round(size / 1e6)} MB: ${half.threads} before the stop; ready in ${ready} ms with ${there} sessions; a message took ${answered} ms meanwhile; all there after ${all} ms; the next start ${second} ms`
    console.log(line)
    if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${line}\n`)
  },
}

await runSteps(steps)
