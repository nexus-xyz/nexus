import type { Page } from 'playwright-core'
import type { Shots } from './shots'

/** A photo of ours is drawn: the circle holds a picture, not initials. */
const drawn = (page: Page, within: string) => page.locator(`${within} img[src^="data:image/"]`).first().waitFor()

export default {
  account: { path: '/settings?section=account', run: (page) => drawn(page, 'main') },
  'account-phone': { path: '/settings?section=account', size: [390, 844], run: (page) => drawn(page, 'main') },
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
