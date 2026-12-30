import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Remote control on this computer (features/remote-control). One switch turns it on. The fake's `?remote=` picks the state (services/platform/remoteSample.ts).

const path = '/settings?section=remote-control'
const dialog = (page: Page) => page.getByRole('dialog')
const main = (page: Page) => page.locator('main')

export default {
  // The app never offers it by itself: the switch is here, with what turning it on means.
  off: {
    path,
    run: async (page) => {
      await main(page).getByText('Nexus servers keep your sessions while it is on', { exact: false }).waitFor()
      await page.waitForTimeout(1_000)
      assert.equal(await dialog(page).count(), 0)
    },
  },
  // One press, and a phone that signs in to the same account can reach this computer.
  'turned-on': {
    path,
    run: async (page) => {
      await main(page).getByRole('switch', { name: 'Remote control' }).click()
      await main(page).getByText('On your phone, open Nexus and sign in with the same account.', { exact: false }).waitFor()
      assert.equal(await main(page).getByRole('switch', { name: 'Remote control' }).isChecked(), true)
    },
  },
  // The person tried it from their phone while it is off here.
  phone: {
    search: '&remote=phone',
    run: async (page) => {
      await dialog(page).getByText('iPhone wants to use this computer').waitFor()
      await dialog(page).getByRole('button', { name: 'Turn on Remote control' }).waitFor()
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
  // On since before servers kept sessions: one press here, and no dialog.
  older: {
    path,
    search: '&remote=older',
    run: async (page) => {
      const finish = main(page).getByRole('button', { name: 'Finish turning on' })
      await finish.waitFor()
      assert.equal(await dialog(page).count(), 0)
      await page.waitForTimeout(300)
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
  // Its own row in the settings' list, after This computer (a row the desktop app alone shows) and before Cloud
  // machines.
  row: {
    path,
    run: async (page) => {
      const nav = page.getByRole('navigation', { name: 'Settings' })
      await nav.getByText('Remote control', { exact: true }).waitFor()
      const rows = await nav.innerText()
      const at = rows.indexOf('Remote control')
      assert.ok(rows.indexOf('Schedules') < at && at < rows.indexOf('Cloud machines'), 'between Schedules and Cloud machines')
    },
  },
  // Under approvals, nothing reaches this computer until the person confirms its approver's code. The line says so,
  // not "Nexus can't be reached", with the code and the press right below it.
  approver: {
    path,
    search: '&remote=approver',
    run: async (page) => {
      await main(page).getByText("Can't be reached: confirm this computer's approver by its code").waitFor()
      await main(page).getByText('K7QH 2MZP 4XWD JRTA').waitFor()
      await main(page).getByRole('button', { name: 'Confirm', exact: true }).waitFor()
    },
  },
  'approver-confirmed': {
    path,
    search: '&remote=approver',
    run: async (page) => {
      await main(page).getByRole('button', { name: 'Confirm', exact: true }).click()
      await main(page).getByText('Ready · 1 phone connected').waitFor()
      assert.equal(await main(page).getByText('K7QH 2MZP 4XWD JRTA').count(), 0)
    },
  },
  // Gateway offers to vouch for the person's devices: it takes their yes here.
  'gateway-offer': {
    path,
    search: '&remote=gateway',
    run: async (page) => {
      await main(page).getByRole('button', { name: 'Trust signed-in devices' }).waitFor()
    },
  },
  // A new phone waits: the person types the code it shows.
  'approve-device': {
    path,
    search: '&remote=on',
    run: async (page) => {
      await main(page).getByLabel('Code of the new device').fill('b3vn 6yqk tde2 hwla')
      await main(page).getByRole('button', { name: 'Approve', exact: true }).click()
      await main(page).getByText('Pixel is approved.').waitFor()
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
