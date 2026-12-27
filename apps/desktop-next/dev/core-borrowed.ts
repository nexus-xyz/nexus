import { strict as assert } from 'node:assert'
import { createHash } from 'node:crypto'
import { appendFileSync, chmodSync, existsSync, lstatSync, mkdirSync, readdirSync, readFileSync, readlinkSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { ask, bakery, change, dataDir, type Engine, folderOf, git, home, installed, oldHost, other, ours, points, refs, runSteps, starts, until } from './carry-rig'

// A session of the installed app that works in a folder of its own is carried over, worked with here and deleted here.
// The folder holds work that is nowhere else, and must be the same afterwards: each file, git's own state, the branches,
// the saved points and everything of that app. All homes, folders and remotes are made up.
//
//   OLD_HOST=<the installed app's nexus-host> NEXUS_HOST_BINARY=<ours> npx tsx --tsconfig tsconfig.node.json dev/core-borrowed.ts [words of the steps to run]
//
// OLD_HOST is also the engine from before `worktree.borrowed` (nexus #3037). Without it that step is left out.

const hash = (file: string) => createHash('sha256').update(readFileSync(file)).digest('hex')
/** Every file below, git's too: what it holds, its mode and when it was changed. */
function files(folder: string, skip: (name: string) => boolean = () => false): Record<string, string> {
  if (!existsSync(folder)) return { '.': 'gone' }
  return Object.fromEntries(
    (readdirSync(folder, { recursive: true }) as string[])
      .filter((name) => !skip(name))
      .toSorted()
      .map((name) => {
        const at = lstatSync(join(folder, name))
        const holds = at.isSymbolicLink() ? readlinkSync(join(folder, name)) : at.isFile() ? hash(join(folder, name)) : 'folder'
        return [name, `${at.mode.toString(8)} ${holds}${at.isFile() ? ` ${at.mtimeMs}` : ''}`]
      }),
  )
}

interface Old {
  project: string
  remote: string
  /** The session with work that is nowhere else, and one whose work is all pushed: that one a clean-up would take. */
  full: { id: string; folder: string }
  pushed: { id: string; folder: string }
}
/** Everything that must stay. `but`: our own session, whose saved points may be there while it is. */
function whole({ project, remote, full, pushed }: Old, but: string[] = []) {
  const inside = ({ folder }: { folder: string }) => ({
    files: files(folder),
    ...(existsSync(folder) && {
      status: git(folder, '--no-optional-locks', 'status', '--porcelain', '--ignored'),
      staged: git(folder, 'ls-files', '--stage'),
      head: git(folder, 'rev-parse', 'HEAD'),
      branch: git(folder, 'symbolic-ref', 'HEAD'),
      moves: git(folder, 'reflog', 'show', 'HEAD'),
    }),
  })
  return {
    full: inside(full),
    pushed: inside(pushed),
    project: files(project, (name) => name === '.git' || name.startsWith('.git/')),
    settings: files(join(project, '.git', 'info')),
    config: readFileSync(join(project, '.git', 'config'), 'utf8'),
    stash: git(project, 'stash', 'list'),
    worktrees: git(project, 'worktree', 'list', '--porcelain'),
    refs: refs(project)
      .split('\n')
      .filter((line) => !but.some((id) => line.includes(`refs/nexus/checkpoints/${id}/`))),
    remote: refs(remote),
    // SQLite's two files come and go with a reader (dev/core-carry.ts).
    app: files(other, (name) => /sqlite3-(wal|shm)$/.test(name)),
  }
}

/** The installed app with two sessions, each in a worktree, and closed. */
async function oldApp(name: string): Promise<Old> {
  const theirs = await installed()
  const project = bakery(name)
  const remote = join(home, `${name}.git`)
  git(home, 'init', '-q', '--bare', '-b', 'main', remote)
  writeFileSync(join(project, '.gitignore'), 'secret.txt\nbuild/\n')
  writeFileSync(join(project, 'cake.txt'), 'cake\n')
  writeFileSync(join(project, 'bread.txt'), 'bread\n')
  git(project, 'add', '.')
  git(project, 'commit', '-q', '-m', 'Recipes')
  git(project, 'remote', 'add', 'origin', remote)
  git(project, 'push', '-q', '-u', 'origin', 'main')
  git(project, 'remote', 'set-head', 'origin', 'main')
  const { project: added } = await theirs.call('addProject', { folder: project, picked: true })
  const start = async (title: string) => {
    const id = await theirs.start(added.id, `hello from ${title}`, title, { worktree: true })
    await theirs.idle(id)
    return { id, folder: folderOf(id) }
  }
  const [full, pushed] = [await start('Full'), await start('Pushed')]

  const at = (name: string) => join(full.folder, name)
  // Put aside.
  writeFileSync(at('bread.txt'), 'an idea\n')
  git(full.folder, 'stash', 'push', '-q', '-m', 'an idea')
  // Two commits that are not pushed.
  for (const n of [1, 2]) {
    appendFileSync(at('cake.txt'), `layer ${n}\n`)
    git(full.folder, 'commit', '-q', '-a', '-m', `Layer ${n}`)
  }
  // Staged, and more in the same file that is not. A new file that is staged, and one that git does not know.
  appendFileSync(at('cake.txt'), 'staged\n')
  writeFileSync(at('staged.txt'), 'new and staged\n')
  git(full.folder, 'add', 'cake.txt', 'staged.txt')
  appendFileSync(at('cake.txt'), 'not staged\n')
  rmSync(at('bread.txt'))
  writeFileSync(at('new.txt'), 'nowhere else\n')
  writeFileSync(at('run.sh'), '#!/bin/sh\n')
  chmodSync(at('run.sh'), 0o750)
  symlinkSync('new.txt', at('link'))
  // Ignored.
  writeFileSync(at('secret.txt'), 'made up\n')
  mkdirSync(at('build'))
  writeFileSync(at('build/out.bin'), 'built\n')
  // Saved points that hold all this.
  await theirs.say(full.id, 'and once more')
  writeFileSync(join(pushed.folder, 'pie.txt'), 'pie\n')
  git(pushed.folder, 'add', '.')
  git(pushed.folder, 'commit', '-q', '-m', 'Pie')
  git(pushed.folder, 'push', '-q', '-u', 'origin', 'HEAD')
  await theirs.end()
  // So long without activity that a clean-up takes it.
  change("update threads set updated_at = updated_at - 40 * 86400000, listed_at = listed_at - 40 * 86400000")
  for (const { id } of [full, pushed]) assert.ok(points(project, id), 'no saved points to look at')
  const status = git(full.folder, 'status', '--porcelain', '--ignored')
  for (const line of ['MM cake.txt', 'A  staged.txt', ' D bread.txt', '?? new.txt', '!! secret.txt', '!! build/']) assert.ok(status.includes(line), `${line} is not in\n${status}`)
  assert.ok(git(full.folder, 'log', '--oneline', 'origin/main..HEAD').trim().split('\n').length === 2 && git(project, 'stash', 'list').trim())
  return { project, remote, full, pushed }
}

const RULES = { merged: true, archived: true, idleDays: 1 }
/** As the page reads it: the list says it only when it is asked for the details. */
const worktreeOf = async (mine: Engine, title: string) => (await mine.call('listSessions', { details: true })).rows.find((row) => row.title === title)!.details!.worktree
/** Nothing of ours is left of it: no row, nothing that was said, no file, no saved point. */
function gone({ project }: Old, id: string) {
  for (const [table, column] of [['threads', 'id'], ['events', 'thread_id'], ['events_fts', 'thread_id']]) assert.equal(ask<{ n: number }>(dataDir(), `select count(*) as n from ${table} where ${column} = ?`, id)[0]!.n, 0, `${table} still has it`)
  assert.ok(!existsSync(join(dataDir(), 'attachments', id)), 'its files')
  assert.equal(points(project, id), '', 'its own saved points')
}
const pointsHere = (old: Old, id: string, there: string) => until('our saved points', () => points(old.project, id) && points(old.project, id) === points(old.project, there))
const refused = async (work: Promise<unknown>) => {
  try {
    await work
  } catch (error) {
    return (error as Error).message
  }
  throw new Error('it was not refused')
}

/** All that a person can do here with both sessions but go on: archive, clean up, take the worktree away, delete. */
async function through(old: Old, mine: Engine, before: ReturnType<typeof whole>, removeSays: RegExp) {
  const [full, pushed] = [await mine.one('Full'), await mine.one('Pushed')]
  const ids = [full.id, pushed.id]
  const same = (after: string) => assert.deepEqual(whole(old, ids), before, `after ${after}`)
  for (const { id } of [full, pushed]) assert.match(await refused(mine.call('changeSessionWorktree', { session: id, change: 'remove' })), removeSays)
  same('Remove worktree')
  for (const { folder } of [old.full, old.pushed]) await refused(mine.local!.v1('wb_worktree_remove_orphan', { path: folder }))
  assert.deepEqual(await mine.local!.v1('wb_worktrees', {}), [], 'the list of worktrees')
  same('a removal by its path')
  // Idle for 40 days, then archived too.
  const sweep = async () => ((await mine.local!.v1('wb_worktree_cleanup', { rules: RULES })) as { removed: unknown[] }).removed
  assert.deepEqual(await sweep(), [])
  same('a clean-up')
  for (const { id } of [full, pushed]) await mine.call('updateSession', { session: id, archived: true })
  same('an archive')
  assert.deepEqual(await sweep(), [])
  same('a clean-up of what is archived')
  return { full, pushed, same }
}

const steps: Record<string, () => Promise<void>> = {
  'one turn that changes no file, and a delete': async () => {
    const old = await oldApp('cakes')
    const before = whole(old)
    let mine = await ours()
    const { id } = await mine.one('Full')
    await pointsHere(old, id, old.full.id)
    assert.deepEqual(whole(old, [id, (await mine.one('Pushed')).id]), before, 'after the carry')
    const worktree = await worktreeOf(mine, 'Full')
    assert.deepEqual([worktree?.borrowed, !!worktree?.removed], [true, false])
    // As the page opens it.
    await mine.events(id)
    await mine.live(id)
    await mine.call('getSession', { session: id })
    await mine.call('getSessionGit', { session: id } as never)
    await mine.say(id, 'only look')
    assert.equal(starts().at(-1)!.cwd, old.full.folder, 'where the agent worked')
    const ids = [id, (await mine.one('Pushed')).id]
    assert.deepEqual(whole(old, ids), before, 'after a turn')
    // As the page asks for it: no word about work that is lost, as none is.
    await mine.call('deleteSession', { session: id })
    gone(old, id)
    assert.deepEqual(whole(old, ids), before, 'after the delete')
    // "Delete anyway" is the strongest word there is.
    const second = await mine.one('Pushed')
    await mine.say(second.id, 'only look')
    await mine.call('deleteSession', { session: second.id, discardUncommitted: true })
    gone(old, second.id)
    assert.deepEqual(whole(old), before, 'after both are deleted')
    await mine.end()
    mine = await ours()
    assert.deepEqual(await mine.rows(), [], 'it came back')
    await mine.end()
    assert.deepEqual(whole(old), before, 'after the next start')
  },
  'archive, clean-up and Remove worktree': async () => {
    const old = await oldApp('pies')
    const before = whole(old)
    const mine = await ours()
    const { full, pushed } = await through(old, mine, before, /Another app made this session's worktree/)
    // The strongest delete on the one with the work.
    await mine.call('deleteSession', { session: full.id, discardUncommitted: true })
    await mine.call('deleteSession', { session: pushed.id })
    for (const { id } of [full, pushed]) gone(old, id)
    await mine.end()
    assert.deepEqual(whole(old), before, 'after the deletes')
  },
  'an agent changed a file here': async () => {
    const old = await oldApp('tarts')
    const before = whole(old)
    const mine = await ours()
    const { id } = await mine.one('Full')
    await pointsHere(old, id, old.full.id)
    await mine.say(id, 'change a file')
    const ids = [id, (await mine.one('Pushed')).id]
    const changed = whole(old, ids)
    const { full, ...rest } = changed
    const { full: was, ...others } = before
    assert.deepEqual(rest, others, 'something else changed')
    const differ = Object.keys({ ...was.files, ...full.files }).filter((name) => was.files[name] !== full.files[name])
    assert.deepEqual(differ, ['README.md', 'by-the-agent.txt'])
    assert.deepEqual({ ...full, files: {}, status: '' }, { ...was, files: {}, status: '' }, "git's own state")
    await mine.call('deleteSession', { session: id })
    gone(old, id)
    assert.deepEqual(whole(old, ids), changed, 'after the delete')
    assert.ok(readFileSync(join(old.full.folder, 'README.md'), 'utf8').endsWith('by the agent\n'))
    await mine.end()
  },
  'the engine from before the word, and then the new one': async () => {
    const old = await oldApp('rolls')
    const before = whole(old)
    let mine = await ours(undefined, oldHost)
    const { full, pushed, same } = await through(old, mine, before, /no worktree to remove/)
    assert.equal((await worktreeOf(mine, 'Full'))?.removed, true)
    // It saves the row without the word that it does not know.
    for (const { id } of [full, pushed]) await mine.call('updateSession', { session: id, archived: false })
    await mine.call('deleteSession', { session: pushed.id, discardUncommitted: true })
    gone(old, pushed.id)
    same('a delete')
    const said = await refused(mine.call('sendSessionMessage', { session: full.id, text: 'go on' }))
    console.log(`  the engine from before: ${said}`)
    same('a message that is refused')
    await mine.end()
    // The app is updated: the session goes on where it was.
    mine = await ours()
    assert.deepEqual([(await worktreeOf(mine, 'Full'))?.borrowed, (await mine.rows()).length], [true, 1])
    await mine.say(full.id, 'only look')
    assert.equal(starts().at(-1)!.cwd, old.full.folder)
    await mine.end()
    // And back: the older one still leaves it alone.
    mine = await ours(undefined, oldHost)
    await mine.call('deleteSession', { session: full.id, discardUncommitted: true })
    gone(old, full.id)
    await mine.end()
    assert.deepEqual(whole(old), before, 'after all')
  },
  'the folder is gone before the start': async () => {
    const old = await oldApp('buns')
    rmSync(old.full.folder, { recursive: true, force: true })
    const before = whole(old)
    let mine = await ours()
    const { id } = await mine.one('Full')
    const ids = [id, (await mine.one('Pushed')).id]
    assert.ok((await mine.events(id)).length > 0, 'it cannot be read')
    // An engine with nexus #3041 says it in the list. One before that does not look at the disk.
    const says = await worktreeOf(mine, 'Full')
    assert.deepEqual([says?.borrowed, (await worktreeOf(mine, 'Pushed'))?.removed ?? false], [true, false])
    console.log(`  the list says that it is gone: ${!!says?.removed}`)
    const words: string[] = []
    try {
      await mine.call('sendSessionMessage', { session: id, text: 'go on' })
      await until('the end of the turn', async () => !(await mine.live(id)).turn, 30_000)
      words.push(...(await mine.events(id)).slice(-3).map(({ event }) => JSON.stringify(event)))
    } catch (error) {
      words.push((error as Error).message)
    }
    console.log(`  a message to it: ${words.join('\n    ')}`)
    assert.deepEqual(whole(old, ids), before, 'after the message')
    await mine.call('deleteSession', { session: id })
    gone(old, id)
    assert.deepEqual(whole(old, ids), before, 'after the delete')
    await mine.end()
    mine = await ours()
    assert.deepEqual((await mine.rows()).map(({ title }) => title), ['Pushed'])
    await mine.end()
  },
  'these checks see it when a folder is not marked': async () => {
    const old = await oldApp('throwaway')
    const before = whole(old)
    /** On this copy only: the worktree counts as our own. */
    const unmark = () => {
      const db = new DatabaseSync(join(dataDir(), 'workbench.sqlite3'))
      db.exec("update threads set worktree = json_remove(json_set(worktree, '$.removed', json('false')), '$.borrowed')")
      db.close()
    }
    const mine = await ours(undefined, undefined, unmark)
    const [full, pushed] = [await mine.one('Full'), await mine.one('Pushed')]
    const swept = ((await mine.local!.v1('wb_worktree_cleanup', { rules: RULES })) as { removed: unknown[] }).removed
    assert.equal(swept.length, 1, 'the clean-up takes the pushed one')
    assert.throws(() => assert.deepEqual(whole(old, [full.id, pushed.id]), before))
    assert.ok(!existsSync(old.pushed.folder) && existsSync(old.full.folder))
    await mine.call('deleteSession', { session: full.id, discardUncommitted: true })
    assert.throws(() => assert.deepEqual(whole(old).full, before.full))
    assert.ok(!existsSync(old.full.folder), 'the delete takes the folder')
    await mine.end()
  },
}

if (!process.env.OLD_HOST) delete steps['the engine from before the word, and then the new one']
await runSteps(steps)
