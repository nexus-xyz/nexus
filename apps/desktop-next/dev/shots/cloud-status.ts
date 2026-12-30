import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import plans from './plans'
import cloud from './cloud'
import type { Shots } from './shots'

function waiting(shot: Shots[string]) {
  return {
    ...shot,
    run: async (page: Page) => {
      await shot.run!(page)
      assert.equal(await page.getByRole('button', { name: 'Wake', exact: true }).count(), 0)
      assert.equal(await page.getByText(/send a message to wake it/).count(), 0)
    },
  }
}

function answer(key: boolean) {
  return async (page: Page) => {
    const allow = page.getByRole('button', { name: /^Allow( Ctrl| ⌘|$)/ })
    await allow.waitFor()
    await page.waitForTimeout(700)
    assert.ok(await page.getByText('Asleep · your answer wakes it').isVisible())
    if (key) await allow.press('Enter')
    else await allow.click()
    await allow.waitFor({ state: 'detached' })
  }
}

export default {
  owner: waiting(plans.personOnly),
  browser: waiting(plans.personOnlySigningIn),
  device: waiting(plans.allowSession),
  click: { ...cloud['answer-asleep'], run: answer(false) },
  enter: { ...cloud['answer-asleep'], run: answer(true) },
  detail: {
    ...cloud['slept-while'],
    size: [390, 844],
    run: async (page) => {
      await cloud['slept-while'].run(page)
      const message = page.getByText('Fell asleep while npm run test:all ran')
      const wake = page.getByRole('button', { name: 'Wake', exact: true })
      const box = (await message.boundingBox())!
      assert.ok((await wake.boundingBox())!.y >= box.y + box.height, 'leave the whole line for the message')
    },
  },
} satisfies Shots
