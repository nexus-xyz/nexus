import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Each picture also checks what a press may and may not do, so a wrong one fails the run.

const composer = (page: Page) => page.locator('main textarea:not([inert] *)')
const say = async (page: Page, text: string) => {
  await composer(page).fill(text)
  await composer(page).press('Enter')
}
const wants = (page: Page) => page.getByRole('group', { name: 'Claude Code wants to run a command' })
const button = (page: Page, name: string) => page.getByRole('button', { name })
/** Waits for the first frame that `wants` is in, and presses in the same moment, as a key under way does. */
const pressAtOnce = (page: Page, key: string, held = false) =>
  page.evaluate(
    ([key, held]) =>
      new Promise<void>((resolve) => {
        const watch = new MutationObserver(() => {
          if (!document.querySelector('[data-prompts] [role=group]')) return
          watch.disconnect()
          requestAnimationFrame(() => {
            const target = document.activeElement ?? document.body
            target.dispatchEvent(new KeyboardEvent('keydown', { key: key as string, code: key as string, ctrlKey: key === 'Enter', metaKey: false, repeat: held as boolean, bubbles: true, cancelable: true }))
            resolve()
          })
        })
        watch.observe(document.body, { subtree: true, childList: true })
      }),
    [key, held],
  )
const text = (page: Page) => page.locator('main').innerText()

