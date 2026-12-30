import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const cloud = {
  path: '/session/cs_deploy',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Cloud', exact: true }).hover()
    assert.equal(await page.getByRole('tooltip').innerText(), 'Cloud. Preview, share and watch')
  },
}
const branch = {
  world: 'merge',
  path: '/session/cs_ready',
  run: async (page: Page) => {
    const button = page.getByRole('button', { name: 'Branch nexus/steep-timer', exact: true })
    await button.hover()
    const tip = await page.getByRole('tooltip').innerText()
    assert.equal(await button.getAttribute('title'), null)
    assert.ok(tip.includes('nexus/steep-timer'))
  },
}
const size: [number, number] = [390, 844]
export default {
  branch,
  'branch-phone': { ...branch, size },
  cloud,
  'cloud-phone': { ...cloud, size },
} satisfies Shots
