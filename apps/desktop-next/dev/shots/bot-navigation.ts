import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import bots from './bots'
import type { Shots } from './shots'

const tabs = {
  ...bots.overview,
  run: async (page: Page) => {
    await bots.overview.run(page)
    const more = page.getByRole('button', { name: 'More for Triage' }).last()
    const box = await more.boundingBox()
    assert.ok(box && box.x + box.width <= page.viewportSize()!.width, 'The bot menu is outside the window')
    for (const name of ['Chat', 'Overview', 'History']) {
      const tab = page.getByRole('tab', { name, exact: true })
      assert.equal(await tab.count(), 1, `Expected one visible ${name} tab`)
      await tab.click({ trial: true })
    }
  },
}

function cancel(shot: typeof bots['new-bot']) {
  return {
    ...shot,
    run: async (page: Page) => {
      await shot.run(page)
      const dialog = page.getByRole('dialog', { name: 'New bot' })
      await dialog.getByRole('button', { name: 'Cancel' }).click({ trial: true })
      await dialog.getByRole('button', { name: 'Create bot' }).click({ trial: true })
    },
  }
}

export default {
  tabs,
  'tabs-phone': { ...tabs, size: [390, 844] },
  'tabs-middle': { ...tabs, size: [570, 844] },
  cancel: cancel(bots['new-bot']),
  'cancel-phone': cancel(bots['new-bot-phone']),
  dismiss: {
    ...bots['new-bot'],
    run: async (page) => {
      await bots['new-bot'].run(page)
      const dialog = page.getByRole('dialog', { name: 'New bot' })
      await dialog.getByRole('button', { name: 'Cancel' }).click()
      await dialog.waitFor({ state: 'hidden' })
    },
  },
} satisfies Shots
