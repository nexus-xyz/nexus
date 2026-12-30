import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The person's own agents: a program that an agent proposes, the person checks and adds, and then starts sessions with.
// Each picture walks there from the proposal, so each also checks the steps before it.

const box = (page: Page) => page.locator('main textarea:not([inert] *)')
const say = async (page: Page, text: string) => {
  await box(page).fill(text)
  await box(page).press('Enter')
}
const go = (page: Page, path: string) => page.evaluate((to) => void (location.hash = to), path)
const asked = (page: Page) => page.getByRole('group', { name: 'Add “Hermes” as your own agent?' })

async function propose(page: Page) {
  await say(page, 'add an agent')
  await asked(page).waitFor()
}
async function add(page: Page) {
  await propose(page)
  const rest = asked(page).getByRole('button', { name: 'Show the rest' })
  const yes = asked(page).getByRole('button', { name: 'Add agent' })
  for (let at = 0; at < 30 && !(await yes.count()); at++) {
    if (await rest.count()) await rest.click()
    await page.waitForTimeout(120)
  }
  // A click that was on its way when the button came up adds nothing.
  await page.waitForTimeout(1000)
  await yes.click()
  await asked(page).waitFor({ state: 'detached' })
}
async function pick(page: Page) {
  await add(page)
  await go(page, '/?project=pr_website')
  await page.getByRole('button', { name: /Opus/ }).first().click()
  await page.getByRole('tab', { name: /Your own agents/ }).click()
  await page.getByRole('option', { name: /Hermes/ }).waitFor()
  // It has no levels, and those of the agent in use are not its own.
  assert.equal(await page.getByText('Effort', { exact: true }).count(), 0)
}
async function start(page: Page) {
  await pick(page)
  await page.getByRole('option', { name: /Hermes/ }).first().click()
  await page.getByRole('main').getByRole('button', { name: /Hermes/ }).waitFor()
  await say(page, 'Sort the pictures by size')
  await page.getByRole('log').getByText('Sort the pictures by size').waitFor()
  assert.equal(await page.locator('[data-view]:not([inert]) [data-begins]').getByRole('button', { name: 'Stop' }).count(), 0)
  await page.waitForFunction(() => /session\/custom-/.test(location.hash))
}
const size = [1280, 800] as [number, number]
const at = { path: '/session/cs_images', size }

export default {
  proposal: { ...at, run: propose },
  picker: { ...at, run: pick },
  session: {
    ...at,
    run: async (page) => {
      await start(page)
      // It picks its model and its permissions itself, and has no way back.
      assert.equal(await page.getByRole('main').getByRole('button', { name: /Opus|Permissions/ }).count(), 0)
      assert.equal(await page.getByRole('button', { name: 'Rewind to here' }).count(), 0)
    },
  },
  settings: {
    ...at,
    run: async (page) => {
      await add(page)
      await go(page, '/settings?section=agents')
      await page.getByText('hermes acp --profile work').scrollIntoViewIfNeeded()
    },
  },
  removed: {
    ...at,
    run: async (page) => {
      await start(page)
      const session = await page.evaluate(() => location.hash.slice(1))
      // The service stops its sessions with it. The fake does not, so the person does.
      const works = page.locator('[data-view]:not([inert])').getByText('Esc to stop')
      await works.waitFor()
      await box(page).press('Escape')
      await works.waitFor({ state: 'hidden' })
      await go(page, '/settings?section=agents')
      await page.getByRole('button', { name: 'Remove Hermes' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Remove' }).click()
      await page.getByText('None yet').waitFor()
      await go(page, session)
      await page.getByRole('log').getByText('Sort the pictures by size').waitFor()
      await box(page).waitFor({ state: 'detached' })
      await works.waitFor({ state: 'hidden' })
      const line = page.getByRole('status').filter({ hasText: 'was removed from your agents' })
      await line.getByRole('button', { name: 'New session' }).waitFor()
    },
  },
} satisfies Shots
