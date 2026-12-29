import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { constants, existsSync } from 'node:fs'
import { cp, mkdir, readFile, rm, stat, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { startFake } from './fake/server'
import { launch, needScreen } from './launch'

// Video in the built app, with the real engine and an agent that calls the real Video tools. No model, no account.
//
//   node dev/film-fixture/install.mjs                                        once
//   NEXUS_HOST_BINARY=<…/debug/nexus-host> npx tsx dev/core-video.ts [folder for the pictures]
//
// VIDEO_FIXTURE names another copy of the sample.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
const fixture = resolve(process.env.VIDEO_FIXTURE ?? join(tmpdir(), 'film-fixture'))
for (const file of [host, agent, join(fixture, 'node_modules/remotion')]) if (!existsSync(file)) throw new Error(`There is no ${file}.`)
needScreen()
const shots = resolve(process.argv[2] ?? 'out/core-video')
await mkdir(shots, { recursive: true })

const fake = await startFake()
const { app, page, home, close } = await launch(fake.at('empty'), '/', async (home) => {
  await mkdir(join(home, 'bin'))
  await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${join(import.meta.dirname, 'core-agent.mjs')}' '${agent}' "$@"\n`, { mode: 0o755 })
  // The project's Remotion needs Node. Its own folder can also hold the person's real agents.
  await symlink(process.execPath, join(home, 'bin', 'node'))
  // A login shell on a Mac puts the folders of the system before these, and with them the person's own agents.
  const PATH = `${join(home, 'bin')}:/usr/bin:/bin`
  for (const profile of ['.zprofile', '.zshrc', '.bash_profile']) await writeFile(join(home, profile), `export PATH='${PATH}'\n`)
  return { NEXUS_HOST_BINARY: host, PATH }
  // Other windows may cover this one. dev/film-smoke.cjs checks what a film does then.
}, ['--disable-backgrounding-occluded-windows'])
page.setDefaultTimeout(45_000)

const project = join(home, 'films')
await mkdir(project)
await writeFile(join(project, '.gitignore'), 'node_modules\nout\n')
const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd: project, encoding: 'utf8', env: { ...process.env, HOME: home } })
git('init', '-b', 'main')
git('add', '.')
git('commit', '-m', 'First')
await app.evaluate(({ dialog }, folder) => {
  dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
}, project)

const box = page.locator('main textarea:not([inert] *)')
const say = async (text: string) => {
  await box.fill(text)
  await box.press('Enter')
}
const until = async (check: () => Promise<boolean> | boolean, what: string, seconds = 45) => {
  const end = Date.now() + seconds * 1000
  while (!(await check())) {
    assert.ok(Date.now() < end, what)
    await new Promise((done) => setTimeout(done, 100))
  }
}
interface Answer { isError?: boolean; error?: string; content?: { type: string; text?: string; data?: string }[] }
const file = join(home, 'video.json')
/** The agent calls a tool in a turn of its own. */
const call = async (name: string, args: object = {}) => {
  await rm(file, { force: true })
  await say(`video ${name} ${JSON.stringify(args)}`)
  await until(() => existsSync(file), `${name} never answered`, 70)
  const answer = JSON.parse(await readFile(file, 'utf8')) as Answer
  const text = answer.content?.find((part) => part.type === 'text')?.text ?? answer.error ?? ''
  const image = answer.content?.find((part) => part.type === 'image')?.data
  console.log(`     ${name}: ${text.replace(/\s+/g, ' ').slice(0, 260)}`)
  await page.getByRole('button', { name: /^Stop/ }).waitFor({ state: 'detached' })
  return { bad: !!answer.isError || !answer.content, text, image: image && Buffer.from(image, 'base64') }
}
const picture = (name: string) => page.screenshot({ path: join(shots, `${name}.png`) })
const pane = page.getByRole('complementary', { name: 'Session tools' })
const play = pane.getByRole('button', { name: /^Play\b(?! this)/ })
const time = () => pane.getByRole('timer', { name: 'Current time' }).innerText()
/** What is on screen where the film goes. It is a view of its own, so a picture of the page has a hole there. */
const seen = async (name: string) => {
  const place = await page.locator('[data-film-place]').boundingBox()
  const film = await app.evaluate(async ({ BrowserWindow }) => {
    // The app also keeps a hidden window for frames.
    for (const view of BrowserWindow.getAllWindows().filter((win) => win.isVisible()).flatMap((win) => win.contentView.children)) {
      const contents = (view as Electron.WebContentsView).webContents
      if (!contents?.getURL().startsWith('film:') || !view.getVisible()) continue
      const image = await contents.capturePage()
      const bitmap = image.toBitmap()
      const { width, height } = image.getSize()
      const at = (Math.floor(height / 2) * width + Math.floor(width / 4)) * 4
      return { bounds: view.getBounds(), png: image.toPNG().toString('base64'), colour: [bitmap[at + 2]!, bitmap[at + 1]!, bitmap[at]!] }
    }
    return null
  })
  if (!film || !place) {
    const views = await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().map((win) => ({
      visible: win.isVisible(), minimized: win.isMinimized(),
      views: win.contentView.children.map((view) => [(view as Electron.WebContentsView).webContents?.getURL().split(':')[0] ?? 'still', view.getVisible(), view.getBounds()]),
    })))
    assert.fail(`no film is on screen: ${JSON.stringify({ page: await page.evaluate(() => document.visibilityState), place, views })}`)
  }
  await writeFile(join(shots, `${name}-film.png`), Buffer.from(film.png, 'base64'))
  for (const [side, value] of [['x', place.x], ['y', place.y], ['width', place.width], ['height', place.height]] as const)
    assert.ok(Math.abs(film.bounds[side] - value) <= 2 || side === 'width' || side === 'height', `the film is at ${JSON.stringify(film.bounds)}, not at ${JSON.stringify(place)}`)
  return film.colour
}
const onScreen = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().filter((win) => win.isVisible())
  .flatMap((win) => win.contentView.children).filter((view) => (view as Electron.WebContentsView).webContents?.getURL().startsWith('film:') && view.getVisible()).length)
