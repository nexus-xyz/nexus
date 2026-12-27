import { strict as assert } from 'node:assert'
import { createHash } from 'node:crypto'
import { chmod, readFile, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { join } from 'node:path'
import type { ElectronApplication, Page } from 'playwright-core'
import { answerDialogs, call, type Checks, desk, pause, said, secondLaunch, until, windows } from './lab'
import { hashOf } from '../hash'
import { madeUpKey, signWith, statement } from '../../scripts/release/statement.mjs'

// Notifications, links, updates, keeping awake, and the first run.

const hash = hashOf
const hide = (app: ElectronApplication) => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.hide())
const say = async (page: Page, text: string) => {
  await page.locator('main textarea:not([inert] *)').fill(text)
  await page.locator('main textarea:not([inert] *)').press('Enter')
}
/** The same with the window hidden already, so that what the agent asks comes to nobody at the app. */
const sayHidden = async (app: ElectronApplication, page: Page, text: string) => {
  // A hidden window draws nothing more, so the page must have arrived.
  await page.locator('main textarea:focus').waitFor()
  await page.locator('main textarea:not([inert] *)').fill(text)
  await hide(app)
  await page.locator('main textarea:not([inert] *)').evaluate((field) => void field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true })))
}
/** What the app opens in the person's browser is only written down. */
const keepOpened = (app: ElectronApplication) => app.evaluate(({ shell }) => void (shell.openExternal = (url) => (((globalThis as { opened?: string[] }).opened ??= []).push(url), Promise.resolve())))
/** The box is ready to type in, the agent may work by itself, and it answers. */
const firstMessage = async (page: Page) => {
  await page.getByText('What should we build?').waitFor()
  await page.locator('main textarea:focus').waitFor()
  await page.keyboard.type('Read the readme')
  await page.keyboard.press('Enter')
  await page.getByText('I looked at the code and made a small change.').first().waitFor()
}
const go = (page: Page, to: string) => page.evaluate((to) => void (location.hash = to), to)
export const engine = (base: string) => ({ NEXUS_ELECTRON_ENGINE_URL: `${base.replace('http', 'ws')}/engine` })
/** Starts the app with these settings of this computer. */
export const saved = (prefs: object) => async (home: string, base: string) => {
  await writeFile(join(home, 'electron', 'desktop.json'), JSON.stringify({ shortcut: null, keepAgents: true, onboarding: 'done', ...prefs }))
  return engine(base)
}
/** Nobody was signed in on this computer before. */
export const newcomer = async (home: string, base: string) => ({ ...(await saved({ onboarding: null })(home, base)), NEXUS_API_KEY: '' })
const notes = async () => Object.entries(await desk.notes()).map(([id, note]) => ({ id, ...note }))
const note = (body: RegExp) =>
  until(async () => {
    const found = (await notes()).filter((one) => body.test(one.body)).at(-1)
    assert.ok(found, `no notification ${body}`)
    return found
  })

export const APPIMAGE = 'nexus.AppImage'
/** A server of updates: a small program in place of the app, that leaves a mark when it is started. */
export async function updateFeed(home: string, { damaged = false } = {}) {
  const old = join(home, APPIMAGE)
  await writeFile(old, '#!/bin/sh\nexit 0\n')
  await chmod(old, 0o755)
  const next = `#!/bin/sh\necho new > "${join(home, 'started')}"\n`
  const sum = createHash('sha512').update(next).digest('base64')
  const sha512 = damaged ? createHash('sha512').update('other').digest('base64') : sum
  const file = 'nexus-electron-0.2.0.AppImage'
  const key = madeUpKey()
  const yml = `version: 0.2.0\nfiles:\n  - url: ${file}\n    sha512: ${sha512}\n    size: ${next.length}\n    signature: ${signWith(key.secret, statement('0.2.0', file, sum))}\npath: ${file}\nsha512: ${sha512}\nreleaseDate: '2026-12-23T10:00:00.000Z'\nreleaseNotes: |\n  ## Faster lists\n\n  The sidebar draws **ten thousand** sessions without a pause.\n\n  - Notifications open the right session\n  - The Browser remembers closed tabs\n`
  const server = createServer((request, response) => {
    const path = request.url!.split('?')[0]!
    if (path === '/stable/latest-linux.yml') response.end(yml)
    else if (path === `/stable/${file}`) response.end(next)
    else response.writeHead(404).end()
  })
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
  server.unref()
  return { APPIMAGE: old, NEXUS_ELECTRON_UPDATE_URL: `http://127.0.0.1:${(server.address() as AddressInfo).port}`, NEXUS_ELECTRON_UPDATE_KEY: key.public }
}

