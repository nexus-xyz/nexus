import { fileURLToPath } from 'node:url'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const portrait = fileURLToPath(new URL('../fake/faces/new.jpg', import.meta.url))
/** A photo of ours is drawn: the circle holds a picture, not initials. */
const drawn = (page: Page, within: string) => page.locator(`${within} img[src^="data:image/"]`).first().waitFor()

const choose = async (page: Page) => {
  await page.getByRole('button', { name: 'Change photo' }).press('Enter')
  const dialog = page.getByRole('dialog', { name: 'Profile photo' })
  await drawn(page, '[role=dialog]')
  // Enter must open the file picker, not remove the current photo.
  await dialog.getByRole('button', { name: 'Choose photo' }).and(page.locator(':focus')).waitFor()
  return dialog
}

export default {
  account: { path: '/settings?section=account', run: (page) => drawn(page, 'main') },
  'account-phone': { path: '/settings?section=account', size: [390, 844], run: (page) => drawn(page, 'main') },
  dialog: { path: '/settings?section=account', run: async (page) => void (await choose(page)) },
  'dialog-phone': { path: '/settings?section=account', size: [390, 844], run: async (page) => void (await choose(page)) },
  chosen: {
    path: '/settings?section=account',
    run: async (page) => {
      const dialog = await choose(page)
      await dialog.getByLabel('Photo file').setInputFiles(portrait)
      await dialog.getByRole('button', { name: 'Save', exact: true }).waitFor()
    },
  },
  refused: {
    path: '/settings?section=account',
    run: async (page) => {
      const dialog = await choose(page)
      await dialog.getByLabel('Photo file').setInputFiles({ name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('no') })
      await dialog.getByRole('alert').waitFor()
    },
  },
  // These two change the photo, so each has a day of its own.
  // Saved: the new one shows at once, here and in the sidebar.
  saved: {
    world: 'default@photo-saved',
    path: '/settings?section=account',
    run: async (page) => {
      const dialog = await choose(page)
      const before = await dialog.locator('img').first().getAttribute('src')
      await dialog.getByLabel('Photo file').setInputFiles(portrait)
      await dialog.getByRole('button', { name: 'Save', exact: true }).click()
      await dialog.waitFor({ state: 'detached' })
      await page.waitForFunction((old) => [...document.querySelectorAll('img')].some((img) => img.src.startsWith('data:image/') && img.src !== old), before)
    },
  },
  removed: {
    world: 'default@photo-removed',
    path: '/settings?section=account',
    run: async (page) => {
      const dialog = await choose(page)
      await dialog.getByRole('button', { name: 'Remove photo' }).click()
      await dialog.waitFor({ state: 'detached' })
    },
  },
  sidebar: { run: (page) => drawn(page, 'body') },
  channel: {
    world: 'channels',
    path: '/channel/releases',
    run: async (page) => {
      await drawn(page, '[role=log]')
    },
  },
  person: {
    world: 'channels',
    path: '/channel/releases',
    run: async (page) => {
      await page.getByRole('button', { name: /^About Ana/ }).first().click()
      await page.getByRole('button', { name: 'Message', exact: true }).waitFor()
    },
  },
  members: { path: '/settings?section=members', run: (page) => drawn(page, 'main') },
  'phone-channel': { world: 'channels', path: '/channel/releases', size: [390, 844], run: (page) => drawn(page, '[role=log]') },
} satisfies Shots