let tree = ''
const film = () => join(tree, 'src/Orbit.jsx')
const edit = async (from: string, to: string) => {
  const source = await readFile(film(), 'utf8')
  assert.ok(source.includes(from), `the film has no ${from}`)
  await writeFile(film(), source.replace(from, to))
}

const steps: Record<string, () => Promise<unknown>> = {
  'starts a session with a film in its folder': async () => {
    await page.getByRole('button', { name: 'Open a folder' }).click()
    await page.getByRole('main').getByRole('button', { name: 'films' }).waitFor()
    await say('hello')
    await page.getByText(/^Worked for/).waitFor()
    tree = git('worktree', 'list', '--porcelain').split('\n').filter((line) => line.startsWith('worktree ')).at(-1)!.slice('worktree '.length)
    const started = Date.now()
    await cp(fixture, tree, { recursive: true, mode: constants.COPYFILE_FICLONE, verbatimSymlinks: true, filter: (from) => !from.startsWith(join(fixture, '.npm')) })
    console.log(`     copying the sample took ${Date.now() - started} ms`)
  },
  'the agent opens Video, and cannot allow the project by itself': async () => {
    await call('video_open', { path: '', composition: 'Orbit' })
    await pane.getByRole('button', { name: /^Play this project's films/ }).waitFor()
    await pane.getByText('Play the films in “films”?').waitFor()
    await picture('1-ask')
    assert.ok((await call('video_frames')).bad, 'the agent saw frames before the person allowed them')
  },
  'the person allows it, and the film comes up': async () => {
    const started = Date.now()
    await pane.getByRole('button', { name: /^Play this project's films/ }).click()
    await play.and(page.locator(':enabled')).waitFor()
    console.log(`     ready after ${Date.now() - started} ms`)
    await page.waitForTimeout(1500)
    await picture('2-open')
    const [red, , blue] = await seen('2-open')
    assert.ok(blue! > red! + 15, 'the first half is not blue on screen')
  },
  'the agent reads the timeline and sees frames': async () => {
    assert.match((await call('video_timeline')).text, /Second half/)
    const { bad, image } = await call('video_frames', { frames: [0, 89, 90, 150] })
    assert.ok(!bad && image, 'there is no sheet')
    await writeFile(join(shots, 'sheet-before.jpg'), image)
  },
  'an edit shows, and the next frames are of the edit': async () => {
    const before = await call('video_problems')
    await edit('#263854', '#c03020')
    const { bad, image } = await call('video_frames', { around: 20 })
    assert.ok(!bad && image, 'there is no sheet after the edit')
    await writeFile(join(shots, 'sheet-after.jpg'), image)
    const after = await call('video_problems')
    assert.notEqual(after.text, before.text, 'the agent cannot tell the new revision')
    const [red, , blue] = await seen('3-edited')
    assert.ok(red! > blue! + 60, 'the edit is not on screen')
    await picture('3-edited')
  },
  'it plays, keeps its place over a save, and pauses': async () => {
    await play.click()
    await page.waitForTimeout(2500)
    await edit('#c03020', '#208050')
    await page.waitForTimeout(1200)
    const at = await time()
    await pane.getByRole('button', { name: /^Pause/ }).click()
    console.log(`     after 3.7 s it shows ${at.replace(/\s+/g, ' ')}`)
    assert.ok(!/^0:0[01]/.test(at), `it went back to ${at}`)
  },
  'a broken file is named to the agent and the person, and mended': async () => {
    await edit('return (', 'return ((')
    const { text } = await call('video_problems')
    assert.match(text, /Orbit\.jsx/)
    await pane.getByRole('button', { name: 'Ask the agent to fix it' }).waitFor()
    await picture('4-broken')
    await edit('return ((', 'return (')
    assert.doesNotMatch((await call('video_problems')).text, /Orbit\.jsx:/)
  },
  'a note about this frame reaches the agent with its picture': async () => {
    await pane.getByRole('button', { name: /^Add note/ }).click()
    await page.getByRole('textbox', { name: /note/i }).fill('Make the circle slower here')
    await picture('5-note')
    await page.getByRole('button', { name: 'Add', exact: true }).click()
    await page.getByRole('main').getByText(/Make the circle slower/).first().waitFor()
    await say('please')
    await page.getByRole('log').getByText(/Make the circle slower here/).first().waitFor()
    await page.getByText(/^Worked for/).last().waitFor()
    await page.waitForTimeout(800)
    await picture('6-note-sent')
  },
  'the agent exports an MP4 into the project': async () => {
    const { text, bad } = await call('video_export')
    assert.ok(!bad, text)
    const id = /[0-9a-f]{8}-[0-9a-f-]{27}/.exec(text)?.[0]
    assert.ok(id, 'there is no export id')
    await until(() => existsSync(join(tree, 'out/Orbit.mp4')), 'the MP4 never came', 240)
    assert.match((await call('video_export_status', { id })).text, /out\/Orbit\.mp4/)
    assert.ok((await stat(join(tree, 'out/Orbit.mp4'))).size > 10_000)
    await cp(join(tree, 'out/Orbit.mp4'), join(shots, 'Orbit.mp4'))
    await pane.getByText('Building…').waitFor({ state: 'detached', timeout: 10_000 })
    await pane.getByRole('button', { name: 'Export MP4' }).and(page.locator(':enabled')).waitFor({ timeout: 5000 })
    await picture('7-exported')
    // The export built the same film again. Only an edit may mark the note.
    await pane.getByRole('button', { name: /^Sent note at/ }).waitFor({ timeout: 5000 })
    await edit('#208050', '#804020')
    await pane.getByRole('button', { name: /^Film changed after note at/ }).waitFor()
  },
  'another project asks over the open film, and one yes plays it': async () => {
    await cp(fixture, join(tree, 'second'), { recursive: true, mode: constants.COPYFILE_FICLONE, verbatimSymlinks: true, filter: (from) => !from.startsWith(join(fixture, '.npm')) })
    assert.ok((await call('video_open', { path: 'second', composition: 'Orbit' })).bad, 'the agent opened a project that nobody allowed')
    await pane.getByText('Play “Orbit”?').waitFor()
    assert.equal(await onScreen(), 0, 'the film is over the question')
    await picture('7-asks')
    await pane.getByRole('button', { name: /^Back to/ }).click()
    await play.and(page.locator(':enabled')).waitFor()
    await seen('7-back')
    await call('video_open', { path: 'second', composition: 'Orbit' })
    // A press that was on its way to something else allows nothing.
    await pane.getByText('Play “Orbit”?').waitFor()
    await page.waitForTimeout(700)
    await pane.getByRole('button', { name: /^Play this project's films/ }).click()
    await play.and(page.locator(':enabled')).waitFor()
    await page.waitForTimeout(1500)
    await seen('7-second')
    await pane.getByRole('button', { name: 'Orbit', exact: true }).click()
    await page.getByRole('option').nth(1).waitFor()
    await page.waitForTimeout(300)
    await picture('7-picker')
    await page.keyboard.press('Escape')
    await page.waitForTimeout(500)
  },
  'closing the pane takes the film away at once, and opening it puts the film back in its place': async () => {
    for (let round = 0; round < 3; round++) {
      await pane.getByRole('button', { name: 'Close the pane' }).click()
      // The film is a view over the page. It cannot slide out with a pane that is still leaving.
      await page.waitForTimeout(60)
      assert.equal(await onScreen(), 0, 'the film is still on screen')
      await page.waitForTimeout(400)
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await play.and(page.locator(':enabled')).waitFor()
      await page.waitForTimeout(1500)
      await seen('8-back')
    }
    await picture('8-back')
  },
}

let failed = 0
for (const [name, step] of Object.entries(steps)) {
  const started = Date.now()
  try {
    await step()
    console.log(`ok   ${name} (${((Date.now() - started) / 1000).toFixed(1)} s)`)
  } catch (error) {
    failed++
    console.log(`FAIL ${name}\n     ${(error as Error).message.split('\n').slice(0, 6).join('\n     ')}`)
    await picture(`failed-${failed}`).catch(() => {})
    // Each step needs the ones before it.
    break
  }
}
await close(async () => {
  // The engine outlives the app on purpose. This one is ours: its lock is in our home.
  const pid = Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => ''))
  if (pid > 0) process.kill(pid)
  await new Promise((done) => setTimeout(done, 1000))
})
await fake.close()
console.log(failed ? `${failed} failed` : 'PASS Video in the real app')
process.exit(failed ? 1 : 0)
