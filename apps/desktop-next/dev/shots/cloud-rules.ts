import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The organization's machine rules. A change here can lock people out or cost money, so each one that fails must say so
// and leave the old value on the page: the `failed-*` states check that.

const path = '/settings?section=cloud-policy'
const main = (page: Page) => page.locator('main')
const radio = (page: Page, name: string | RegExp) => main(page).getByRole('radio', { name })
const minutes = (page: Page) => main(page).getByLabel('Minutes before a cloud machine sleeps')
const dialog = (page: Page) => page.getByRole('dialog')
const ready = (page: Page) => minutes(page).waitFor()

/** Every write to `url` is refused, as a server that is down or says no does. */
const refuse = (page: Page, url: string) => page.route(url, (route) => (route.request().method() === 'PUT' ? route.fulfill({ status: 500, json: { error: { code: 'internal', message: 'The server could not save it.' } } }) : route.fallback()))

async function failed(page: Page, url: string, change: () => Promise<unknown>) {
  await ready(page)
  await refuse(page, url)
  await change()
  await dialog(page).getByRole('button', { name: 'Save' }).click()
  await dialog(page).getByRole('alert').getByText('The server could not save it.').waitFor()
}
const close = (page: Page) => dialog(page).getByRole('button', { name: 'Cancel' }).click()
/** The radios are drawn by their label. */
const pick = (page: Page, name: string) => main(page).getByText(name, { exact: true }).click()

export default {
  admin: {
    world: 'own-clouds',
    path,
    size: [1280, 1100],
    run: async (page) => {
      await ready(page)
      // It never chose a network rule: Open, and nothing to save.
      assert.equal(await radio(page, /^Open/).isChecked(), true)
      assert.equal(await main(page).getByRole('button', { name: 'Save' }).count(), 0)
    },
  },
  member: {
    world: 'member',
    path,
    run: async (page) => {
      await page.getByText('Only organization admins can change this.').waitFor()
      await ready(page)
      assert.equal(await minutes(page).isDisabled(), true)
      assert.equal(await radio(page, /^Open/).isDisabled(), true)
      assert.ok(await radio(page, /^Open/).evaluate((el) => Number(getComputedStyle(el.nextElementSibling!).opacity) < 1), 'Show that the network rule is locked')
      assert.equal(await minutes(page).evaluate((el) => getComputedStyle(el).opacity), '1', 'The fieldset already dims the input')
      assert.equal(await main(page).getByText('Where machines run').count(), 0)
      assert.equal(await main(page).getByRole('button', { name: 'Save' }).count(), 0)
    },
  },
  phone: { path, size: [390, 1300], run: ready },
  'allow-list': {
    path,
    size: [1280, 1100],
    run: async (page) => {
      await ready(page)
      await pick(page, 'Allow list')
      await main(page).getByLabel('Allowed hosts').fill('registry.example.com\n*.corp.example')
    },
  },
  'failed-placement': {
    path,
    refused: '500',
    run: async (page) => {
      await failed(page, '**/v1/cloud/placement', () => pick(page, 'Nexus Cloud only'))
      await close(page)
      assert.equal(await radio(page, 'Nexus Cloud and your cloud').isChecked(), true)
      assert.equal(await radio(page, 'Nexus Cloud only').isChecked(), false)
    },
  },
  'failed-start': {
    path,
    refused: '500',
    run: async (page) => {
      await failed(page, '**/v1/cloud/placement', async () => {
        await main(page).getByRole('combobox', { name: 'New sessions start on' }).click()
        await page.getByRole('option', { name: 'Acme GCP' }).click()
      })
      await close(page)
      await main(page).getByRole('combobox', { name: 'New sessions start on' }).getByText('Nexus Cloud').waitFor()
    },
  },
  'failed-sleep': {
    path,
    refused: '500',
    run: async (page) => {
      await failed(page, '**/v1/orgs/settings', async () => {
        await minutes(page).fill('30')
        await minutes(page).press('Enter')
      })
      await close(page)
      assert.equal(await minutes(page).inputValue(), '5')
    },
  },
  'failed-network': {
    path,
    size: [1280, 1100],
    refused: '500',
    run: async (page) => {
      await failed(page, '**/v1/orgs/settings', async () => {
        await pick(page, 'Allow list')
        await main(page).getByLabel('Allowed hosts').fill('registry.example.com')
        await main(page).getByRole('button', { name: 'Save' }).click()
      })
      await close(page)
      assert.equal(await radio(page, /^Open/).isChecked(), true)
      await main(page).getByText('Not saved. This is what is in use.').waitFor()
      // What was typed is not lost.
      await main(page).getByRole('button', { name: 'Put back what you typed' }).click()
      assert.equal(await main(page).getByLabel('Allowed hosts').inputValue(), 'registry.example.com')
      await main(page).getByRole('button', { name: 'Cancel' }).click()
      await main(page).getByRole('button', { name: 'Put back what you typed' }).waitFor({ state: 'detached' })
    },
  },
  saved: {
    path,
    size: [1280, 1100],
    run: async (page) => {
      await ready(page)
      await minutes(page).fill('30')
      await minutes(page).press('Enter')
      await dialog(page).getByRole('button', { name: 'Save' }).click()
      await dialog(page).waitFor({ state: 'detached' })
      await main(page).getByRole('button', { name: 'Use default (5)' }).waitFor()
      assert.equal(await minutes(page).inputValue(), '30')
    },
  },
} satisfies Shots
