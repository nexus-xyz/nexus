import type { Page } from 'playwright-core'
import { type Shots, shownKey } from './shots'

const inPanel = (page: Page) => page.goto(`${new URL(page.url()).origin}/?surface=panel&world=conversation`)

/** Ask Nexus offers the session the app's window shows. The id the app's window leaves is put back here: the runner
 * clears storage at each load. */
export default {
  head: {
    world: 'conversation',
    size: [480, 600],
    run: async (page) => {
      await inPanel(page)
      await page.getByRole('button', { name: /^Organization:/ }).waitFor()
      await page.getByRole('button', { name: 'More' }).click()
      await page.getByRole('menuitem', { name: /Settings/ }).waitFor()
    },
  },
  switcher: {
    world: 'conversation',
    size: [480, 600],
    run: async (page) => {
      await inPanel(page)
      await page.getByRole('button', { name: /^Organization:/ }).click()
      await page.getByRole('menuitemcheckbox').first().waitFor()
    },
  },
  'move-here': {
    world: 'conversation',
    size: [480, 600],
    path: '/session/cs_talk',
    run: async (page) => {
      const key = await shownKey(page, 'cs_talk')
      await page.goto(`${new URL(page.url()).origin}/?surface=panel&world=conversation`)
      await page.locator('textarea').waitFor()
      const move = page.getByRole('button', { name: 'Move here' })
      if (await move.count()) throw new Error('Move here with no session in the app window')
      await page.evaluate((key) => {
        localStorage.setItem(key, '"cs_talk"')
        window.dispatchEvent(new StorageEvent('storage', { key }))
      }, key)
      await move.waitFor()
      await page.screenshot({ path: 'out/shots/panel/move-here-offered.png' })
      await move.click()
      await page.getByRole('log').waitFor()
      if (await move.count()) throw new Error('Move here stays after the move')
    },
  },
} satisfies Shots