export const desktop: Checks = {
  'channels: a direct message rings once with two windows, opens on a press, and never for what is on screen': {
    world: 'channels',
    async run({ app, page }) {
      await go(page, '/channel/general')
      // In front, and somewhere else: a line in the window. A post that names nobody rings nowhere.
      await page.getByText('Are you free at three?').first().waitFor()
      assert.equal(await page.getByText('Draft notes are up.').count(), 0)
      const [second] = await Promise.all([app.waitForEvent('window'), page.keyboard.press('Control+Shift+N')])
      await second.locator('html[data-ready]').waitFor()
      const poke = () => call(page, 'board.post', { channel: 'general', text: 'poke', key: crypto.randomUUID() })
      await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().forEach((win) => win.hide()))
      await poke()
      const rang = await note(/^Poke back/)
      assert.equal(rang.title, 'Ana Souza')
      await pause(3_000)
      assert.equal((await notes()).filter(({ body }) => body === 'Poke back').length, 1)
      await desk.clickNote(rang.id)
      await until(async () => assert.ok((await windows(app)).some((win) => win.visible && win.url.includes('#/channel/dm%2Fu_ana-u_sam'))))
      // On screen now: nothing more tells of it.
      await desk.clearNotes()
      await poke()
      await pause(4_000)
      assert.deepEqual((await notes()).filter(({ body }) => body === 'Poke back'), [])
    },
  },

  'errors: the code and status of a refused call reach the page': async ({ page }) => {
    const refusal = await page.evaluate(() => (window.nexus!.call as (method: string, params: unknown) => Promise<unknown>)('agents.route', { agent: 'none', route: 'gateway' }).catch((error: unknown) => error))
    assert.deepEqual(refusal, { message: 'No such agent or route.', code: 'invalid_request', status: 400 })
  },

  'notifications: needs you, finished and failed tell of a hidden app, count on the icon, and open their session': async ({ app, page }) => {
    await app.evaluate(({ app }) => {
      app.setBadgeCount = (count) => ((globalThis as { badge?: number }).badge = count) !== undefined
    })
    await sayHidden(app, page, 'permission')
    await until(async () => assert.match(await hash(page), /session/))
    const at = await hash(page)
    const asks = await until(async () => {
      const found = (await notes()).find((one) => one.title.startsWith('permission'))
      assert.ok(found)
      return found
    })
    assert.ok(asks.open)
    await until(async () => assert.ok((await app.evaluate(() => (globalThis as { badge?: number }).badge))! >= 3))
    await go(page, '/settings')
    await desk.clickNote(asks.id)
    await until(async () => assert.equal(await hash(page), at))
    assert.equal((await windows(app))[0]!.visible, true)
    // Answered: there is nothing left to ask, and then it is done.
    const allow = page.getByRole('button', { name: /^Allow/ }).first()
    await allow.waitFor()
    // A person's press, after the card has been there a moment: a card allows nothing else (useGuard).
    await pause(800)
    await allow.click()
    await hide(app)
    await note(/^Finished/)
    await go(page, '/')
    await say(page, 'fail')
    await hide(app)
    await note(/^Stopped: The model did not answer/)
  },

  'notifications: an agent that asks for a secret names it, and never shows more': async ({ app, page }) => {
    await sayHidden(app, page, 'use a secret')
    const { body } = await note(/secret/i)
    assert.match(body, /^Asks for a secret: NPM_TOKEN/)
  },

  'notifications: a pause and a switch hold them back, a muted session still asks, and the app in front gets a line inside': async ({ app, page }) => {
    await call(page, 'app.desktop.setPrefs', { notify: { finished: false } })
    await say(page, 'hello')
    await until(async () => assert.match(await hash(page), /session/))
    const session = decodeURIComponent((await hash(page)).split('/').at(-1)!)
    await hide(app)
    await pause(4_000)
    assert.deepEqual(await notes().then((all) => all.filter(({ body }) => /^Finished/.test(body))), [])
    await app.evaluate(({ BrowserWindow }) => (BrowserWindow.getAllWindows()[0]!.show(), BrowserWindow.getAllWindows()[0]!.focus()))
    await call(page, 'app.desktop.setPrefs', { notify: { finished: true, muted: [session] } })
    // Away from the session before the question comes.
    await page.locator('main textarea:not([inert] *)').fill('question')
    await page.locator('main textarea:not([inert] *)').evaluate((field) => {
      field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true }))
      location.hash = '/settings?section=notifications'
    })
    await until(async () => assert.equal((await windows(app))[0]!.focused, true))
    await page.getByRole('button', { name: 'Open', exact: true }).click()
    await until(async () => assert.match(await hash(page), new RegExp(session)))
    // The page of the settings shows it as muted, and takes it back.
    await go(page, '/settings?section=notifications')
    await page.getByRole('button', { name: 'Unmute' }).click()
    await until(async () => assert.deepEqual((await call(page, 'app.desktop.state')).prefs.notify.muted, []))
    await page.getByRole('button', { name: 'Send a test' }).click()
    await note(/Nexus notifications look/)
  },

  'links: a prompt link fills the draft and never sends, an old draft is asked for, a bad link says so': async (lab) => {
    const { page } = lab
    const box = page.locator('main textarea:not([inert] *)')
    await go(page, '/settings')
    await secondLaunch(lab, 'nexus://new?prompt=Fix%20the%20header%E2%80%8B&repo=https://github.com/acme/website&agent=codex')
    await until(async () => assert.equal(await box.inputValue(), 'Fix the header'))
    await page.getByText('This text came from a link.').waitFor()
    await page.getByText('Hidden characters were removed').waitFor()
    await page.getByText('has the same name').waitFor()
    await page.getByRole('button', { name: /^Model:.*(GPT|Codex)/ }).waitFor()
    await page.locator('main').getByRole('button', { name: 'website', exact: true }).waitFor()
    await box.fill('My own words')
    await secondLaunch(lab, 'nexus://new?prompt=Another%20one')
    await page.getByRole('dialog', { name: 'Replace your draft?' }).getByRole('button', { name: 'Cancel' }).click()
    assert.equal(await box.inputValue(), 'My own words')
    await secondLaunch(lab, 'nexus://new?prompt=Another%20one')
    await page.getByRole('button', { name: 'Use the link' }).click()
    await until(async () => assert.equal(await box.inputValue(), 'Another one'))
    await secondLaunch(lab, 'nexus://delete/everything')
    await page.getByText("This link doesn't open").first().waitFor()
    await secondLaunch(lab, 'nexus://settings/agents')
    await until(async () => assert.match(await hash(page), /section=agents/))
    assert.equal((await windows(lab.app)).length, 1)
  },

  'links: one that comes while nobody is signed in is said, waits, and opens after the sign-in': {
    world: 'signed-out',
    env: async (home, base) => ({ ...(await saved({})(home, base)), NEXUS_API_KEY: '' }),
    async run(lab) {
      const { app, page } = lab
      await keepOpened(app)
      const signIn = page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ })
      await signIn.waitFor()
      await secondLaunch(lab, 'nexus://new?prompt=Fix%20the%20header')
      await page.getByText('Sign in to Nexus to open this link.').first().waitFor()
      await signIn.click()
      const box = page.locator('main textarea:not([inert] *)')
      await box.waitFor()
      await until(async () => assert.equal(await box.inputValue(), 'Fix the header'))
      await page.getByText('This text came from a link.').waitFor()
    },
  },

  'links: a repository that no project has can be cloned from the link, and one that has is picked for sure': {
    world: 'github',
    async run(lab) {
      const { page } = lab
      const box = page.locator('main textarea:not([inert] *)')
      await secondLaunch(lab, 'nexus://new?prompt=Fix%20the%20tests&repo=https://github.com/acme/website')
      await page.getByText('This text came from a link.').waitFor()
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).waitFor()
      assert.equal(await page.getByText('has the same name').count(), 0)
      await secondLaunch(lab, 'nexus://new?prompt=Fix%20the%20tests&repo=https://github.com/acme/handbook')
      await page.getByText('no project here has that name').waitFor()
      await page.screenshot({ path: 'out/shots/link-clone.png' })
      await page.getByRole('button', { name: 'Clone it…' }).click()
      const dialog = page.getByRole('dialog', { name: 'Clone a repository' })
      assert.equal(await dialog.getByRole('textbox', { name: 'Repository' }).inputValue(), 'acme/handbook')
      await dialog.getByRole('button', { name: 'Clone', exact: true }).click()
      await page.locator('main').getByRole('button', { name: 'handbook', exact: true }).waitFor()
      assert.equal(await page.getByRole('button', { name: 'Clone it…' }).count(), 0)
      assert.equal(await box.inputValue(), 'Fix the tests')
    },
  },

  'links: an install link shows what it adds, and adds nothing by itself': async (lab) => {
    const { items } = await call(lab.page, 'catalog.browse', { sort: 'installs', kind: 'setup' })
    const { handle, slug, title } = items[0]!
    await secondLaunch(lab, `nexus://install/${handle}/${slug}?ref=sam`)
    const dialog = lab.page.getByRole('dialog', { name: 'Add from a link' })
    await dialog.getByRole('heading', { name: title }).waitFor()
    await dialog.getByText('What will be added').waitFor()
    const skills = await call(lab.page, 'catalog.mine')
    await dialog.getByRole('button', { name: 'Add to Nexus' }).waitFor()
    assert.deepEqual(await call(lab.page, 'catalog.mine'), skills)
    // The button takes no click that was on its way when it came up (ui/aim.ts).
    await lab.page.waitForTimeout(700)
    await dialog.getByRole('button', { name: 'Add to Nexus' }).click()
    await dialog.getByText(/^Added to Nexus:/).waitFor()
    await lab.page.keyboard.press('Escape')
    await secondLaunch(lab, 'nexus://install/nobody/nothing')
    await lab.page.getByText("Couldn't load this item").waitFor()
  },

  'updates: found, downloaded, told once with its notes, and installed on restart': {
    env: async (home, base) => ({ ...engine(base), ...(await updateFeed(home)) }),
    async run({ app, page, home }) {
      await go(page, '/settings?section=computer')
      await page.getByText('Not checked yet.').waitFor()
      await page.getByRole('button', { name: 'Check for updates' }).click()
      await page.getByText('Nexus 0.2.0 is ready', { exact: true }).waitFor()
      await page.getByRole('button', { name: "What's new" }).first().dispatchEvent('click')
      await page.getByRole('region', { name: 'Release notes' }).getByText('Faster lists').waitFor()
      await until(async () => assert.ok((await desk.tray())!.some(({ label }) => label === 'Restart to Update')))
      const process = app.process()
      await page.getByRole('button', { name: 'Restart to update' }).last().click().catch(() => {})
      await until(() => assert.equal(process.exitCode, 0))
      await until(async () => assert.equal(await readFile(join(home, 'started'), 'utf8'), 'new\n'))
    },
  },

  'updates: with agents at work, a restart asks first, and Cancel keeps the app': {
    env: async (home, base) => ({ ...engine(base), ...(await updateFeed(home)) }),
    async run({ app, page }) {
      await call(page, 'app.desktop.setPrefs', { keepAgents: false })
      await say(page, 'stream a lot')
      await page.getByRole('heading', { name: 'Part 1', exact: true }).waitFor()
      await go(page, '/settings?section=computer')
      await page.getByRole('button', { name: 'Check for updates' }).click()
      await page.getByText('Nexus 0.2.0 is ready', { exact: true }).waitFor()
      await answerDialogs(app, 2)
      await page.getByRole('button', { name: 'Restart to update' }).last().click()
      await until(async () => assert.match((await said(app))[0] ?? '', /^Restart with \d+ agents? running\?$/))
      await pause(500)
      assert.equal(app.process().exitCode, null)
    },
  },

  'updates: a download that does not match its hash is thrown away, and nothing installs': {
    env: async (home, base) => ({ ...engine(base), ...(await updateFeed(home, { damaged: true })) }),
    async run({ page, home }) {
      await go(page, '/settings?section=computer')
      await page.getByRole('button', { name: 'Check for updates' }).click()
      await page.getByText('so it was deleted').waitFor()
      assert.match(await readFile(join(home, APPIMAGE), 'utf8'), /exit 0/)
      // The beta channel of this feed has nothing.
      await call(page, 'app.desktop.setPrefs', { updates: { channel: 'beta' } })
      await page.getByText('This update channel has no version for this computer.').waitFor()
    },
  },

  'awake: held while an agent on this computer works, let go after, and off is off': {
    world: 'quiet',
    async run({ app, page }) {
      await app.evaluate(({ powerSaveBlocker }) => {
        const held = ((globalThis as { held?: string[] }).held = [] as string[])
        const [start, stop] = [powerSaveBlocker.start.bind(powerSaveBlocker), powerSaveBlocker.stop.bind(powerSaveBlocker)]
        powerSaveBlocker.start = (kind) => (held.push(kind), start(kind))
        powerSaveBlocker.stop = (id) => (held.push('let go'), stop(id))
      })
      const held = () => app.evaluate(() => (globalThis as { held?: string[] }).held)
      await say(page, 'hello')
      await until(async () => assert.deepEqual(await held(), ['prevent-app-suspension']))
      await until(async () => assert.deepEqual(await held(), ['prevent-app-suspension', 'let go']), 15_000)
      await call(page, 'app.desktop.setPrefs', { keepAwake: false })
      await say(page, 'hello')
      await page.getByRole('button', { name: 'Stop' }).waitFor()
      assert.equal((await held())!.length, 2)
    },
  },

  'sign-in: one that stops working while the app is open asks to sign in again': {
    async run({ page, base }) {
      await page.getByRole('navigation', { name: 'Sessions' }).waitFor()
      // Gateway forgets the sign-in, as when it expires or is revoked elsewhere.
      await fetch(`${base}/v1/auth/logout`, { method: 'POST', body: '{}' })
      await go(page, '/inbox')
      await page.getByRole('heading', { name: 'Your sign-in expired' }).waitFor()
    },
  },

  'sign-in: cancel while the code is on its way, and an account with no organization has a way out': {
    world: 'no-org',
    async run({ app, page }) {
      await app.evaluate(({ shell }) => void (shell.openExternal = (url) => (((globalThis as { opened?: string[] }).opened ??= []).push(url), Promise.resolve())))
      await page.getByRole('heading', { name: "You're not in an organization yet" }).waitFor()
      await page.getByRole('button', { name: 'Create or join one' }).click()
      await until(async () => assert.match((await app.evaluate(() => (globalThis as { opened?: string[] }).opened))![0]!, /\/app\/select-org$/))
      await page.getByRole('button', { name: 'Sign in again' }).click()
      await page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ }).waitFor()
      // Both in one step: the code of the fake is there in a moment.
      await page.evaluate(() => {
        const named = (name: string) => Array.from(document.querySelectorAll('button')).find((button) => button.textContent === name)!
        named('Continue with Google').click()
        return new Promise<void>((done) => requestAnimationFrame(() => (named('Cancel').click(), done())))
      })
      await page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ }).waitFor()
      await page.waitForTimeout(2_000)
      assert.equal(await page.getByText('KBDT-4821').count(), 0)
    },
  },

  'first run: from a fresh start to the first message with an account, by the keyboard': {
    world: 'newcomer',
    env: newcomer,
    async run({ app, page, base }) {
      await keepOpened(app)
      const title = (name: string) => page.getByRole('heading', { name }).waitFor()
      await title('Welcome to Nexus')
      await page.locator('[type=submit]:focus').waitFor()
      await page.keyboard.press('Enter')
      // They are in their browser now: the window is out of the way, and comes forward when they approve.
      await hide(app)
      await title('Connect your subscriptions')
      await until(async () => assert.ok((await windows(app))[0]!.visible))
      // Claude Code is signed in on this computer. That is not connected yet.
      const claude = page.getByRole('listitem', { name: 'Claude' })
      await claude.getByText('Claude Max, ana@acme.com').waitFor()
      assert.equal(await page.getByLabel('Connected', { exact: true }).count(), 0)
      await claude.getByRole('button', { name: 'Connect Claude' }).focus()
      await page.keyboard.press('Enter')
      await claude.getByRole('button', { name: 'Add Claude account' }).waitFor()
      const chatgpt = page.getByRole('listitem', { name: 'ChatGPT' })
      await chatgpt.getByRole('button', { name: 'Connect ChatGPT' }).focus()
      await page.keyboard.press('Enter')
      await chatgpt.getByText('KQ7M-X2VD').waitFor()
      await chatgpt.getByRole('button', { name: 'Add ChatGPT account' }).waitFor()
      for (const of of ['claude', 'codex']) await page.locator(`[data-joined=${of}]`).waitFor()
      // The place rests again: nothing draws while nothing moves.
      await page.locator('[data-world][data-rests]').waitFor()
      await page.getByRole('button', { name: 'Continue' }).focus()
      await page.keyboard.press('Enter')

      await title('Connect GitHub')
      // Half done, it goes on where it was.
      await page.reload()
      await title('Connect GitHub')
      await page.getByRole('button', { name: 'Connect GitHub' }).and(page.locator(':enabled:focus')).waitFor()
      await page.keyboard.press('Enter')
      await page.getByText('Choose repositories in your browser').waitFor()
      await hide(app)
      await fetch(`${base}/test/github`, { method: 'POST' })
      // One trip brings the repositories and the person's own account, and the window comes forward by itself.
      await title('GitHub is connected')
      await until(async () => assert.ok((await windows(app))[0]!.visible))
      // ChatGPT's page, once. Claude opens its own.
      const { opened } = await app.evaluate(() => ({ opened: (globalThis as { opened?: string[] }).opened }))
      assert.deepEqual(opened, ['https://nexus.example/app/sign-in?continue=google&redirect_url=%2Fapp%2Fdevice%3Fcode%3DKBDT-4821', 'https://sign-in.example.com/', 'https://github.example/apps/nexus?state=one-trip'])
      await page.getByRole('button', { name: 'Continue' }).focus()
      await page.keyboard.press('Enter')

      await title('Choose a project')
      const answer = page.getByRole('radio', { checked: true })
      await page.locator('input:checked:enabled').waitFor({ state: 'attached' })
      assert.match(await page.locator('label', { has: answer }).innerText(), /^acme\//)
      await answer.focus()
      // A folder is above the repositories, and up from the first one is the last.
      await page.keyboard.press('ArrowUp')
      await page.locator('label', { has: page.locator(':checked') }).getByText('Open a folder').waitFor()
      await page.keyboard.press('ArrowUp')
      await page.locator('label', { has: page.locator(':checked') }).getByText('No project').waitFor()
      await page.keyboard.press('Enter')
      await firstMessage(page)
      assert.equal((await call(page, 'app.desktop.state')).prefs.onboarding, 'done')
      assert.equal(await page.getByRole('region', { name: 'Finish setup' }).count(), 0)
    },
  },

  'first run: from a fresh start to the first message without an account, by the pointer': {
    world: 'newcomer',
    env: newcomer,
    async run({ app, page }) {
      await keepOpened(app)
      const title = (name: string) => page.getByRole('heading', { name }).waitFor()
      await page.getByRole('button', { name: 'Continue without an account' }).click()
      await title('Connect your subscriptions')
      // Claude is signed in on this computer. Without an account that is all of it, and nothing says cloud.
      await page.getByRole('listitem', { name: 'Claude' }).getByRole('button', { name: 'Add Claude account' }).waitFor()
      assert.equal(await page.getByText('in the cloud', { exact: false }).count(), 0)
      // The way back is the first card, and nothing is lost by it.
      await page.getByRole('button', { name: 'Back' }).click()
      await title('Welcome to Nexus')
      await page.getByRole('button', { name: 'Continue without an account' }).click()
      // The step before has buttons that say Continue too.
      await title('Connect your subscriptions')
      await page.getByRole('button', { name: 'Continue', exact: true }).click()
      // No step for GitHub: their own git is there.
      await title('Choose a project')
      assert.equal(await page.getByRole('list', { name: 'Steps' }).getByRole('listitem').count(), 2)
      // A clone comes back to this step, and is the project that is picked.
      await page.getByRole('button', { name: 'Clone a repository…' }).click()
      await page.getByRole('textbox', { name: 'Repository' }).fill('acme/handbook')
      await page.getByRole('button', { name: 'Clone', exact: true }).click()
      await page.getByRole('radio', { name: /^handbook/, checked: true }).waitFor({ state: 'attached' })
      await title('Choose a project')
      await page.getByText('No project', { exact: true }).click()
      await page.getByRole('button', { name: 'Start', exact: true }).click()
      await firstMessage(page)
      const { approvals } = await call(page, 'plans.state')
      assert.deepEqual(approvals, [])
    },
  },

  'first run: skipped, it waits in the sidebar, and a folder that nobody picked keeps the step': {
    world: 'newcomer',
    env: newcomer,
    async run({ app, page }) {
      await keepOpened(app)
      const title = (name: string) => page.getByRole('heading', { name }).waitFor()
      await page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ }).click()
      await title('Connect your subscriptions')
      await page.getByRole('button', { name: 'Theme' }).click()
      await page.getByRole('menuitemcheckbox', { name: 'Dark' }).click()
      assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), 'dark')
      await page.getByRole('button', { name: 'Skip' }).click()
      await title('Connect GitHub')
      await page.getByRole('button', { name: 'Skip' }).click()
      await title('Choose a project')
      await app.evaluate(({ dialog }) => void (dialog.showOpenDialog = (() => Promise.resolve({ canceled: true, filePaths: [] })) as never))
      await page.getByRole('button', { name: 'Open folder…' }).click()
      await page.getByRole('button', { name: 'Open folder…' }).waitFor()
      await title('Choose a project')
      await page.getByText('No project', { exact: true }).click()
      await page.getByRole('button', { name: 'Start', exact: true }).click()
      const left = page.getByRole('region', { name: 'Finish setup' })
      await left.getByText('Connect your subscriptions').waitFor()
      await left.getByText('Connect GitHub').click()
      await title('Connect GitHub')
    },
  },

  'first run: a repository on GitHub is what the next session is for, and nothing is made yet': {
    world: 'first-day',
    env: saved({ onboarding: 'project' }),
    async run({ page, base }) {
      await fetch(`${base}/test/github`, { method: 'POST' })
      await page.reload()
      await page.getByRole('heading', { name: 'Choose a project' }).waitFor()
      await page.getByRole('main').getByText('acme/website').click()
      await page.getByRole('button', { name: 'Start', exact: true }).click()
      await page.getByText('What should we build?').waitFor()
      await page.getByRole('main').getByRole('button', { name: 'acme/website', exact: true }).waitFor()
      assert.deepEqual(await call(page, 'projects.all'), [])
    },
  },

  'first run: where Nexus cannot open the approval of Claude, the person copies the token, and no page reads it': {
    world: 'first-day',
    env: async (home, base) => ({ ...(await saved({ onboarding: 'plan' })(home, base)), NEXUS_ELECTRON_NO_TERMINAL: '1' }),
    async run({ app, page }) {
      const copy = (text: string) => app.evaluate(({ clipboard }, text) => clipboard.writeText(text), text)
      const claude = page.getByRole('listitem', { name: 'Claude' })
      await claude.getByRole('button', { name: 'Connect Claude' }).focus()
      await page.keyboard.press('Enter')
      await claude.getByText('claude setup-token', { exact: false }).waitFor()
      await copy('my shopping list')
      await claude.getByRole('button', { name: 'I copied the token' }).click()
      await claude.getByText("That isn't a token", { exact: false }).waitFor()
      // Something else that they copied stays theirs.
      assert.equal(await app.evaluate(({ clipboard }) => clipboard.readText()), 'my shopping list')
      await copy(`sk-ant-${'oat01-copied-by-hand-copied-by-hand-copied'}`)
      await claude.getByRole('button', { name: 'I copied the token' }).click()
      await claude.getByRole('button', { name: 'Add Claude account' }).waitFor()
      assert.equal(await app.evaluate(({ clipboard }) => clipboard.readText()), '')
      assert.ok(!(await page.content()).includes('oat01'))
    },
  },
  'first run: somebody who is signed in already never sees the steps': {
    env: saved({ onboarding: null }),
    async run({ page }) {
      await until(async () => assert.equal((await call(page, 'app.desktop.state')).prefs.onboarding, 'done'))
      await page.getByText('What should we build?').waitFor()
    },
  },

  'sign-in: a code runs out and a new one comes, and a wrong key is refused and not kept': {
    world: 'sign-in-waits',
    async run({ app, page, home }) {
      await app.evaluate(({ shell }) => void (shell.openExternal = () => Promise.resolve()))
      await page.getByRole('button', { name: 'Use an API key' }).click()
      await page.getByRole('textbox', { name: 'API key' }).fill('nxs_wrong_key_1234567890')
      await page.getByRole('button', { name: 'Sign in' }).click()
      await page.getByText('This key doesn\'t work.', { exact: false }).waitFor()
      const vault = await readFile(join(home, 'config', 'nexus', 'vault.json'), 'utf8').catch(() => '')
      assert.ok(!vault.includes('nxs_wrong'))
      await page.getByRole('button', { name: 'Use your browser instead' }).click()
      await page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ }).click()
      await page.getByText('KBDT-4821').waitFor()
      await page.getByRole('button', { name: 'Get a new code' }).click({ timeout: 20_000 })
      await page.getByText('KBDT-4821').waitFor()
      await page.getByRole('button', { name: 'Cancel' }).click()
      await page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ }).waitFor()
    },
  },

  'sign-in: the browser signs in with no code to type, and the app comes to the front': {
    world: 'sign-in-browser',
    env: newcomer,
    async run({ app, page }) {
      await keepOpened(app)
      const opened = () => app.evaluate(() => (globalThis as { opened?: string[] }).opened ?? [])
      const start = page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ })
      const begin = async (nth: number) => {
        await start.click()
        await page.getByRole('heading', { name: 'Finish in your browser' }).waitFor()
        return new URL(await until(async () => (assert.equal((await opened()).length, nth), (await opened())[nth - 1]!)))
      }
      const answer = (asked: URL, state = asked.searchParams.get('state')!) =>
        fetch(`${asked.searchParams.get('redirect_uri')}?${new URLSearchParams({ code: 'nxa_fake', state })}`, { redirect: 'manual' })

      const first = await begin(1)
      assert.match(first.searchParams.get('redirect_uri')!, /^http:\/\/127\.0\.0\.1:\d+\/auth\/callback$/)
      assert.equal(await page.getByText('KBDT-4821').count(), 0)
      await page.getByRole('button', { name: 'Cancel' }).click()
      await start.waitFor()
      // Nothing listens for a sign-in that is over.
      await assert.rejects(answer(first))

      const asked = await begin(2)
      assert.equal((await answer(asked, 'of-another-program')).status, 400)
      await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.hide())
      const end = await answer(asked)
      assert.equal(end.status, 303)
      assert.match(end.headers.get('location')!, /\/device\/authorize\/done\?app=desktop$/)
      await until(async () => assert.ok((await windows(app))[0]!.visible))
      await page.getByRole('heading', { name: 'Connect your subscriptions' }).waitFor()
    },
  },

  'feedback: sent with the kind of page and nothing that names the session, and kept when it fails': async ({ page, base }) => {
    await go(page, '/session/cs_login')
    await until(async () => assert.ok(await desk.tray()))
    await desk.clickTray('Send Feedback…')
    const dialog = page.getByRole('dialog', { name: 'Send feedback' })
    await dialog.getByRole('textbox').fill('please fail')
    await page.keyboard.press('Control+Enter')
    await dialog.getByText("Your feedback wasn't sent.").waitFor()
    await dialog.getByRole('textbox').fill('The tray is nice')
    await dialog.getByRole('button', { name: 'Send' }).click()
    await page.getByText('Thanks for your feedback').waitFor()
    const sent = (await (await fetch(`${base}/test/feedback`)).json()) as { message: string; screen: string }[]
    assert.deepEqual(sent.map(({ message, screen }) => [message, screen]), [['The tray is nice', '/session']])
    assert.ok(!JSON.stringify(sent).includes('cs_login'))
  },
}
