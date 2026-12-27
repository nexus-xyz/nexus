import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Nexus's name and voice, where it runs and which calls it joins. The `failed-*` states: the page says that a change
// was not saved, keeps what the server has, and what was typed stays.

const main = (page: Page) => page.locator('main')
const name = (page: Page) => main(page).getByLabel('Name of Nexus')
const refuse = (page: Page, url: string) => page.route(url, (route) => (['PUT', 'POST'].includes(route.request().method()) ? route.fulfill({ status: 500, json: { error: { code: 'internal', message: 'The server could not save it.' } } }) : route.fallback()))

// The fake's shell asks for things this world does not keep, which the console tells of.
const one = { world: 'nexus', refused: 'the server responded with a status of' }

export default {
  personality: { ...one, path: '/settings?section=personality', size: [1280, 1100], run: (page) => name(page).waitFor() },
  'personality-phone': { ...one, path: '/settings?section=personality', size: [390, 1300], run: (page) => name(page).waitFor() },
  'personality-saved': {
    ...one,
    path: '/settings?section=personality',
    size: [1280, 1100],
    run: async (page) => {
      await name(page).fill('Juno')
      await main(page).getByText('Lively', { exact: true }).click()
      await main(page).getByRole('switch', { name: 'Emoji' }).click()
      await main(page).getByRole('button', { name: 'Save' }).click()
      await main(page).getByText('Saved', { exact: true }).waitFor()
      await page.reload()
      await name(page).waitFor()
      assert.equal(await name(page).inputValue(), 'Juno')
      assert.equal(await main(page).getByRole('radio', { name: /^Lively/ }).isChecked(), true)
      assert.equal(await main(page).getByRole('switch', { name: 'Emoji' }).isChecked(), true)
    },
  },
  'failed-personality': {
    ...one,
    path: '/settings?section=personality',
    size: [1280, 1100],
    run: async (page) => {
      await name(page).waitFor()
      await refuse(page, '**/v1/agents/profiles**')
      await name(page).fill('Juno')
      await main(page).getByRole('button', { name: 'Save' }).click()
      await main(page).getByText('Not saved. The server could not save it.').waitFor()
      assert.equal(await name(page).inputValue(), 'Juno')
    },
  },
  where: { ...one, path: '/settings?section=assistant', size: [1280, 1100], run: (page) => main(page).getByRole('combobox', { name: 'Join my meetings' }).waitFor() },
  'where-phone': { ...one, path: '/settings?section=assistant', size: [390, 1300], run: (page) => main(page).getByRole('combobox', { name: 'Join my meetings' }).waitFor() },
  'failed-runs-on': {
    ...one,
    path: '/settings?section=assistant',
    size: [1280, 1100],
    run: async (page) => {
      await main(page).getByRole('radio', { name: /^Nexus Cloud/ }).waitFor()
      await refuse(page, '**/agent/runs-on')
      await main(page).getByText('This computer', { exact: true }).click()
      await main(page).getByText(/^Not saved\./).waitFor()
      assert.equal(await main(page).getByRole('radio', { name: /^Nexus Cloud/ }).isChecked(), true)
    },
  },
} satisfies Shots
