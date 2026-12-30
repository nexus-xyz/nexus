import { strict as assert } from 'node:assert'
import type { Page, WebSocketRoute } from 'playwright-core'
import { aside, box, instead, log, ready, say } from './often'
import type { Shots } from './shots'

// What goes wrong on an ordinary day, and what the app says then. Each one is caused here, and read back.

const login = { path: '/session/cs_login' }
/** A turn that ends with these words of the server, and the line that stands for them. */
const fails = (words: string, line: string | RegExp, button: string) => ({
  path: '/session/cs_images',
  run: async (page: Page) => {
    await say(page, `fail with ${words}`)
    const message = log(page).getByRole('alert').getByText(line).first()
    await message.waitFor()
    await log(page).getByRole('button', { name: button }).first().waitFor()
    assert.ok(await message.evaluate((el) => el.clientWidth > el.clientHeight), 'the buttons squeezed the notice into a column')
  },
})

export default {
  'budget-line': fails('Your monthly limit is used up. Calls resume on January 1.', /Your monthly limit in Acme is used up\./, 'Copy message to ask'),
  'key-line': fails('No OpenAI key for this organization yet.', /Acme has no OpenAI key yet\./, 'Add key'),
  // Refused: the words are kept under it, and Edit brings them back to the box.
  'unsent-edit': {
    ...login,
    run: async (page) => {
      await instead(page, 'sendSessionMessage', 'The disk of this computer is full.')
      await ready(page)
      await say(page, 'Now the header')
      const alert = log(page).getByRole('alert')
      await alert.getByText('Not sent. The disk of this computer is full.').waitFor()
      await page.screenshot({ path: 'out/shots/rarely/unsent-first.png' })
      await alert.getByRole('button', { name: 'Edit' }).click()
      assert.equal(await box(page).inputValue(), 'Now the header')
      await alert.waitFor({ state: 'detached' })
      assert.equal(await log(page).getByText('Now the header', { exact: true }).count(), 0, 'it is there twice')
    },
  },
  // One got no answer: the next stays on this device until that one is with the session.
  'held-back': {
    ...login,
    run: async (page) => {
      await instead(page, 'sendSessionMessage')
      await ready(page)
      for (const text of ['Now the header', 'Then the footer']) await say(page, text)
      const list = page.getByRole('list', { name: 'Queued messages' })
      await list.getByText('Waits for the message before it').waitFor()
      await page.screenshot({ path: 'out/shots/rarely/held-first.png' })
      await list.getByRole('listitem').hover()
      for (const name of ['Send now', 'Edit', 'Remove']) await list.getByRole('button', { name }).waitFor()
      await page.screenshot({ path: 'out/shots/rarely/held-hover.png' })
      await page.mouse.move(0, 0)
      await page.getByRole('button', { name: 'Discard' }).waitFor({ timeout: 40_000 })
    },
  },
  'rename-refused': {
    ...login,
    run: async (page) => {
      await instead(page, 'updateSession', 'The disk of this computer is full.')
      await ready(page)
      await page.getByRole('button', { name: 'Session options' }).click()
      await page.getByRole('menuitem', { name: 'Rename' }).click()
      // The field comes once the menu is gone.
      await page.locator('header').getByRole('textbox').waitFor()
      await page.keyboard.type('Another name')
      await page.keyboard.press('Enter')
      await page.getByText("Couldn't change the session", { exact: true }).first().waitFor()
      await page.locator('header').getByText('Fix the login redirect').first().waitFor()
    },
  },
  // The side chat is refused: said, and the question is not lost.
  'side-refused': {
    ...login,
    run: async (page) => {
      await instead(page, 'startFromSession', 'The disk of this computer is full.')
      await ready(page)
      await say(page, '/side Which links are broken?')
      await page.getByText("Couldn't start from this session", { exact: true }).first().waitFor()
      assert.equal(await box(page).inputValue(), '/side Which links are broken?')
    },
  },
  // A notice comes up while a menu is open: Escape still closes the menu, and the words go to the box. From inside the
  // notice, Escape closes the notice.
  'notice-over-menu': {
    ...login,
    run: async (page) => {
      const notice = page.getByText("Couldn't start from this session", { exact: true })
      await page.routeWebSocket(/\/engine$/, (socket) => {
        const server = socket.connectToServer()
        socket.onMessage((frame) => {
          const { id, call } = JSON.parse(String(frame)) as { id: number; call?: string }
          if (call !== 'startFromSession') return server.send(frame)
          setTimeout(() => socket.send(JSON.stringify({ id, error: { type: 'api_error', code: 'internal_error', message: 'The disk of this computer is full.' } })), 1500)
        })
      })
      await page.reload()
      await ready(page)
      await say(page, '/side Which links are broken?')
      await page.getByRole('button', { name: 'Session options' }).click()
      await page.getByRole('menu').waitFor()
      await notice.waitFor()
      await page.screenshot({ path: 'out/shots/rarely/notice-over-menu-open.png' })
      await page.keyboard.press('Escape')
      await box(page).fill('Now the header')
      await page.getByRole('menu').waitFor({ state: 'detached' })
      assert.equal(await box(page).inputValue(), 'Now the header')
      assert.equal(await notice.count(), 1, 'Escape took the notice')
      await page.keyboard.press('F8')
      await page.keyboard.press('Tab')
      await page.keyboard.press('Escape')
      await notice.waitFor({ state: 'detached' })
      await say(page, '/side Which links are broken?')
      await notice.waitFor()
      // The pointer on it holds it, and without it goes by itself.
      await notice.hover()
      await page.waitForTimeout(5600)
      assert.equal(await notice.count(), 1, 'it left under the pointer')
      await page.mouse.move(400, 300)
      await notice.waitFor({ state: 'detached', timeout: 6000 })
    },
  },
  // A file that is named in a side chat opens beside the session, as in the session itself.
  'side-file': {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      const pane = await aside(page)
      await pane.locator('textarea').fill('write a file')
      await pane.locator('textarea').press('Enter')
      await pane.getByRole('link', { name: 'the login handler' }).or(pane.getByRole('button', { name: 'the login handler' })).last().click()
      await page.getByRole('tab', { name: /^Files/, selected: true }).waitFor()
    },
  },
  // Nexus's cloud is away: a start there says so, and the message stays.
  'cloud-away': {
    run: async (page) => {
      let gone = false
      const open = new Set<WebSocketRoute>()
      await page.routeWebSocket(/\/v1\/core$/, (socket) => {
        if (gone) return void socket.close({ code: 1012 })
        open.add(socket)
        socket.connectToServer()
      })
      await page.reload()
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
      await page.getByRole('option', { name: /^docs/ }).first().click()
      gone = true
      for (const socket of open) void socket.close({ code: 1012 })
      await box(page).fill('Rewrite the quick start')
      await page.getByText(/^Nexus's cloud can't be reached\./).first().waitFor()
      await box(page).press('Enter')
      await page.waitForTimeout(500)
      assert.equal(await box(page).inputValue(), 'Rewrite the quick start')
    },
  },
} satisfies Shots
