import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Incognito on New session, and an incognito chat with the question before it closes.

const world = 'incognito'
const toggle = (page: Page) => page.getByRole('button', { name: 'Incognito chat' })
/** The wipe and the cascade after it are over. */
const settled = (page: Page) => page.waitForTimeout(900)
const turnOn = async (page: Page) => {
  await toggle(page).click()
  await page.getByRole('heading', { name: 'Incognito session' }).waitFor()
  // A session on the person's own plan: its terms apply, and Nexus picks no host.
  assert.equal(await page.getByText('Zero-retention models only').count(), 0)
  await settled(page)
}
async function chatted(page: Page) {
  const box = page.getByPlaceholder('Reply privately')
  await box.fill('Draft a note to my landlord about the heating')
  await box.press('Enter')
  await page.getByText('Nothing of this is saved. I was sent 0 earlier turns').waitFor()
}

export default {
  off: {
    world,
    path: '/',
    run: async (page) => {
      await toggle(page).waitFor()
      assert.equal(await toggle(page).getAttribute('aria-pressed'), 'false')
    },
  },
  on: {
    world,
    path: '/',
    run: async (page) => {
      await turnOn(page)
      assert.equal(await toggle(page).getAttribute('aria-pressed'), 'true')
      await page.getByPlaceholder('Ask privately').waitFor()
      await page.getByText('Runs on this device. Nothing is saved.').or(page.getByText(/Nexus keeps nothing|Deleted when you close it/)).first().waitFor()
    },
  },
  chat: { world, path: '/incognito', run: chatted },
  org: {
    world,
    path: '/settings?section=general',
    size: [1280, 1100],
    run: async (page) => {
      const row = page.getByRole('combobox', { name: 'Who can use incognito' })
      await row.scrollIntoViewIfNeeded()
      await row.getByText('Allowed').waitFor()
    },
  },
  close: {
    world,
    path: '/incognito',
    run: async (page) => {
      await chatted(page)
      await page.getByRole('button', { name: 'Close incognito chat' }).click()
      await page.getByRole('dialog', { name: 'Delete this incognito chat?' }).waitFor()
      await settled(page)
    },
  },
} satisfies Shots
