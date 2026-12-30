import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import approvals from './approvals'
import type { Shots } from './shots'

const plan = approvals.plan
const card = (page: Page) => page.getByRole('group', { name: /has a plan/ })

function start(key: boolean) {
  return async (page: Page) => {
    await plan.run(page)
    const button = card(page).getByRole('button', { name: key ? /^Start, ask first/ : /^Start, edit files/ })
    await page.waitForTimeout(700)
    assert.ok(await button.isVisible(), 'say what starts the plan')
    if (key) await button.press('Enter')
    else await button.click()
    await card(page).waitFor({ state: 'detached' })
  }
}

export default {
  click: { ...plan, run: start(false) },
  enter: { ...plan, run: start(true) },
  small: {
    ...plan,
    size: [390, 640],
    run: async (page) => {
      await plan.run(page)
      const keep = (await card(page).getByRole('button', { name: 'No, keep planning' }).boundingBox())!
      const other = (await card(page)
        .getByRole('button', { name: /Implement in a new session/ })
        .boundingBox())!
      assert.ok(keep.height >= 28 && other.height >= 28 && keep.y + keep.height < other.y, 'leave room between the choices')
    },
  },
} satisfies Shots
