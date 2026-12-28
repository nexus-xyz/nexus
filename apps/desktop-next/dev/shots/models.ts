import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const chip = (page: Page, name: RegExp) => page.locator('main').getByRole('button', { name })

export default {
  // The key goes to the next model without the picker (dev/shots/picker.ts).
  next: {
    path: '/session/cs_images',
    run: async (page) => {
      await chip(page, /Opus/).waitFor()
      await page.keyboard.press('ControlOrMeta+Shift+M')
      await chip(page, /Sonnet/).waitFor()
    },
  },
  projects: {
    run: async (page) => {
      await chip(page, /^(website|api|docs)$/).last().click()
      await page.getByRole('combobox', { name: 'Search projects' }).fill('web')
      await page.getByRole('option', { name: 'website', exact: true }).waitFor()
      assert.equal(await page.getByRole('option', { name: 'docs', exact: true }).count(), 0)
      await page.keyboard.press('Enter')
      await chip(page, /^website$/).last().waitFor()
      await chip(page, /^(Local|Worktree)$/).click()
      await page.getByText('On this computer. Stops when it sleeps').waitFor()
    },
  },
  branches: {
    path: '/?project=pr_app',
    size: [900, 700],
    run: async (page) => {
      await chip(page, /^(Local|Worktree)$/).click()
      await page.getByText('Changes the files in the project’s own folder').waitFor()
    },
  },
} satisfies Shots
