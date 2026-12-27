import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import { type Checks, pause, until } from './lab'

// A session with Nexus, the person's own agent, in the real window: the desktop's host speaks to the (fake) agent
// service, and the page has the answers through it.

const allow = (page: Page) => page.getByRole('button', { name: /^Allow\b(?! always)/ })
const ask = async (page: Page, words: string) => {
  const box = page.locator('[data-composer]:not([inert] *)')
  await box.fill(words)
  await box.press('Enter')
}
const mail = 'email Ana that the review moves to Friday'

export const nexus: Checks = {
  'nexus: a session starts, a message is approved, taken back, and another one declined': {
    world: 'nexus',
    run: async ({ page, fake }) => {
      // What the service was told: the page can say "Undone" only when this went out.
      const decided = () => fake.asked().map((path) => /\/(approve|cancel|decline)(?:$|\?)/.exec(path)?.[1]).filter(Boolean)
      await page.locator('main').getByRole('button', { name: 'docs', exact: true }).click()
      await page.getByRole('option', { name: 'No project' }).or(page.getByRole('menuitemcheckbox', { name: 'No project' })).first().click()
      await page.locator('main').getByRole('button', { name: 'Local', exact: true }).click()
      await page.getByRole('menuitemcheckbox', { name: /^Nexus/ }).click()
      await page.getByText('What can I help you with?').waitFor()

      await ask(page, mail)
      await page.waitForURL(/#\/session\/(?!new_)/)
      await allow(page).waitFor()
      // The clock of the service, not of this computer: the fake lives in another month.
      await page.getByText('Expires in 30 min').waitFor()
      await page.getByText('Hi Ana,').waitFor()
      // Nothing is allowed by a press that began before the card was there.
      await pause(1_200)
      await allow(page).click()
      await page.getByText(/Sending in \d+ s/).waitFor()
      await page.getByRole('button', { name: 'Undo', exact: true }).click()
      await page.getByText('Undone. Nothing was sent.').waitFor()
      assert.deepEqual(decided(), ['approve', 'cancel'])

      await ask(page, mail)
      await allow(page).waitFor()
      await pause(1_200)
      await page.getByRole('button', { name: 'Decline', exact: true }).click()
      await until(async () => assert.equal(await allow(page).count(), 0))
      await page.getByText('Declined').first().waitFor()
      assert.deepEqual(decided(), ['decline'])
    },
  },
}
