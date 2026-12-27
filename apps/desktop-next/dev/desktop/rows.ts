import { strict as assert } from 'node:assert'
import { chmod, mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { Page } from 'playwright-core'
import { type Checks, desk, until, windows } from './lab'
import { engine, saved } from './desk'
import { nearestSince, wheelAsOlderRowsCome } from '../wheel'

// Things that come up seldom, each once through the real window.

const go = (page: Page, to: string) => page.evaluate((to) => void (location.hash = to), to)
const box = (page: Page) => page.locator('main textarea:not([inert] *)')
const notes = async () => Object.entries(await desk.notes()).map(([id, note]) => ({ id, ...note }))

export const rows: Checks = {
  'nexus: an answer and a request for approval ring for a hidden app, say nothing of the answer, and a press opens the session': {
    world: 'nexus',
    async run({ app, page }) {
      const hidden = async (words: string) => {
        await box(page).fill(words)
        // A hidden window draws nothing more, so it hides first and the key comes after.
        await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.hide())
        await desk.clearNotes()
        await box(page).evaluate((field) => void field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true })))
      }
      const back = async (id: string, at: string) => {
        await desk.clickNote(id)
        await until(async () => assert.ok((await windows(app))[0]!.visible))
        await until(async () => assert.equal(await page.evaluate(() => location.hash), at))
      }
      await page.locator('main').getByRole('button', { name: 'docs', exact: true }).click()
      await page.getByRole('option', { name: 'No project' }).or(page.getByRole('menuitemcheckbox', { name: 'No project' })).first().click()
      await page.locator('main').getByRole('button', { name: 'Local', exact: true }).click()
      await page.getByRole('menuitemcheckbox', { name: /^Nexus/ }).click()
      await box(page).fill('What is left today?')
      await box(page).press('Enter')
      await page.waitForURL(/#\/session\/(?!new_)/)
      const at = await page.evaluate(() => location.hash)
      await page.getByRole('group', { name: 'Suggested replies' }).waitFor()
      const answer = await page.getByRole('log').innerText()

      await hidden('What is left today?')
      const done = await until(async () => {
        const found = (await notes()).find(({ body }) => /^Finished/.test(body))
        assert.ok(found, JSON.stringify(await notes()))
        return found
      }, 20_000)
      for (const line of answer.split('\n').filter((line) => line.length > 20 && !line.includes('What is left'))) assert.ok(!done.body.includes(line), `the notification tells the answer: ${line}`)
      await go(page, '/settings')
      await back(done.id, at)

      await hidden('email Ana that the review moves to Friday')
      const asks = await until(async () => {
        const found = (await notes()).find(({ body }) => !/^Finished/.test(body))
        assert.ok(found, JSON.stringify(await notes()))
        return found
      }, 20_000)
      assert.ok(!asks.body.includes('Hi Ana'), `the notification tells the message: ${asks.body}`)
      await go(page, '/settings')
      await back(asks.id, at)
      await page.getByRole('button', { name: /^Allow\b(?! always)/ }).waitFor()
    },
  },

  'nexus: a session with an answer that nobody read yet is told to the service as read when it opens': {
    world: 'nexus-many',
    async run({ page, fake }) {
      const reads = () => fake.asked().filter((path) => /\/agent\/conversations\/[^/]+\/read(\?|$)/.test(path)).length
      const unread = page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: /^What did Kim ask for/ }).first()
      await unread.waitFor()
      const before = reads()
      await unread.click()
      await until(() => assert.equal(reads(), before + 1))
    },
  },

  'editor: a press with Ctrl on a file that the agent read opens it there at its line': {
    world: 'reads',
    async env(home, base) {
      const bin = join(home, 'bin')
      await mkdir(bin)
      await writeFile(join(bin, 'cursor'), `#!/bin/sh\nprintf '%s\\n' "$@" > "${home}/opened"\n`)
      await chmod(join(bin, 'cursor'), 0o755)
      return { ...engine(base), PATH: `${bin}:${process.env.PATH}` }
    },
    async run({ page, home }) {
      await go(page, '/session/cs_reads')
      await page.getByRole('button', { name: /server\.ts/ }).first().click({ modifiers: ['Control'] })
      await until(async () => assert.equal(await readFile(join(home, 'opened'), 'utf8'), '--goto\n/home/sam/website/src/server.ts:42\n'))
    },
  },

  'session: who scrolls up as older rows come in is not sent back to the end': {
    world: 'older',
    async run({ page }) {
      await wheelAsOlderRowsCome(page, 900)
      await go(page, '/session/cs_long')
      const left = await nearestSince(page)
      assert.ok(left > 800, `it was put ${left} px from the end`)
      const toEnd = page.getByRole('button', { name: 'Go to the end' })
      await toEnd.click()
      await toEnd.waitFor({ state: 'detached' })
    },
  },

  'sign-in: one that ended while a message was typed gives the message back after the next sign-in': {
    world: 'first-day',
    env: saved({}),
    async run({ app, page, base }) {
      await app.evaluate(({ shell }) => void (shell.openExternal = () => Promise.resolve()))
      await box(page).fill('Fix the header on small screens')
      await page.waitForTimeout(1_500)
      await fetch(`${base}/v1/auth/logout`, { method: 'POST', body: '{}' })
      await go(page, '/inbox')
      await page.getByRole('heading', { name: 'Your sign-in expired' }).waitFor()
      await page.getByRole('button', { name: 'Continue with Google' }).click()
      await page.getByRole('heading', { name: 'Your sign-in expired' }).waitFor({ state: 'hidden', timeout: 20_000 })
      await go(page, '/')
      await until(async () => assert.equal(await box(page).inputValue(), 'Fix the header on small screens'))
      await box(page).press('Enter')
      await page.waitForURL(/#\/session\/(?!new_)/)
      await page.getByRole('log').getByText('Fix the header on small screens', { exact: true }).waitFor()
    },
  },

  'engine: one that does not start is said on New session, with the reason, and can be tried again': {
    env: async () => ({ NEXUS_HOST_BINARY: '/bin/false' }),
    async run({ page }) {
      const card = page.getByRole('alert', { name: "Nexus didn't start on this computer" })
      await card.waitFor({ timeout: 40_000 })
      await mkdir('out/desktop', { recursive: true })
      await page.screenshot({ path: 'out/desktop/seen-engine-broken.png' })
      await card.getByRole('button', { name: 'Show details' }).click()
      await card.getByRole('button', { name: 'Show the log file' }).waitFor()
      await card.getByRole('button', { name: 'Try again' }).click()
      await card.getByText('Still not working.').waitFor({ timeout: 40_000 })
      await page.screenshot({ path: 'out/desktop/seen-engine-again.png' })
    },
  },
}
