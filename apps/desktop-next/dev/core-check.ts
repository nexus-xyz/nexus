import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync, statSync } from 'node:fs'
import { mkdir, readFile, writeFile, rm } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { startFake } from './fake/server'
import { launch, needScreen } from './launch'
import { sessionSteps } from './core-sessions'
import { pdfOf } from './fake/pdf'
import { terminalSteps } from './core-terminal'
import { branchingSteps } from './core-branching'
import { changesSteps } from './core-changes'
import { ideSteps } from './core-ide'
import { remoteSteps } from './core-remote'
import { scheduleSteps } from './core-schedules'
import { settingsSteps } from './core-settings'
import { hashOf } from './hash'

// `npm run core:check` (`npm run build` first): the built app against the real engine, in a home of its own. The engine
// runs the engine's `fake-claude`, so no model and no account is used. The fake server does not have the engine's own
// rules, so this is where a difference between the two shows.
//
//   NEXUS_HOST_BINARY=<…/debug/nexus-host> npm run core:check
//   … npm run core:check -- "saves a project" "takes a project"   only these, for steps that need no session before them
//
// `fake-claude` is looked for next to nexus-host, or in NEXUS_FAKE_CLAUDE. Both come from this repository:
//   cargo build -p nexus-host -p nexus-workbench --bins

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
for (const binary of [host, agent]) if (!existsSync(binary)) throw new Error(`There is no ${binary}. Set NEXUS_HOST_BINARY, and NEXUS_FAKE_CLAUDE when it is somewhere else.`)
needScreen()

const fake = await startFake()
const { app, page, home, close } = await launch(fake.at('empty'), '/', async (home) => {
  await mkdir(join(home, 'bin'))
  const words = join(import.meta.dirname, 'core-agent.mjs')
  await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${words}' '${agent}' "$@"\n`, { mode: 0o755 })
  return { NEXUS_HOST_BINARY: host, PATH: `${join(home, 'bin')}:/usr/bin:/bin` }
})

const project = join(home, 'bakery')
await mkdir(project)
await writeFile(join(project, 'README.md'), '# Bakery\n')
const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
git('init', '-b', 'main')
git('config', 'user.name', 'Test')
git('config', 'user.email', 'test@example.com')
git('add', '.')
git('commit', '-m', 'First')
await app.evaluate(({ dialog }, folder) => {
  dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
  dialog.showSaveDialog = () => Promise.resolve({ canceled: false, filePath: `${folder}-saved.md` })
}, project)

// A turn starts a worktree and an agent: on a busy computer that is longer than a page's own wait.
page.setDefaultTimeout(45_000)
const box = page.locator('main textarea:not([inert] *)')
const say = async (text: string) => {
  await box.fill(text)
  await box.press('Enter')
}
// A click that was on its way when the card came up allows nothing, so this one aims first, as a person does.
const allow = async () => {
  const button = page.getByRole('group', { name: /wants to run/ }).getByRole('button', { name: /^Allow( (Ctrl|⌘).*)?$/ })
  await button.waitFor()
  await page.waitForTimeout(1000)
  await button.click()
}
const pane = page.getByRole('complementary', { name: 'Session tools' })
/** The session in the bakery folder, with its side pane on `tool`. */
let bench = ''
/** The first session in the folder, and its worktree. */
let first = { hash: '', tree: '' }
const tool = async (name: string) => {
  await page.evaluate((to) => void (location.hash = to), bench)
  await page.getByRole('log').waitFor()
  if (!(await pane.count())) await page.getByRole('button', { name: 'Show the side pane' }).click()
  const tab = pane.getByRole('tab', { name: new RegExp(`^${name}`) }).first()
  if (!(await tab.count())) {
    await page.getByRole('button', { name: 'Add a tool or a terminal' }).click()
    await page.getByRole('menuitem', { name: new RegExp(`^${name}`) }).click()
  } else await tab.click()
}
const panel = page.getByRole('region', { name: 'Terminal', exact: true })
/** The same session with the terminals under it. */
const terminal = async () => {
  await page.evaluate((to) => void (location.hash = to), bench)
  await page.getByRole('log').waitFor()
  if (!(await panel.count())) await page.getByRole('button', { name: 'Show the terminal' }).click()
}
const until = async (check: () => Promise<boolean> | boolean, what: string) => {
  for (let tries = 0; !(await check()); tries++) {
    assert.ok(tries < 100, what)
    await new Promise((done) => setTimeout(done, 100))
  }
}
// A session works in a worktree of its own, on a branch of its own.
const worktree = () => {
  // git lists them by their paths, which end in a random part: the newest is the folder that was made last.
  const listed = execFileSync('git', ['worktree', 'list', '--porcelain'], { cwd: project, encoding: 'utf8' }).split('\n').filter((line) => line.startsWith('worktree ')).slice(1).map((line) => line.slice('worktree '.length)).filter((path) => existsSync(path))
  assert.ok(listed.length, 'there is no worktree')
  return listed.sort((a, b) => statSync(a).birthtimeMs - statSync(b).birthtimeMs).at(-1)!
}
const log = () => execFileSync('git', ['log', '--format=%s', '-1'], { cwd: worktree(), encoding: 'utf8' }).trim()
const readme = () => readFile(join(worktree(), 'README.md'), 'utf8')

