import { strict as assert } from 'node:assert'
import { execFileSync, spawnSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { _electron, type ElectronApplication, type Page } from 'playwright-core'
import electron from 'electron'
import { fakeEnv } from './env'
import { startFake } from './fake/server'
import { needScreen } from './launch'

// Every action of the sidebar on the built app (`npm run build` first) against the real engine, across a full restart:
//
//   NEXUS_HOST_BINARY=<…/nexus-host> NEXUS_FAKE_CLAUDE=<…/fake-claude> npx tsx dev/core-shell.ts [x10] [words]
//
// With words, only the steps that have one of them in their name, after the first. `x10` does it all ten times, each on
// a new app and a new engine, and says how often it failed.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
for (const binary of [host, agent]) if (!existsSync(binary)) throw new Error(`There is no ${binary}. Set NEXUS_HOST_BINARY and NEXUS_FAKE_CLAUDE.`)
needScreen()

const words = process.argv.slice(2).filter((word) => !/^x\d+$/.test(word))
const rounds = Number(process.argv.find((word) => /^x\d+$/.test(word))?.slice(1) ?? 1)
if (rounds > 1) {
  let failed = 0
  for (let round = 1; round <= rounds; round++) {
    console.log(`Round ${round} of ${rounds}`)
    const { status } = spawnSync(process.execPath, [...process.execArgv, process.argv[1]!, ...words], { stdio: 'inherit', env: { ...process.env, ROUND: `-${round}` } })
    if (status !== 0) failed++
  }
  console.log(`${failed} of ${rounds} rounds failed`)
  process.exit(failed ? 1 : 0)
}

const fake = await startFake()
const { env, home, remove } = await fakeEnv(fake.at('empty'), async (home) => {
  await mkdir(join(home, 'bin'))
  await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${join(import.meta.dirname, 'core-agent.mjs')}' '${agent}' "$@"\n`, { mode: 0o755 })
  return { NEXUS_HOST_BINARY: host, PATH: `${join(home, 'bin')}:/usr/bin:/bin` }
})
const folders = ['bakery', 'mill'].map((name) => join(home, name))
for (const folder of folders) {
  await mkdir(folder)
  await writeFile(join(folder, 'README.md'), '# Here\n')
  const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd: folder, stdio: 'ignore', env: { ...process.env, HOME: home } })
  git('init', '-b', 'main')
  git('add', '.')
  git('commit', '-m', 'First')
}

/** Keeps the last presses, moves of the focus, and menus that came or went. A step that fails prints them: a picture does
 *  not say why a menu is not there. */
const RECORD = `(() => {
  const seen = globalThis.seen = []
  const say = (what) => { seen.push(Math.round(performance.now()) + ' ' + what); if (seen.length > 80) seen.shift() }
  const name = (node) => String(node?.closest?.('[aria-label]')?.getAttribute('aria-label') ?? node?.textContent ?? 'the window').replace(/\\s+/g, ' ').slice(0, 40)
  for (const kind of ['pointerdown', 'pointerup', 'click', 'focusin', 'focusout', 'blur', 'resize']) addEventListener(kind, (event) => (kind !== 'blur' || event.target === window) && say(kind + ' ' + name(event.target)), true)
  const has = (node, what) => node.matches?.(what) || node.querySelector?.(what)
  new MutationObserver((all) => {
    for (const { type, target, addedNodes, removedNodes } of all) {
      if (type === 'attributes') { if (target.matches('[aria-haspopup=menu], [role=menu]')) say(name(target) + ' is ' + target.dataset.state); continue }
      for (const [nodes, how] of [[addedNodes, 'came'], [removedNodes, 'went']]) for (const node of nodes) {
        if (has(node, '[role=menu]')) say('a menu ' + how)
        for (const more of node.querySelectorAll?.('[aria-label^="More for"]') ?? []) say(name(more) + ' ' + how)
      }
    }
  }).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-state'] })
})()`

let app!: ElectronApplication
let page!: Page
async function open() {
  app = await _electron.launch({ executablePath: electron as unknown as string, args: ['.'], env, timeout: 30_000 })
  page = await app.firstWindow()
  page.setDefaultTimeout(45_000)
  await page.locator('html[data-ready]').waitFor()
  await page.evaluate('globalThis.__name = (value) => value')
  await page.evaluate(RECORD)
}

