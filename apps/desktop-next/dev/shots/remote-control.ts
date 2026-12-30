import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Remote control on this computer (features/remote-control). One switch turns it on. The fake's `?remote=` picks the state (services/platform/remoteSample.ts).

const path = '/settings?section=remote-control'
const dialog = (page: Page) => page.getByRole('dialog')
const main = (page: Page) => page.locator('main')

function devices(keys: boolean, asks: boolean, progress = false) {
  return {
    path,
    search: asks ? '&remote=requests' : '&remote=on',
    run: async (page: Page) => {
      const button = (name: string) => main(page).getByRole('button', { name, exact: true }).first()
      const press = (name: string) => keys ? button(name).press('Enter') : button(name).click()
      // Hold the clock used by the button through the first press, also on a busy runner.
      if (!progress) await page.evaluate("(() => { const at = performance.now(); Object.defineProperty(performance, 'now', { configurable: true, value: () => at }) })()")
      if (asks) {
        for (const name of ['Tablet', 'Laptop']) {
          await dialog(page).getByText(new RegExp('Allow ' + name)).waitFor()
          await dialog(page).getByRole('button', { name: 'Later' }).click()
        }
        await dialog(page).waitFor({ state: 'hidden' })
        await press("Don't allow")
        if (progress) {
          assert.equal(await button("Don't allow").locator('svg').count(), 1)
          assert.equal(await button('Allow').locator('svg').count(), 0)
          return
        }
        await page.waitForFunction(() => !document.querySelector('main')?.textContent?.includes('Tablet'))
      } else {
        await press('Remove')
      }
      if (keys) await press('Allow')
      else {
        const at = await button('Allow').boundingBox()
        assert.ok(at)
        await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2)
      }
      await page.evaluate(() => Reflect.deleteProperty(performance, 'now'))
      await page.waitForTimeout(700)
      assert.ok(await button('Allow').isVisible(), 'The new position needs a fresh press')
      await press('Allow')
      await button('Allow').waitFor({ state: 'detached' })
    },
  }
}

const waitForRetry = async (page: Page) => {
  await main(page).getByRole('button', { name: 'Try again', exact: true }).waitFor({ timeout: 5000 })
}

export default {
  'without-account': {
    world: 'no-account',
    search: '&none',
    alone: true,
    path,
    run: async (page) => {
      await main(page).getByText('Sign in to use Remote control').waitFor({ timeout: 5000 })
    },
  },
  unavailable: { path, search: '&remote=unavailable', run: waitForRetry },
  recover: {
    path,
    search: '&remote=retry',
    run: async (page) => {
      await waitForRetry(page)
      await main(page).getByRole('button', { name: 'Try again', exact: true }).click()
      await main(page).getByRole('switch', { name: 'Remote control' }).waitFor()
    },
  },
  refresh: {
    path,
    search: '&remote=refresh',
    run: async (page) => {
      const input = main(page).getByLabel('Code of the new device')
      await input.fill('b3vn')
      await page.evaluate(() => window.dispatchEvent(new Event('focus')))
      await waitForRetry(page)
      assert.equal(await input.inputValue(), 'b3vn')
      assert.ok(await main(page).getByRole('button', { name: 'Approve', exact: true }).isDisabled())
    },
  },
  requests: devices(false, true),
  'requests-keys': devices(true, true),
  decline: devices(false, true, true),
  controller: devices(false, false),
  'controller-keys': devices(true, false),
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
      assert.equal(await dialog(page).getByText(/Settings › Remote control/).count(), 1)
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
      assert.equal(await main(page).getByText(/This computer shows up there/).count(), 0)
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
      await main(page).getByText("Can't be reached: confirm the code below").waitFor()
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
