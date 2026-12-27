import { strict as assert } from 'node:assert'
import { appendFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { bakery, change, dataDir, type Engine, folderOf, git, home, installed, logged, other, ours, points, refs, runSteps, until } from './carry-rig'

// After an update that replaced the installed app, the folders that it made are the sessions' own, and Delete asks
// about them as about every other. Before that, and whenever it is not certain, they stay borrowed. Two real engines.
//
//   NEXUS_HOST_BINARY=<nexus-host with `ownWorktrees`> npx tsx --tsconfig tsconfig.node.json dev/core-own-folders.ts [words of the steps to run]

const { ownFolders } = await import('../src/host/carry/own')
const own = (mine: Engine, replaced = true) => ownFolders({ from: other, to: dataDir(), replaced, engine: mine.local! })

interface Old {
  project: string
  /** Its work is nowhere else. */
  full: { id: string; folder: string }
  /** All of it is on a remote. */
  pushed: { id: string; folder: string }
}
/** The installed app with two sessions, each in a worktree. */
async function oldApp(name: string): Promise<Old & { theirs: Engine }> {
  const theirs = await installed()
  const project = bakery(name)
  const remote = join(home, `${name}.git`)
  git(home, 'init', '-q', '--bare', '-b', 'main', remote)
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
  appendFileSync(join(full.folder, 'README.md'), 'not staged\n')
  writeFileSync(join(full.folder, 'new.txt'), 'nowhere else\n')
  writeFileSync(join(pushed.folder, 'pie.txt'), 'pie\n')
  git(pushed.folder, 'add', '.')
  git(pushed.folder, 'commit', '-q', '-m', 'Pie')
  git(pushed.folder, 'push', '-q', '-u', 'origin', 'HEAD')
  return { project, full, pushed, theirs }
}
const inside = ({ folder }: { folder: string }) => [git(folder, 'status', '--porcelain', '--ignored'), git(folder, 'rev-parse', 'HEAD'), git(folder, 'symbolic-ref', 'HEAD'), readFileSync(join(folder, 'README.md'), 'utf8')]
/** Both folders, the branches and the saved points: what the call itself must not touch. */
const whole = ({ project, full, pushed }: Old) => [inside(full), inside(pushed), refs(project), git(project, 'worktree', 'list')]
const borrowed = async (mine: Engine) => Object.fromEntries((await mine.call('listSessions', { details: true })).rows.map((row) => [row.title, !!row.details?.worktree?.borrowed]))
const YES = { Full: true, Pushed: true }
const NO = { Full: false, Pushed: false }
const refused = async (work: Promise<unknown>) => {
  try {
    await work
  } catch (error) {
    return error as Error & { code?: string }
  }
  throw new Error('it was not refused')
}
const pointsHere = async (old: Old, mine: Engine) => {
  for (const [title, { id }] of [['Full', old.full], ['Pushed', old.pushed]] as const) {
    const here = (await mine.one(title)).id
    await until('our saved points', () => points(old.project, here) && points(old.project, here) === points(old.project, id))
  }
}

await runSteps({
  'not certain that an update replaced it: nothing is called': async () => {
    const old = await oldApp('cakes')
    await old.theirs.end()
    const mine = await ours()
    await pointsHere(old, mine)
    const before = whole(old)
    await own(mine, false)
    // An engine without the word.
    await ownFolders({ from: other, to: dataDir(), replaced: true, engine: { offers: () => false, ask: () => assert.fail('it was asked') } })
    assert.deepEqual([await borrowed(mine), whole(old)], [YES, before])
    await mine.call('deleteSession', { session: (await mine.one('Full')).id, discardUncommitted: true })
    assert.ok(existsSync(join(old.full.folder, 'new.txt')), 'the delete left it alone')
    await mine.end()
  },
  'replaced: Delete asks about work that is nowhere else, and then takes the folder': async () => {
    const old = await oldApp('pies')
    await old.theirs.end()
    let mine = await ours()
    await pointsHere(old, mine)
    const before = whole(old)
    await own(mine)
    assert.deepEqual([await borrowed(mine), whole(old)], [NO, before], 'the call itself')
    // Twice, and after a new start, which brings over what is new.
    await own(mine)
    await mine.end()
    mine = await ours()
    await own(mine)
    assert.deepEqual([await borrowed(mine), whole(old)], [NO, before], 'after a new start')
    const [full, pushed] = [await mine.one('Full'), await mine.one('Pushed')]
    console.log(`  Delete says: ${(await refused(mine.call('deleteSession', { session: full.id }))).message}`)
    assert.deepEqual(whole(old), before, 'after the question')
    await mine.call('deleteSession', { session: pushed.id })
    assert.deepEqual([existsSync(old.pushed.folder), inside(old.full)], [false, before[0]], 'only the one that is deleted')
    await mine.call('deleteSession', { session: full.id, discardUncommitted: true })
    assert.ok(!existsSync(old.full.folder))
    for (const id of [full.id, pushed.id, old.full.id, old.pushed.id]) assert.equal(points(old.project, id), '', `saved points of ${id}`)
    await mine.end()
  },
  'the older app still runs: refused as a whole, and done once it has ended': async () => {
    const old = await oldApp('tarts')
    const mine = await ours()
    // Not the saved points: that app writes one after each turn, while this one runs.
    const both = () => [inside(old.full), inside(old.pushed), git(old.project, 'branch', '-v'), git(old.project, 'worktree', 'list')]
    const before = both()
    await own(mine)
    assert.deepEqual([await borrowed(mine), both()], [YES, before])
    assert.match(logged(), /it still runs, so they stay as they are/)
    await old.theirs.say(old.pushed.id, 'still here')
    await old.theirs.end()
    await own(mine)
    assert.deepEqual([await borrowed(mine), both()], [NO, before])
    await mine.end()
  },
  'the engine ends in the middle of it, or before this app noted it': async () => {
    const old = await oldApp('buns')
    await old.theirs.end()
    let mine = await ours()
    await pointsHere(old, mine)
    const before = whole(old)
    for (const ms of [0, 2, 5, 10, 20]) {
      const pid = Number(readFileSync(join(dataDir(), 'run', 'host.lock'), 'utf8'))
      const asked = own(mine)
      await new Promise((done) => setTimeout(done, ms))
      process.kill(pid, 'SIGKILL')
      await asked
      await mine.end().catch(() => {})
      assert.deepEqual(whole(old), before, `ended after ${ms} ms`)
      mine = await ours()
      // As if this app had not written it down.
      const db = new DatabaseSync(join(dataDir(), 'workbench.sqlite3'))
      db.exec('pragma busy_timeout = 5000; update electron_carried set owned = null')
      db.close()
    }
    await own(mine)
    assert.deepEqual([await borrowed(mine), whole(old)], [NO, before])
    await mine.end()
  },
  'the older app is used again after all: the folders are borrowed again': async () => {
    const old = await oldApp('rolls')
    await old.theirs.end()
    let mine = await ours()
    await own(mine)
    assert.deepEqual(await borrowed(mine), NO)
    await mine.end()
    change('update threads set updated_at = (unixepoch() + 60) * 1000')
    mine = await ours()
    assert.deepEqual(await borrowed(mine), YES)
    await own(mine)
    assert.deepEqual(await borrowed(mine), YES)
    await mine.call('deleteSession', { session: (await mine.one('Full')).id, discardUncommitted: true })
    assert.ok(existsSync(join(old.full.folder, 'new.txt')))
    await mine.end()
  },
})