export default {
  // Mod+Enter in the moment the card appears must not allow it. After a moment it does.
  'at-once': {
    path: '/session/cs_images',
    run: async (page) => {
      const pressed = pressAtOnce(page, 'Enter')
      await say(page, 'ask permission')
      // Somebody who goes on typing keeps the focus.
      while (!(await wants(page).count())) await composer(page).pressSequentially('and ', { delay: 20 })
      await pressed
      await page.waitForTimeout(700)
      assert.equal(await wants(page).count(), 1, 'a press as the card came up allowed it')
      assert.equal(await page.evaluate(() => document.activeElement?.tagName), 'TEXTAREA', 'the focus left somebody who typed')
      await composer(page).fill('')
      await page.waitForTimeout(1600)
      await page.evaluate(() => document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, repeat: true, bubbles: true, cancelable: true })))
      await page.waitForTimeout(300)
      assert.equal(await wants(page).count(), 1, 'a held key allowed it')
    },
  },
  // The agent has a rule to save: the request that comes up in front of the person offers it, and says where it holds.
  always: {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'ask permission to remember')
      await button(page, 'Allow always…').click()
      await page.getByRole('menuitem', { name: /Always allow in this project/ }).getByText('Bash(npm test:*)').waitFor()
    },
  },
  'always-pressed': {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'ask permission to remember')
      await button(page, 'Allow always…').click()
      await page.waitForTimeout(1000)
      await page.getByRole('menuitem', { name: /Always allow in this project/ }).click()
      await wants(page).waitFor({ state: 'detached' })
      await page.getByText('48 passed').or(page.getByText('Then I leave')).or(page.getByText(/^Worked for/).nth(1)).first().waitFor()
    },
  },
  // A card never takes the cursor from the message box, and Enter or Space alone never allows.
  waiting: {
    path: '/session/cs_deps',
    run: async (page) => {
      await wants(page).waitFor()
      await page.waitForTimeout(700)
      assert.ok(await page.evaluate(() => !document.activeElement?.textContent?.startsWith('Allow')), 'Allow took the focus')
    },
  },
  'empty-box': {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'ask permission')
      await wants(page).waitFor()
      // Long after the last letter, and past the moment in which no key counts.
      await page.waitForTimeout(2300)
      assert.equal(await page.evaluate(() => document.activeElement?.tagName), 'TEXTAREA', 'the card took the cursor from the empty box')
      await page.keyboard.press('Enter')
      await page.keyboard.press('Space')
      await page.waitForTimeout(300)
      assert.equal(await wants(page).count(), 1, 'Enter or Space alone allowed it')
      await composer(page).fill('')
    },
  },
  // Somebody stopped to think, with words in the box: every way to send them sends them, and allows nothing.
  'words-in-the-box': {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'ask permission')
      await composer(page).fill('wait, not yet')
      await wants(page).waitFor()
      await page.waitForTimeout(2300)
      assert.equal(await composer(page).inputValue(), 'wait, not yet')
      await page.keyboard.press('ControlOrMeta+Enter')
      await page.waitForTimeout(400)
      assert.equal(await wants(page).count(), 1, 'Mod+Enter on a message allowed the command')
      await composer(page).fill('and this')
      await page.waitForTimeout(1700)
      await page.keyboard.press('Enter')
      await page.waitForTimeout(400)
      assert.equal(await wants(page).count(), 1, 'Enter on a message allowed the command')
    },
  },
  allowed: {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'ask permission')
      await wants(page).waitFor()
      await page.waitForTimeout(700)
      await page.keyboard.press('ControlOrMeta+Enter')
      await wants(page).waitFor({ state: 'detached' })
      await page.getByText('Tell me if you want the same change').waitFor()
    },
  },
  escape: {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'ask permission')
      await wants(page).waitFor()
      await page.keyboard.press('Escape')
      await button(page, 'Deny with a reason…').click()
      const reason = page.getByRole('textbox', { name: 'Deny' })
      assert.equal(await page.getByRole('button', { name: 'Deny', exact: true }).count(), 1, 'a second Deny in the footer drops the typed reason')
      await reason.fill('Use pnpm')
      // Escape leaves a field with words in it and keeps them (app/typing.ts). Again, outside it, it does nothing.
      await reason.press('Escape')
      assert.equal(await reason.inputValue(), 'Use pnpm')
      assert.ok(await reason.evaluate((field) => field !== document.activeElement), 'Escape left the cursor in the field')
      await page.keyboard.press('Escape')
      assert.equal(await reason.inputValue(), 'Use pnpm')
      // Emptied, Escape closes the field.
      await reason.fill('')
      await reason.press('Escape')
      assert.equal(await reason.count(), 0)
      await page.waitForTimeout(300)
      assert.equal(await wants(page).count(), 1)
      assert.ok(!(await text(page)).includes('Stopped'), 'Escape stopped the turn')
      await button(page, 'Deny with a reason…').click()
      await reason.fill('Use pnpm')
    },
  },
  long: {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'a long command')
      await wants(page).waitFor()
      await page.waitForTimeout(700)
      assert.equal(await page.getByRole('button', { name: /^Allow/ }).count(), 0, 'Allow shows before the end was in view')
      await page.keyboard.press('ControlOrMeta+Enter')
      await page.waitForTimeout(200)
      assert.equal(await wants(page).count(), 1)
    },
  },
  'long-end': {
    path: '/session/cs_images',
    size: [900, 700],
    run: async (page) => {
      await say(page, 'a long command')
      await wants(page).waitFor()
      for (let i = 0; i < 20 && (await button(page, 'Show the rest').count()); i++) await button(page, 'Show the rest').click()
      await page.getByRole('button', { name: /^Allow/ }).first().waitFor()
    },
  },
  several: {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'two requests')
      await page.getByRole('group', { name: '2 commands need permission' }).waitFor()
    },
  },
  secret: {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'needs a secret')
      await page.getByRole('group', { name: 'Claude Code asks for a secret' }).waitFor()
      await page.getByLabel('The secret').fill('hunter2-very-private')
      assert.equal(await page.getByLabel('The secret').getAttribute('type'), 'password')
    },
  },
  'secret-given': {
    path: '/session/cs_images',
    run: async (page) => {
      const logged: string[] = []
      page.on('console', (message) => logged.push(message.text()))
      await say(page, 'needs a secret')
      await page.getByLabel('The secret').fill('hunter2-very-private')
      await page.getByLabel('The secret').press('Enter')
      await page.getByText('Tell me if you want the same change').waitFor()
      const kept = await page.evaluate(() => document.documentElement.outerHTML + JSON.stringify({ ...localStorage }) + JSON.stringify({ ...sessionStorage }))
      assert.ok(!(kept + logged.join()).includes('hunter2'), 'the secret stayed somewhere')
    },
  },
  questions: {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'a private question')
      await page.getByRole('group', { name: 'Claude Code has 2 questions' }).waitFor()
      await page.waitForTimeout(100)
      // A number meant for the message box answers nothing; on the card it does.
      await page.keyboard.press('1')
      assert.equal(await composer(page).inputValue(), '1')
      await composer(page).fill('')
      await page.getByRole('radio', { name: /GitHub/ }).first().focus()
      await page.keyboard.press('1')
      await page.getByLabel(/one-time code/).fill('123456-private')
      assert.equal(await page.getByLabel(/one-time code/).getAttribute('type'), 'password')
    },
  },
  'questions-review': {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'a private question')
      await page.getByRole('radio', { name: /^GitHub/ }).or(page.getByRole('radio', { name: /GitHub/ })).first().click()
      await page.getByLabel(/one-time code/).fill('123456-private')
      await page.getByLabel(/one-time code/).press('Enter')
      await page.getByText('Private answer').waitFor()
      assert.ok(!(await page.content()).includes('123456'), 'the review shows the private answer')
    },
  },
  // Two presses of Fork make one session. A session that runs or is archived offers no way back.
  'fork-once': {
    path: '/session/cs_images',
    run: async (page) => {
      // The rows themselves, by their whole name: the menu's button carries the name too. The new one is "Fork of" it.
      const rows = page.getByRole('button', { name: /^(Fork of )?Make the images smaller$/ })
      await rows.first().waitFor()
      // A second fork must not hide behind "Show more".
      const all = async () => {
        const more = page.getByRole('button', { name: /^Show \d+ more$/ })
        while (await more.count()) await more.first().click()
        return rows.count()
      }
      const before = await all()
      await button(page, 'Fork from here').first().dblclick({ force: true })
      await page.waitForFunction(() => !location.hash.includes('cs_images'))
      await page.waitForTimeout(600)
      assert.equal(await all(), before + 1, 'two presses made two forks')
    },
  },
  'no-way-back': {
    path: '/session/cs_images',
    run: async (page) => {
      await button(page, 'Rewind to here').first().waitFor({ state: 'attached' })
      await say(page, 'stream')
      await button(page, 'Stop').waitFor()
      assert.equal(await button(page, 'Rewind to here').count(), 0, 'a running session offers Rewind')
      await button(page, 'Stop').click()
      await button(page, 'Rewind to here').first().waitFor({ state: 'attached' })
      await button(page, 'Session options').click()
      await page.getByRole('menuitem', { name: 'Archive' }).click()
      await page.evaluate(() => (location.hash = '#/session/cs_images'))
      await page.getByText('This session is archived.').waitFor()
      assert.equal(await button(page, 'Rewind to here').count(), 0, 'an archived session offers Rewind')
      assert.equal(await button(page, 'Ask again').count(), 0)
    },
  },
  plan: { path: '/session/cs_images', run: async (page) => (await say(page, 'make a plan'), page.getByRole('group', { name: /has a plan/ }).waitFor()) },
  'plan-small': { path: '/session/cs_images', size: [1050, 640], run: async (page) => (await say(page, 'make a plan'), page.getByRole('group', { name: /has a plan/ }).waitFor()) },
  'plan-narrow': { path: '/session/cs_images', size: [720, 640], run: async (page) => (await say(page, 'make a plan'), page.getByRole('group', { name: /has a plan/ }).waitFor()) },
  // A yes that also changes the mode: the agent goes on in it.
  'plan-auto-edits': {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'make a plan')
      const card = page.getByRole('group', { name: /has a plan/ })
      await card.waitFor()
      await page.waitForTimeout(700)
      await card.getByRole('button', { name: 'Edit files' }).click()
      await card.waitFor({ state: 'detached' })
      await page.getByRole('button', { name: /Edit files/ }).waitFor()
    },
  },
} satisfies Shots
