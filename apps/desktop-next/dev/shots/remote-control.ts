import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Remote control on this computer (features/remote-control). After a sign-in the window asks once whether to turn it on;
// a yes is all the person does here. The fake's `?remote=` picks the state (services/platform/remoteSample.ts).

const path = '/settings?section=remote-control'
const dialog = (page: Page) => page.getByRole('dialog')
const main = (page: Page) => page.locator('main')

export default {
  // The question after a sign-in, over whatever the window shows.
  ask: {
    search: '&remote=ask',
    run: async (page) => {
      await dialog(page).getByText('Enable Remote control on this computer?').waitFor()
      await dialog(page).getByRole('button', { name: 'Enable', exact: true }).waitFor()
    },
  },
  // One yes, and a phone that signs in to the same account can reach this computer.
  'turned-on': {
    path,
    search: '&remote=ask',
    run: async (page) => {
      const yes = dialog(page).getByRole('button', { name: 'Enable', exact: true })
      await yes.waitFor()
      // A button that allows something waits for the pointer to rest on it (ui/aim.ts).
      await yes.hover()
      await page.waitForTimeout(600)
      await yes.click()
      await dialog(page).waitFor({ state: 'detached' })
      await main(page).getByText('On your phone, open Nexus and sign in with the same account.', { exact: false }).waitFor()
      assert.equal(await main(page).getByRole('switch', { name: 'Remote control' }).isChecked(), true)
    },
  },
  on: {
    path,
    search: '&remote=on',
    run: async (page) => {
      await main(page).getByText('iPhone').waitFor()
      assert.equal(await dialog(page).count(), 0)
    },
  },
  // A session this computer ran a phone's command in: its bar says so for ten minutes.
  'controlled-from': {
    path: '/session/cs_images',
    search: '&remote=on',
    run: async (page) => {
      await page.getByText('Controlled from iPhone · 2 min ago').waitFor()
    },
  },
  pending: {
    path,
    search: '&remote=pending',
    run: async (page) => {
      await main(page).getByText('Waiting for approval').waitFor()
      await main(page).getByText(/S632.?4WBK/).waitFor()
    },
  },
} satisfies Shots
