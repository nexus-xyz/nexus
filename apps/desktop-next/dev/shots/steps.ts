import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The cards of what an agent did: every kind of step, and every state of one.

const phone: [number, number] = [390, 844]
const world = 'steps'
const log = (page: Page) => page.getByRole('log')
/** Opens the cards that are closed. */
const open = async (page: Page, words: string) => {
  await log(page).getByText(words).waitFor()
  for (const card of await log(page).locator('[data-header][aria-expanded=false]').all()) await card.click()
}
const kinds = async (page: Page) => {
  await open(page, 'reads the file in parts')
  const earlier = log(page).getByRole('button', { name: 'earlier' })
  await earlier.waitFor()
  await earlier.click()
  await log(page).getByText('Named the session').waitFor()
  // What Nexus does for itself is not counted.
  await log(page).getByRole('button', { name: 'Used 11 tools' }).waitFor()
}
const failed = async (page: Page) => {
  await open(page, 'Sentry did not answer.')
  await log(page).getByText('Connection timed out after 5 s').waitFor()
  assert.equal(await log(page).getByRole('button', { name: 'Ask to fix' }).count(), 1, 'a failed command is work as usual')
}
const waits = async (page: Page) => {
  await log(page).getByRole('button', { name: 'Waiting for approval' }).waitFor()
  await page.getByRole('group', { name: /wants to use Slack/ }).waitFor()
  assert.equal(await page.getByRole('button', { name: /^Allow( Ctrl.*)?$/ }).count(), 1, 'the question is asked once')
}
const allows = (page: Page) => log(page).getByRole('button', { name: 'Allow', exact: true })
const long = (page: Page) => log(page).getByRole('button', { name: '43 earlier' }).waitFor()
const names = (page: Page) => open(page, 'Done.')

export default {
  closed: { world, path: '/session/cs_kinds', run: (page) => log(page).getByRole('button', { name: 'Used 11 tools' }).waitFor() },
  kinds: { world, path: '/session/cs_kinds', size: [1280, 1000], run: kinds },
  'kinds-phone': { world, path: '/session/cs_kinds', size: phone, run: kinds },
  failed: { world, path: '/session/cs_failed', run: failed },
  'failed-phone': { world, path: '/session/cs_failed', size: phone, run: failed },
  one: { world, path: '/session/cs_one', run: (page) => log(page).getByText('It did not go out.').waitFor() },
  long: { world, path: '/session/cs_long', run: long },
  waits: { world, path: '/session/cs_waits', run: waits },
  'waits-phone': { world, path: '/session/cs_waits', size: phone, run: waits },
  asks: { world, path: '/session/cs_asks', size: [1280, 900], run: async (page) => assert.equal(await allows(page).nth(2).waitFor().then(() => allows(page).count()), 3, 'each row asks its own') },
  /** Out of view, the row leaves its question to the card over the composer, and takes it back. */
  'waits-away': {
    world,
    path: '/session/cs_asks',
    size: [1280, 520],
    run: async (page) => {
      await allows(page).first().waitFor()
      await page.waitForTimeout(1300)
      const over = page.locator('[data-prompts]')
      await log(page).evaluate((one) => (one.scrollTop = 0))
      await over.getByText('npm install').first().waitFor()
      assert.equal(await allows(page).count(), 0, 'the question is asked twice')
      // With room for the rows, they ask again.
      await page.setViewportSize({ width: 1280, height: 900 })
      await allows(page).first().waitFor()
      assert.equal(await over.getByText('npm install').count(), 0, 'the question is asked twice')
    },
  },
  agents: {
    world,
    path: '/session/cs_agents',
    run: async (page) => {
      await log(page).getByRole('button', { name: /Read the routes/ }).click()
      await log(page).getByText('src/routes/**').or(log(page).getByRole('button', { name: /^Explored/ })).first().waitFor()
    },
  },
  setup: { world, path: '/session/cs_setup', run: (page) => log(page).getByRole('button', { name: 'Stop setup' }).waitFor() },
  names: { world, path: '/session/cs_names', run: names },
  'names-phone': { world, path: '/session/cs_names', size: phone, run: names },
  /** An open step: its output, under the row. */
  output: {
    path: '/session/cs_login',
    run: async (page) => {
      await open(page, 'All 48 tests pass.')
      await log(page).getByRole('button', { name: /^Edited/ }).click()
      await log(page).getByRole('button', { name: /^Ran npm/ }).click()
      await page.getByText('more lines').waitFor()
    },
  },
  /** It works through services, asks once, folds by itself and answers. */
  works: {
    path: '/session/cs_images',
    run: async (page) => {
      await page.locator('main textarea:not([inert] *)').fill('What is left for the release?')
      await page.keyboard.press('Enter')
      const allow = page.getByRole('button', { name: /^Allow( Ctrl.*)?$/ })
      await allow.waitFor({ timeout: 30_000 })
      // A press just as the question comes is not an answer to it.
      await page.waitForTimeout(800)
      await allow.click()
      const card = log(page).getByRole('button', { name: /^Used 6 tools/ })
      await card.waitFor()
      assert.equal(await card.getAttribute('aria-expanded'), 'false', 'it folds when the answer starts')
      await log(page).getByText('Nothing else in the milestone').waitFor({ timeout: 20_000 })
      await card.click()
    },
  },
} satisfies Shots