const ide = ideSteps({
  page,
  project,
  tree: () => worktree(),
  open: async () => {
    await page.evaluate((to) => void (location.hash = to), bench)
    await page.getByRole('log').waitFor()
  },
  until: (check, what) => until(check, what),
})

const steps: Record<string, () => Promise<unknown>> = {
  'starts the engine and signs it in': async () => {
    await page.getByText('What should we build?').waitFor()
    for (let tries = 0; !existsSync(join(home, 'nexus', 'run', 'host.lock')); tries++) {
      assert.ok(tries < 200, 'the engine never started')
      await new Promise((done) => setTimeout(done, 100))
    }
  },
  'adds a folder as a project': async () => {
    await page.getByRole('button', { name: 'Open a folder' }).click()
    await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
  },
  ...ide.before,
  'starts a session, asks before a command, and runs it once allowed': async () => {
    await say('use a tool')
    await allow()
    await page.getByText(/^Worked for/).waitFor()
    bench = await hashOf(page)
  },
  'stops a turn': async () => {
    await say('slow')
    // The agent has it. Before that, Stop gives the message back, and there is no turn to go back to (dev/core-stop-race.ts).
    await page.getByRole('log').getByText('Message 2 of this session.').waitFor()
    await box.press('Escape')
    await page.getByText('Stopped by you', { exact: true }).waitFor()
  },
  'rewinds to before a message, and gives its words back': async () => {
    await page.getByRole('log').getByText('slow', { exact: true }).hover()
    await page.getByRole('button', { name: 'Rewind to here' }).last().click()
    await page.getByRole('dialog').getByRole('button', { name: 'Rewind' }).click()
    await page.getByRole('log').getByText('slow', { exact: true }).waitFor({ state: 'detached' })
    for (let tries = 0; (await box.inputValue()) !== 'slow'; tries++) {
      assert.ok(tries < 100, 'the message did not come back to the box')
      await new Promise((done) => setTimeout(done, 100))
    }
    await box.fill('')
  },
  'asks again: the same message goes to the engine, and the old answer is a version': async () => {
    await page.getByRole('button', { name: 'Ask again' }).click()
    await allow()
    await page.getByText('Version 2 of 2').waitFor()
    await page.getByText(/^Worked for/).waitFor()
  },
  'edits a sent message: the engine gets the new words, and the old message is a version': async () => {
    await page.getByRole('log').getByText('use a tool', { exact: true }).last().hover()
    await page.getByRole('button', { name: 'Edit this message' }).last().click()
    const field = page.getByRole('textbox', { name: 'Edit this message' })
    await field.fill('use a tool once more')
    await field.press('Enter')
    await allow()
    await page.getByRole('log').getByText('use a tool once more', { exact: true }).waitFor()
    await page.getByText('Version 3 of 3').waitFor()
    await page.getByText(/^Worked for/).waitFor()
  },
  'shows what the agent wrote in Changes, and commits it': async () => {
    await say('write')
    await page.getByText(/^Worked for/).last().waitFor()
    await tool('Changes')
    // It showed no file once: the folder says whether the agent or the app was to blame.
    await pane.getByText(/msg-\d+\.txt/).filter({ visible: true }).first().waitFor().catch(async (error: Error) => {
      const folder = execFileSync('git', ['status', '--short', '--branch'], { cwd: worktree(), encoding: 'utf8' }).trim()
      const shown = (await pane.innerText()).replace(/\s+/g, ' ').slice(0, 400)
      // Read again: shown now, the app had an old list. Still not there, the engine does not name the file.
      await tool('Files')
      await tool('Changes')
      const later = await pane.getByText(/msg-\d+\.txt/).filter({ visible: true }).first().waitFor({ timeout: 8_000 }).then(() => 'shows it', () => 'still does not')
      throw new Error(`${error.message.split('\n')[0]}\nthe folder ${worktree()}: ${folder}\nthe pane: ${shown}\nopened again it ${later}\nthe agent: ${(await page.getByRole('log').last().innerText()).replace(/\s+/g, ' ').slice(-300)}`)
    })
    await pane.getByRole('textbox', { name: 'Commit message' }).fill('From the app')
    await pane.getByRole('button', { name: 'Commit', exact: true }).click()
    await until(() => log() === 'From the app', `the last commit is "${log()}"`)
    first = { hash: bench, tree: worktree() }
    await pane.getByText('Nothing to commit').waitFor()
    // The folder has no remote: nothing offers to push or to open a pull request.
    await pane.getByRole('button', { name: /^Branch / }).waitFor()
    await page.waitForTimeout(3000)
    assert.equal(await pane.getByRole('button', { name: /^(Push|Open PR|More ways to commit)$/ }).count(), 0, 'a push is offered with no remote')
  },
  ...changesSteps({ page, pane, home, tree: () => worktree(), say: (text) => say(text), tool: (name) => tool(name), until: (check, what) => until(check, what) }),
  'reads a file, saves it, and asks when the disk changed under unsaved text': async () => {
    await tool('Files')
    await pane.getByRole('treeitem', { name: /^README\.md/ }).click()
    await pane.getByRole('button', { name: 'Show source' }).click()
    const editor = pane.locator('.cm-content')
    await editor.getByText('# Bakery').waitFor()
    await editor.click()
    await page.keyboard.press('Control+End')
    await page.keyboard.type('Bread daily.\n')
    await page.keyboard.press('Control+s')
    await until(async () => (await readme()).includes('Bread daily.'), 'the file was not saved')
    await page.keyboard.type('Mine.\n')
    await writeFile(join(worktree(), 'README.md'), '# Bakery\nTheirs.\n')
    await page.keyboard.press('Control+s')
    await pane.getByRole('button', { name: 'Keep my version' }).waitFor()
    assert.equal(await readme(), '# Bakery\nTheirs.\n', 'the change on disk was written over')
    await pane.getByRole('button', { name: 'Keep my version' }).click()
    await until(async () => (await readme()).includes('Mine.'), 'keeping yours did not write it')
  },
  ...ide.within,
  'shows a picture and finds a word far down a long PDF, both read through the engine': async () => {
    // A 1 pixel PNG.
    await writeFile(join(worktree(), 'loaf.png'), Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhWpcqwAAAABJRU5ErkJggg==', 'base64'))
    await writeFile(join(worktree(), 'handbook.pdf'), Buffer.from(pdfOf(60, { 47: 'Feed the sourdough.' }), 'base64'))
    await tool('Files')
    // In a narrow pane the open file covers the list.
    const list = async () => {
      const back = pane.getByRole('button', { name: 'Back to files' })
      await back.or(pane.getByRole('tree', { name: 'Files' })).first().waitFor()
      if (await back.count()) await back.click()
    }
    await list()
    await pane.getByRole('treeitem', { name: /^loaf\.png/ }).click()
    await pane.getByRole('button', { name: 'Actual size' }).waitFor()
    await list()
    await pane.getByRole('treeitem', { name: /^handbook\.pdf/ }).click()
    const pdf = pane.getByRole('document', { name: /^PDF/ })
    await pdf.getByText('Handbook, page 1.').waitFor()
    await pane.getByRole('button', { name: 'Find in this PDF' }).click()
    await pane.getByRole('searchbox', { name: 'Find in this PDF' }).fill('sourdough')
    await pdf.getByText('Handbook, page 47.').waitFor()
    // It changes while it is open, twice in a row, and shows the new pages.
    for (const words of ['Rest the dough.', 'Bake the dough.']) await writeFile(join(worktree(), 'handbook.pdf'), Buffer.from(pdfOf(60, { 47: words }), 'base64'))
    await pane.getByRole('button', { name: 'Read again' }).or(pane.getByRole('button', { name: /^(Reload|Refresh)/ })).first().click()
    await pdf.getByText('Bake the dough.').waitFor()
    // The search is still open, with its words.
    assert.equal(await pane.getByRole('searchbox', { name: 'Find in this PDF' }).inputValue(), 'sourdough')
    await rm(join(worktree(), 'loaf.png'))
    await rm(join(worktree(), 'handbook.pdf'))
  },
  'opens a shell, runs what is typed, and has it still after a reload': async () => {
    // A prompt that goes over the edge, as in a deep folder: bash draws it again when the shell gets another width.
    await writeFile(join(home, '.bashrc'), `PS1='${'folder/'.repeat(12)}$ '\n`)
    // The panel opens with a shell.
    await terminal()
    const screen = panel.locator('.xterm-rows')
    await screen.waitFor()
    // It has the keys, with no press on it: words for a shell never go to the agent.
    await until(() => page.evaluate(() => !!document.activeElement?.closest('.xterm')), 'the new shell does not have the cursor')
    await page.waitForTimeout(400)
    await page.keyboard.type('echo hello-$((40+2))')
    await page.keyboard.press('Enter')
    await screen.getByText('hello-42', { exact: true }).waitFor()
    // A line that goes over the edge is drawn the same way again, not at another width.
    await page.keyboard.type(`echo ${'long '.repeat(20)}end-$((40+3))`)
    await page.keyboard.press('Enter')
    await until(async () => (await screen.innerText()).includes('end-43'), 'the long line was not run')
    const before = (await screen.innerText()).trim()
    await page.reload()
    await page.locator('html[data-ready]').waitFor()
    await page.evaluate('globalThis.__name = (value) => value')
    await terminal()
    await panel.locator('.xterm-rows').getByText('hello-42', { exact: true }).waitFor()
    await until(async () => (await screen.innerText()).trim() === before, `the shell reads differently after the reload than before:\n${before}`)
    await rm(join(home, '.bashrc'))
  },
  ...terminalSteps({ app, page, panel, open: () => terminal(), until: (check, what) => until(check, what) }),
  'asks before a shared command, runs it, and lists it in Commands': async () => {
    await page.evaluate((to) => void (location.hash = to), bench)
    await say('terminal approval')
    // The engine asks as for any tool of the app's server, then runs it in a terminal that the person sees too.
    const card = page.getByRole('group', { name: /wants to run a command in a terminal/ })
    await card.waitFor()
    await page.waitForTimeout(1000)
    await card.getByRole('button', { name: /^Allow( (Ctrl|⌘).*)?$/ }).click()
    await page.getByText(/^Worked for/).last().waitFor()
    await tool('Commands')
    await pane.getByRole('tab', { name: /History/ }).click()
    await pane.getByRole('button', { name: 'echo hi' }).first().waitFor()
    // The person's shell is not one of the commands.
    assert.equal(await pane.getByRole('button', { name: 'Shell', exact: true }).count(), 0)
  },
  'starts a session with no project, in the folder of its own, listed with the others': async () => {
    await page.getByRole('button', { name: 'New session' }).first().click()
    await page.getByRole('main').getByRole('button', { name: 'bakery' }).click()
    await page.getByRole('menuitemcheckbox', { name: 'No project' }).or(page.getByRole('menuitem', { name: 'No project' })).or(page.getByRole('option', { name: 'No project' })).first().click()
    await say('hello from no project')
    await page.getByRole('log').getByText('hello from no project', { exact: true }).waitFor()
    assert.ok(existsSync(join(home, 'nexus', 'run', 'host.lock')))
    assert.ok(existsSync(join(home, 'nexus')), 'there is no folder for sessions with no project')
    assert.equal(await page.getByRole('navigation').getByText('nexus', { exact: true }).count(), 0, 'the folder is listed as a project')
  },
  'makes a git repository of a folder that has none': async () => {
    bench = await hashOf(page)
    await tool('Changes')
    await pane.getByRole('button', { name: 'Run git init' }).click()
    // A failed one says why, and offers it again.
    const failed = pane.getByRole('button', { name: 'Try again' })
    await pane.getByRole('button', { name: /^Branch / }).or(failed).first().waitFor()
    assert.equal(await failed.count(), 0, await pane.innerText())
    await tool('Commands')
    await pane.getByRole('tab', { name: /History/ }).click()
    assert.equal(await pane.getByRole('button', { name: /git init/ }).count(), 0, 'the command is listed as one of the agent’s')
  },
  'asks for a name at the first commit, and goes on with it': async () => {
    // The engine picks the folder for a session with no project.
    const found = execFileSync('find', [home, '-name', '.git', '-type', 'd', '-prune'], { encoding: 'utf8' }).trim().split('\n').filter((path) => path !== join(project, '.git'))
    assert.equal(found.length, 1, `repositories: ${found.join(', ')}`)
    const folder = dirname(found[0]!)
    await writeFile(join(folder, 'hours.txt'), '9 to 5\n')
    await tool('Changes')
    await pane.getByRole('textbox', { name: 'Commit message' }).fill('Add the hours')
    await pane.getByRole('button', { name: 'Commit', exact: true }).click()
    // The file is not the agent's, so that is asked first.
    const yes = page.getByRole('dialog').getByRole('button', { name: /^Commit \d/ })
    await yes.waitFor()
    // It takes no click that was on its way when it came up (ui/aim.ts).
    await page.waitForTimeout(700)
    await yes.click()
    const form = page.getByRole('dialog', { name: 'Name and email for Git' })
    await form.getByRole('textbox', { name: 'Name' }).fill('Ada')
    await form.getByRole('textbox', { name: 'Email' }).fill('ada@example.com')
    await form.getByRole('button', { name: 'Save and commit' }).click()
    await pane.getByText(/^Committed on/).waitFor()
    const by = execFileSync('git', ['log', '-1', '--format=%an %ae %s'], { cwd: folder, encoding: 'utf8' }).trim()
    assert.equal(by, 'Ada ada@example.com Add the hours')
    assert.match(await readFile(join(home, '.gitconfig'), 'utf8'), /ada@example\.com/)
  },
  'shows the session again after a reload': async () => {
    await page.reload()
    await page.getByRole('log').getByText('hello from no project', { exact: true }).waitFor()
  },
  // An engine with the shared rule (nexus #2845) holds it until Resume. The released 0.15.3-beta.6 sends it by itself.
  'after Stop, sends a waiting message once, and never says it waits when it does not': async () => {
    await page.evaluate((to) => void (location.hash = to), bench)
    const log = page.getByRole('log')
    const list = page.getByRole('list', { name: 'Queued messages' })
    await say('slow')
    await page.getByRole('button', { name: 'Stop', exact: true }).waitFor()
    await box.fill('and then this')
    await box.press('Control+Enter')
    await list.getByText('and then this').waitFor()
    await box.press('Escape')
    const held = page.getByText('1 message paused')
    const said = log.getByText('and then this', { exact: true })
    await held.or(said).first().waitFor()
    await page.waitForTimeout(3000)
    if (await held.count()) {
      assert.equal(await said.count(), 0, 'the engine sent the waiting message by itself')
      await page.getByRole('button', { name: 'Resume' }).click()
      await said.waitFor()
    } else assert.equal(await page.getByRole('button', { name: 'Resume' }).count(), 0, 'Resume shows for a message that was sent')
    await list.waitFor({ state: 'detached' })
    assert.equal(await said.count(), 1, 'the waiting message is not there once')
    await until(async () => {
      const said = await log.innerText()
      return said.indexOf('and then this') > said.indexOf('Blocked ·')
    }, 'the resumed message reads as part of the stopped turn')
  },
  'asks a side chat once, and brings its answer back': async () => {
    await page.evaluate((to) => void (location.hash = to), bench)
    const main = page.getByRole('log').first()
    await main.waitFor()
    await say('/side what is in the readme')
    const side = page.locator('[data-drop-zone]')
    await side.getByRole('log').getByText(/^Worked for/).last().waitFor()
    const shown = await side.getByRole('log').innerText()
    assert.equal(shown.split('\n').filter((line) => line === 'what is in the readme').length, 1, `the side question is not there once:\n${shown}`)
    const before = await main.innerText()
    await side.getByRole('button', { name: 'Send to session' }).click()
    await until(async () => (await main.innerText()) !== before, 'nothing came back to the session')
    // Its first message is its name from then on.
    await main.getByText(/Result from the side chat \[what is in the readme\]/).first().waitFor()
    await side.getByRole('button', { name: 'Close' }).click()
  },
  'a side chat runs no command, whatever its session may do, and nobody is asked': async () => {
    await page.evaluate((to) => void (location.hash = to), bench)
    await page.getByRole('log').first().waitFor()
    // The freest mode there is: the side chat must not take it over.
    await page.getByRole('button', { name: /^Permissions: / }).first().click()
    await page.getByRole('menuitemcheckbox', { name: /^Do everything/ }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Do everything' }).click()
    await page.getByRole('button', { name: /^Permissions: Do everything/ }).first().waitFor()
    await say('/side use a tool')
    const side = page.locator('[data-drop-zone]')
    const log = side.getByRole('log')
    await log.getByRole('button', { name: /echo hi/ }).last().click()
    await log.getByText('This is a side chat: it only reads.', { exact: false }).first().waitFor()
    assert.equal(await page.getByRole('button', { name: /^Allow\b/ }).count(), 0, 'a side chat asks for something')
    // After a new start it is beside its session as before, with what was typed, and in no list of sessions.
    await side.locator('textarea').fill('not sent yet')
    await page.waitForTimeout(1_200)
    await page.reload()
    await page.getByRole('log').first().waitFor()
    const chats = page.getByRole('region', { name: 'Side chats' })
    await chats.getByRole('button', { name: /use a tool|Side chat(?!s)/ }).first().or(side.locator('textarea')).first().waitFor()
    assert.equal(await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: /^Side chat/ }).count(), 0, 'a side chat is in the list of sessions')
    if (!(await side.locator('textarea').count())) await chats.getByRole('button', { name: /use a tool|Side chat(?!s)/ }).first().click()
    await until(async () => (await side.locator('textarea').inputValue()) === 'not sent yet', 'what was typed in the side chat is gone')
    await side.getByRole('button', { name: 'Close' }).click()
    await page.getByRole('button', { name: /^Permissions: / }).first().click()
    await page.getByRole('menuitemcheckbox', { name: /^Ask first/ }).click()
    await page.getByRole('button', { name: /^Permissions: Ask first/ }).first().waitFor()
  },
  ...sessionSteps({ page, home, project, say, until, worktree }),
  ...branchingSteps({ page, project, say, until }),
  ...remoteSteps({ page, pane, home, project, bench: () => ((bench = first.hash), first), tool: (name) => tool(name), until: (check, what) => until(check, what) }),
  ...scheduleSteps({ page, until }),
  ...settingsSteps({ page, home, project, say, worktree, until }),
}

let ok = true
// Words after the command: only the steps that have one of them in their name, after the first two.
const words = process.argv.slice(2)
for (const [step, act] of Object.entries(steps).filter(([name], at) => !words.length || at < 2 || words.some((word) => name.includes(word)))) {
  try {
    await act()
    console.log(`✓ ${step}`)
  } catch (error) {
    ok = false
    await mkdir('out/smoke', { recursive: true })
    await page.screenshot({ path: 'out/smoke/core.png' })
    console.error(`✗ ${step}\n${String(error).split('\n').slice(0, 12).join('\n')}\nSee out/smoke/core.png`)
    console.error((await readFile(join(home, 'nexus', 'service.log'), 'utf8').catch(() => 'The engine wrote no log.')).slice(-2000))
    break
  }
}
await page.screenshot({ path: 'out/smoke/core.png' }).catch(() => {})
await close(async () => {
  // The engine outlives the app on purpose. This one is ours: its lock is in our home.
  const pid = Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => ''))
  if (pid > 0) process.kill(pid)
  await new Promise((done) => setTimeout(done, 1000))
})
await fake.close()
process.exit(ok ? 0 : 1)
