import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// What an agent asks of the app, from a server that lists it (dev/fake/asks.ts). Each picture also checks that a yes
// comes only after all of it was in view, and that one answer closes it.

const say = async (page: Page, text: string) => {
  const box = page.locator('main textarea:not([inert] *)')
  await box.fill(text)
  await box.press('Enter')
}
const card = (page: Page, name: string) => page.getByRole('group', { name })
/** Scrolls the card to its end, as "Show the rest" does. */
const readAll = async (page: Page) => {
  const rest = page.getByRole('button', { name: 'Show the rest' })
  await rest.first().waitFor()
  for (let at = 0; at < 30 && (await rest.count()); at++) {
    await rest.click()
    await page.waitForTimeout(120)
  }
}
const size = [1280, 800] as [number, number]

export default {
  start: {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'ask to start')
      const asked = card(page, 'Start this in its own session?')
      await asked.waitFor()
      assert.equal(await asked.getByRole('button', { name: 'New session' }).count(), 0, 'a yes before all of the task was in view')
      for (const line of ['Edit files', "Your organization's key", 'This computer', 'website']) await asked.getByText(line).waitFor()
      await asked.getByText('U+200B').first().waitFor()
    },
  },
  'start-read': {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'ask to start')
      const asked = card(page, 'Start this in its own session?')
      await page.getByRole('button', { name: 'Show the rest' }).waitFor()
      // Pressed in the moment the button comes up, as a click under way is.
      await page.evaluate(
        () =>
          new Promise<void>((resolve) => {
            const watch = new MutationObserver(() => {
              const button = Array.from(document.querySelectorAll('button')).find((one) => one.textContent === 'New session' && one.closest('[role=group]'))
              if (!button) return
              watch.disconnect()
              button.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }))
              resolve()
            })
            watch.observe(document.body, { subtree: true, childList: true })
            const part = document.querySelector('[data-request]')!
            part.scrollTop = part.scrollHeight
          }),
      )
      await page.waitForTimeout(300)
      assert.equal(await asked.count(), 1, 'a click as the button came up answered')
      await page.waitForTimeout(700)
    },
  },
  'start-answered': {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'ask to start')
      const asked = card(page, 'Start this in its own session?')
      await readAll(page)
      await page.waitForTimeout(700)
      await asked.getByRole('button', { name: 'Do it here' }).click()
      await asked.waitFor({ state: 'detached' })
      // It stays answered for a page that starts again.
      await page.reload()
      await page.getByRole('log').waitFor()
      await page.waitForTimeout(500)
      assert.equal(await asked.count(), 0)
    },
  },
  delete: {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'ask to delete')
      await card(page, 'Delete “Old notes”?').getByRole('button', { name: 'Delete session' }).waitFor()
    },
  },
  // A schedule that the agent wrote: a short card, and one press turns it on.
  schedule: {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'ask for a schedule')
      const asked = card(page, 'Turn on the schedule “Weekly packages”?')
      await asked.getByRole('button', { name: 'Turn on' }).waitFor()
      for (const line of ['Fridays at 09:00', 'website', 'A new worktree for each run', 'Runs only while Nexus is open on this computer']) await asked.getByText(line).waitFor()
    },
  },
  'schedule-phone': {
    path: '/session/cs_images',
    size: [390, 844],
    run: async (page) => {
      await say(page, 'ask for a schedule')
      await card(page, 'Turn on the schedule “Weekly packages”?').getByRole('button', { name: 'Turn on' }).waitFor()
    },
  },
  'schedule-on': {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'ask for a schedule')
      const asked = card(page, 'Turn on the schedule “Weekly packages”?')
      await asked.getByRole('button', { name: 'Turn on' }).waitFor()
      await page.waitForTimeout(700)
      await asked.getByRole('button', { name: 'Turn on' }).click()
      await asked.waitFor({ state: 'detached' })
    },
  },
  // One that never asks and has a long message: all of it comes into view before Turn on does.
  'schedule-long': {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'ask to schedule')
      const asked = card(page, 'Turn on “Nightly checks”?')
      await asked.waitFor()
      assert.equal(await asked.getByRole('button', { name: 'Turn on' }).count(), 0, 'a yes before all of the schedule was in view')
      for (const line of ['Do everything: never asks', 'Billed to your Claude plan', 'Mon, Wed at 02:00', 'A webhook can start it too']) await asked.getByText(line).waitFor()
    },
  },
  'schedule-narrow': {
    path: '/session/cs_images',
    size: [760, 560],
    run: async (page) => {
      await say(page, 'ask to schedule')
      await readAll(page)
      await card(page, 'Turn on “Nightly checks”?').getByRole('button', { name: 'Turn on' }).waitFor()
    },
  },
  undo: {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'archive for me')
      const list = page.getByRole('list', { name: 'What the agent changed' })
      await list.getByText('The agent archived 2 sessions').waitFor()
    },
  },
  undone: {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'archive for me')
      const list = page.getByRole('list', { name: 'What the agent changed' })
      await list.getByRole('button', { name: 'Undo' }).click()
      await list.waitFor({ state: 'detached' })
    },
  },
  // A page that the agent published: a card under the call, which opens the page to read.
  published: {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'publish a page')
      await page.getByRole('log').getByRole('button', { name: /Spend dashboard Open/ }).waitFor()
    },
  },
  'published-open': {
    path: '/session/cs_images',
    size,
    run: async (page) => {
      await say(page, 'publish a page')
      await page.getByRole('log').getByRole('button', { name: /Spend dashboard Open/ }).click()
      await page.locator('iframe[title="Spend dashboard"]').waitFor()
    },
  },
} satisfies Shots
