import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import approvals from './approvals'
import inbox from './inbox'
import { instead } from './often'
import services from './services'
import type { Shots } from './shots'

function retry(key: boolean) {
  return async (page: Page) => {
    await instead(page, 'answerSessionPrompt', 'The store is busy.')
    await approvals.several.run(page)
    const list = page.getByRole('group', { name: '2 commands need permission' })
    const line = list.getByRole('button', { expanded: false }).first()
    const command = await line.innerText()
    const deny = list.getByRole('button', { name: 'Deny', exact: true }).first()
    await deny.waitFor()
    await page.waitForTimeout(700)
    if (key) await deny.press('Enter')
    else await deny.click()
    await list
      .getByText(/The store is busy/)
      .first()
      .waitFor()
    assert.equal(await line.innerText(), command)
    assert.match(await list.getByRole('alert').innerText(), /The store is busy/)
  }
}

function place(key: boolean) {
  return async (page: Page) => {
    await inbox.you.run(page)
    const card = page.getByRole('main').getByRole('listitem').filter({ hasText: 'npm install' })
    const allow = card.getByRole('button', { name: /^Allow/ }).first()
    await allow.waitFor()
    await allow.scrollIntoViewIfNeeded()
    assert.ok(await card.getByText('On this computer').isVisible())
    await page.waitForTimeout(700)
    if (key) await allow.press('Enter')
    else await allow.click()
    await card.waitFor({ state: 'detached' })
  }
}

export default {
  click: { ...approvals.several, run: retry(false) },
  enter: { ...approvals.several, run: retry(true) },
  place: { ...inbox.you, run: place(false) },
  keyboard: { ...inbox.you, size: [390, 844], run: place(true) },
  list: {
    ...services.permissions,
    run: async (page) => {
      await services.permissions.run(page)
      const heading = page.getByRole('heading', { name: /5 requests need permission/ })
      await heading.waitFor()
      const top = (await heading.boundingBox())!.y
      const last = page
        .getByRole('group', { name: /5 requests need permission/ })
        .getByRole('button', { expanded: false })
        .last()
      await last.scrollIntoViewIfNeeded()
      assert.equal((await heading.boundingBox())!.y, top)
    },
  },
} satisfies Shots
