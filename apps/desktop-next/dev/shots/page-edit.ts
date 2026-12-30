import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Editing a page by hand.

const path = '/library?tab=yours&open=page%3Apag_art_3'
const source = (page: Page) => page.getByRole('textbox', { name: 'Page source' })
const shows = (page: Page, words: string, title = 'Spend dashboard') => page.frameLocator(`iframe[title="${title}"]:not([aria-hidden=true])`).getByText(words).first().waitFor()
const type = async (page: Page, words: string) => {
  await source(page).click()
  await page.keyboard.press('ControlOrMeta+End')
  await page.keyboard.type(words)
}
/** A second window of the same person, that edits too. */
async function other(page: Page) {
  const second = await page.context().newPage()
  // Each tab has a world of its own, unless it has the other's name.
  const tab = await page.evaluate(() => sessionStorage.getItem('nexus.tab')!)
  await second.addInitScript((name) => window.origin === 'null' || sessionStorage.setItem('nexus.tab', name), tab)
  await second.goto(page.url())
  await source(second).waitFor()
  await second.getByText('Spend went up', { exact: false }).first().click()
  await second.keyboard.press('End')
  await page.getByLabel(/^Also editing/).waitFor()
  await page.bringToFront()
}
const edited = async (page: Page) => {
  await source(page).waitFor()
  await shows(page, 'Spend went up')
}

export default {
  before: { path, run: (page) => shows(page, 'Spend went up') },
  'before-phone': { path, size: [390, 844], run: (page) => shows(page, 'Spend went up') },
  open: { path: `${path}&edit=1`, run: edited },
  typed: {
    path: `${path}&edit=1`,
    run: async (page) => {
      await edited(page)
      await type(page, '<p>Next month we expect less.</p>')
      await shows(page, 'Next month we expect less.')
      await page.getByRole('status').filter({ hasText: 'Saved as version 5' }).waitFor()
    },
  },
  together: { path: `${path}&edit=1`, run: async (page) => (await edited(page), await other(page)) },
  /** Who a cursor belongs to. */
  'together-name': { path: `${path}&edit=1`, run: async (page) => (await edited(page), await other(page), await page.locator('.cm-ySelectionCaret').hover(), await page.waitForTimeout(400)) },
  doc: { path: '/library?tab=shared&open=art_1&edit=1', run: async (page) => (await source(page).waitFor(), await shows(page, 'We open to everyone', 'Launch plan')) },
  offline: {
    path: `${path}&edit=1`,
    refused: 'ERR_',
    run: async (page) => {
      await edited(page)
      await page.route(/\/v1\/pages\//, (route) => route.abort())
      await type(page, '<p>On the train.</p>')
      await page.getByRole('status').filter({ hasText: 'Your edits are kept' }).waitFor()
      await page.waitForTimeout(300)
    },
  },
  refused: {
    path: `${path}&edit=1`,
    refused: '422',
    run: async (page) => {
      await edited(page)
      await type(page, '<p>refuse me</p>')
      await page.getByRole('status').filter({ hasText: "Couldn't save" }).waitFor()
    },
  },
  'not-opened': {
    path: `${path}&edit=1`,
    refused: 'ERR_',
    run: async (page) => {
      await source(page).waitFor()
      await page.route(/\/v1\/pages\//, (route) => route.abort())
      await page.getByRole('button', { name: 'Done' }).click()
      await page.getByRole('button', { name: 'Edit', exact: true }).click()
      await page.getByText("Couldn't open the page for editing").waitFor()
    },
  },
  phone: { path: `${path}&edit=1`, size: [390, 844], run: edited },
  /** The same, in the pane beside the session that made the page. */
  session: {
    world: 'artifacts',
    path: '/session/cs_pages',
    size: [1440, 900],
    settings: { paneWidth: 700 },
    run: async (page) => {
      await page.getByRole('button', { name: 'Spend dashboard Open' }).last().click()
      await page.getByRole('complementary', { name: 'Session tools' }).getByRole('button', { name: 'Edit', exact: true }).click()
      await source(page).waitFor()
      await page.frameLocator('iframe[title="Spend dashboard"]:not([aria-hidden=true])').getByText('Spend went up').waitFor()
    },
  },
} satisfies Shots