const sidebar = () => page.getByRole('navigation', { name: 'Sessions' })
const row = (title: string) => sidebar().getByRole('button', { name: new RegExp(`^${title}(,|$)`) })
const group = (name: string) => sidebar().getByRole('region', { name, exact: true })
const fold = (name: string) => sidebar().getByRole('button', { name: new RegExp(`^${name} \\d+$`) })
/** Opens a folded list, which may be open already from before. */
async function unfold(name: string) {
  if ((await fold(name).getAttribute('aria-expanded')) !== 'true') await fold(name).click()
}
/** A menu item by its words, with or without its shortcut after them. */
const named = (item: string) => new RegExp(`^${item}( (Ctrl|F\\d).*)?$`)
/** The menu of a row, by the pointer's right button. */
async function act(title: string, item: string) {
  await row(title).first().click({ button: 'right' })
  if (item.startsWith('Move to')) await page.getByRole('menuitem', { name: 'Move', exact: true }).click() // one menu further
  await page.getByRole('menuitem', { name: named(item) }).click()
}
/** The menu of a project or a section. Never with `force`: a list that just moved has another row at the place of the button. */
async function of(name: string, item: string) {
  await group(name).getByRole('button', { name: `More for ${name}`, exact: true }).click()
  await page.getByRole('menuitem', { name: item, exact: true }).click()
}
const open_ = async (folderName: string) => {
  await app.evaluate(({ dialog }, folder) => void (dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })), join(home, folderName))
  await page.getByRole('button', { name: 'New', exact: true }).click()
  await page.getByRole('menuitem', { name: 'New project from a folder…' }).click()
  await group(folderName).waitFor()
}
async function start(project: string, text: string) {
  await group(project).getByRole('button', { name: `New session in ${project}` }).click()
  await page.locator('main textarea:not([inert] *)').fill(text)
  await page.locator('main textarea:not([inert] *)').press('Enter')
  // This session's own log: the one before it also says that it worked.
  await page.getByRole('log').getByText(text, { exact: true }).waitFor()
  await page.getByRole('log').getByText(/^Worked for/).last().waitFor()
  await row(text).waitFor()
}
/** The rows' names, top to bottom, without their menu buttons. */
const titles = () => sidebar().locator('[data-session] button:not([aria-label^="More for "])').evaluateAll((all) => all.map((one) => one.getAttribute('aria-label') ?? ''))
const until = async (check: () => Promise<boolean> | boolean, what: string) => {
  for (let tries = 0; !(await check()); tries++) {
    assert.ok(tries < 100, what)
    await new Promise((done) => setTimeout(done, 100))
  }
}

