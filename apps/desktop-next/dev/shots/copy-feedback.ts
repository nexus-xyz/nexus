import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const session = {
  world: 'merge',
  path: '/session/cs_ready',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Show the side pane' }).click()
    await page.getByRole('tab', { name: 'Agents' }).click()
    await page.getByRole('button', { name: 'About this session' }).click()
    await page.evaluate(() => {
      navigator.clipboard.writeText = async (text) => void (document.body.dataset.copied = text)
    })
    await page.getByRole('button', { name: 'Copy branch', exact: true }).click()
    assert.ok(await page.locator('body').getAttribute('data-copied'))
    await page.getByText('Copied the branch').waitFor()
    await page.evaluate(() => {
      navigator.clipboard.writeText = async () => { throw new Error('Clipboard not available') }
    })
    await page.getByRole('button', { name: 'Copy branch', exact: true }).click()
    await page.getByText("Couldn't copy the branch").waitFor()
  },
}

const link = {
  path: '/settings?section=referrals',
  run: async (page: Page) => {
    await page.evaluate(() => {
      navigator.clipboard.writeText = async () => {}
    })
    const copy = page.getByRole('button', { name: 'Copy link', exact: true })
    const width = (await copy.boundingBox())!.width
    await copy.click()
    const copied = page.getByRole('button', { name: 'Copied', exact: true })
    assert.equal((await copied.boundingBox())!.width, width)
    await copy.waitFor()
  },
}

const size: [number, number] = [390, 844]
export default {
  session,
  'session-phone': { ...session, size },
  link,
  'link-phone': { ...link, size },
} satisfies Shots