const steps: Record<string, () => Promise<unknown>> = {
  'adds two folders and starts three sessions': async () => {
    await page.getByText('What should we build?').waitFor()
    await open_('bakery')
    await open_('mill')
    for (const text of ['alpha bread', 'beta bread', 'gamma bread']) await start('bakery', text)
    await start('mill', 'delta flour')
  },
  'renames from the menu and by F2, and Escape keeps the old name': async () => {
    await act('alpha bread', 'Rename')
    await page.getByRole('textbox', { name: 'Session title' }).fill('Sourdough')
    await page.keyboard.press('Enter')
    await row('Sourdough').waitFor()
    await page.keyboard.press('F2')
    await page.getByRole('textbox', { name: 'Session title' }).fill('thrown away')
    await page.keyboard.press('Escape')
    await row('Sourdough').waitFor()
    assert.equal(await row('thrown away').count(), 0)
  },
  'pins a session to the top of its project, and unpins it': async () => {
    await act('alpha bread|Sourdough', 'Pin')
    await until(async () => (await titles()).findIndex((t) => t.startsWith('Sourdough')) === 0, `the pinned row is not first: ${(await titles()).join(' / ')}`)
    await act('Sourdough', 'Unpin')
    await until(async () => (await titles()).findIndex((t) => t.startsWith('Sourdough')) === 2, 'the unpinned row did not go back')
    await act('Sourdough', 'Pin')
  },
  'marks one done and moves it back': async () => {
    await act('beta bread', 'Mark as done')
    await unfold('Done')
    await row('beta bread').waitFor()
    await act('beta bread', 'Mark as not done')
    await until(async () => (await fold('Done').count()) === 0, 'it stayed done')
    await row('beta bread').waitFor()
  },
  'snoozes one and wakes it': async () => {
    // A turn that ends after it wakes the session again: let the engine finish what it does after the answer.
    await page.waitForTimeout(3000)
    await act('beta bread', 'Snooze…')
    await page.getByRole('dialog', { name: 'Snooze until' }).getByRole('button', { name: /^Until tomorrow/ }).click()
    await fold('Snoozed').waitFor()
    await unfold('Snoozed')
    await act('beta bread', 'Unsnooze')
    await until(async () => (await fold('Snoozed').count()) === 0, 'it stayed snoozed')
  },
  'archives, takes it back with Undo, and brings one back from Archived': async () => {
    await act('gamma bread', 'Archive')
    await page.getByRole('button', { name: 'Undo' }).first().click()
    await row('gamma bread').waitFor()
    await act('gamma bread', 'Archive')
    await unfold('Archived')
    await act('gamma bread', 'Restore')
    await until(async () => (await fold('Archived').count()) === 0, 'it stayed archived')
    await act('gamma bread', 'Archive')
  },
  'makes a section, files a session in it, renames it, deletes it and undoes that': async () => {
    await page.getByRole('button', { name: 'New', exact: true }).click()
    await page.getByRole('menuitem', { name: 'New section' }).click()
    await page.getByRole('textbox', { name: 'Section name' }).fill('This week')
    await page.keyboard.press('Enter')
    await act('beta bread', 'Move to section…')
    await page.getByRole('dialog', { name: 'Move to section' }).getByRole('button', { name: 'This week' }).click()
    await group('This week').getByRole('button', { name: /^beta bread/ }).waitFor()
    await of('This week', 'Rename')
    await page.getByRole('textbox', { name: 'Section name' }).fill('Today')
    await page.keyboard.press('Enter')
    await group('Today').getByRole('button', { name: /^beta bread/ }).waitFor()
    await of('Today', 'Delete section')
    await group('bakery').getByRole('button', { name: /^beta bread/ }).waitFor()
    await page.getByRole('button', { name: 'Undo' }).first().click()
    await group('Today').getByRole('button', { name: /^beta bread/ }).waitFor()
  },
  'pins and renames a project': async () => {
    await of('mill', 'Pin project')
    await of('mill', 'Rename')
    await page.getByRole('textbox', { name: 'Project name' }).fill('Windmill')
    await page.keyboard.press('Enter')
    await group('Windmill').waitFor()
    await until(async () => {
      const names = await sidebar().getByRole('region').evaluateAll((all) => all.map((one) => one.getAttribute('aria-label')))
      return names.indexOf('Windmill') < names.indexOf('bakery')
    }, 'the pinned project is not over the other')
  },
  'finds by title, says when nothing matches, and Escape brings the list back': async () => {
    await sidebar().getByRole('button', { name: /^Work/ }).first().click().catch(() => {})
    await page.locator('body').click({ position: { x: 2, y: 2 } })
    await page.keyboard.press('/')
    const find = page.getByRole('textbox', { name: 'Find a session' })
    await find.fill('sourd')
    await row('Sourdough').waitFor()
    await until(async () => (await row('beta bread').count()) === 0 && (await row('delta flour').count()) === 0, 'the others still show')
    await find.fill('zzzz')
    await sidebar().getByText('No projects or sessions found').waitFor()
    await find.press('Escape')
    await find.press('Escape')
    await row('delta flour').waitFor()
  },
  'finds an archived session with the palette': async () => {
    await page.keyboard.press('Control+k')
    await page.keyboard.type('gamma')
    await page.getByRole('option', { name: /gamma bread/ }).first().click()
    await page.getByRole('log').getByText('gamma bread', { exact: true }).waitFor()
  },
  'keeps all of it after a restart of the app': async () => {
    await app.close()
    await open()
    await row('Sourdough').waitFor()
    await group('Today').getByRole('button', { name: /^beta bread/ }).waitFor()
    await group('Windmill').getByRole('button', { name: /^delta flour/ }).waitFor()
    await until(async () => (await titles()).some((t) => t.startsWith('Sourdough')), 'no rows')
    await group('Windmill').getByRole('button', { name: 'More for Windmill' }).click()
    await page.getByRole('menuitem', { name: 'Unpin project' }).waitFor()
    await page.keyboard.press('Escape')
    await row('Sourdough').click({ button: 'right' })
    await page.getByRole('menuitem', { name: named('Unpin') }).waitFor()
    await page.keyboard.press('Escape')
    await unfold('Archived')
    await row('gamma bread').waitFor()
  },
  'after the computer slept, tries the engine at once and goes on': async () => {
    await row('delta flour').click()
    await page.getByRole('log').getByText('Message 1 of this session.').waitFor()
    const pid = Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8'))
    // Each new connection of the page's client asks its host for a port.
    await page.evaluate(() => {
      const seen = globalThis as unknown as { connects: number }
      seen.connects = 0
      window.addEventListener('message', ({ data }) => data?.kind === 'nexus:core-connect' && data.server === 'local' && seen.connects++)
    })
    const connects = () => page.evaluate(() => (globalThis as unknown as { connects: number }).connects)
    // As after a sleep: the connection looks open and nothing answers on it.
    process.kill(pid, 'SIGSTOP')
    try {
      await app.evaluate(({ powerMonitor }) => void powerMonitor.emit('resume'))
      // The client gives its ping 5 s, then connects anew. Left to itself it would wait for the server's own beat.
      await until(async () => (await connects()) > 0, 'it did not give up the dead connection within 10 s of the wake')
    } finally {
      process.kill(pid, 'SIGCONT')
    }
    await page.locator('main textarea:not([inert] *)').fill('after the sleep')
    await page.locator('main textarea:not([inert] *)').press('Enter')
    await page.getByRole('log').getByText('Message 2 of this session.').waitFor()
  },
  'deletes a session for good, after asking': async () => {
    await act('Sourdough', 'Delete…')
    const dialog = page.getByRole('dialog', { name: 'Delete “Sourdough”?' })
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await row('Sourdough').waitFor()
    await act('Sourdough', 'Delete…')
    await dialog.getByRole('button', { name: 'Delete', exact: true }).click()
    // The agent wrote in its folder and nobody committed it: asked once more before that is lost.
    await dialog.getByText('Its folder has uncommitted changes.', { exact: false }).waitFor()
    await dialog.getByRole('button', { name: 'Delete anyway' }).click()
    // Only once the dialog is gone does the list behind it count.
    await dialog.waitFor({ state: 'detached' })
    await until(async () => (await row('Sourdough').count()) === 0, 'it is still listed')
    await page.reload()
    await page.locator('html[data-ready]').waitFor()
    await row('delta flour').waitFor()
    assert.equal(await row('Sourdough').count(), 0, 'it came back after a reload')
  },
  'archives a project with Undo, then deletes it; its sessions move to Archived': async () => {
    await of('Windmill', 'Archive project')
    await page.getByRole('button', { name: 'Undo' }).first().click()
    await group('Windmill').waitFor()
    await of('Windmill', 'Delete project…')
    await page.getByRole('dialog', { name: 'Delete this project?' }).getByRole('button', { name: 'Delete' }).click()
    await until(async () => (await group('Windmill').count()) === 0, 'the project is still there')
    await unfold('Archived')
    await row('delta flour').waitFor()
    assert.ok(existsSync(join(home, 'mill', 'README.md')), 'the folder was touched')
  },
}

await open()
let ok = true
for (const [step, act_] of Object.entries(steps).filter(([name], at) => !words.length || at < 1 || words.some((word) => name.includes(word)))) {
  try {
    await act_()
    console.log(`✓ ${step}`)
  } catch (error) {
    ok = false
    await mkdir('out/smoke', { recursive: true })
    const picture = `out/smoke/core-shell${process.env.ROUND ?? ''}.png`
    await page.screenshot({ path: picture }).catch(() => {})
    console.error(`✗ ${step}\n${String(error).split('\n').slice(0, 8).join('\n')}\nSee ${picture}`)
    console.error(`What the page saw last, in ms:\n${((await page.evaluate('seen').catch(() => [])) as string[]).join('\n')}`)
    console.error((await readFile(join(home, 'nexus', 'service.log'), 'utf8').catch(() => 'The engine wrote no log.')).slice(-1500))
    break
  }
}
await app.close().catch(() => {})
const pid = Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => ''))
if (pid > 0) process.kill(pid)
await new Promise((done) => setTimeout(done, 1000))
await remove()
await fake.close()
process.exit(ok ? 0 : 1)
