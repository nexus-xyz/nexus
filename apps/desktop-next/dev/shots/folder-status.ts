import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import trust from './trust'
import type { Shots } from './shots'

const bar = {
  path: '/session/cs_login',
  run: async (page: Page) => {
    const status = page.getByText('Project settings are off', { exact: true })
    await status.waitFor()
    assert.ok(await status.evaluate((node) => node.scrollWidth <= node.clientWidth), 'the whole status fits')
  },
}

function keep(key: boolean) {
  return async (page: Page) => {
    const review = page.getByRole('button', { name: 'Trust this folder?' })
    if (key) await review.press('Enter')
    else await review.click()
    const question = page.getByRole('group', { name: "Trust this project's Claude settings?" })
    await question.waitFor()
    assert.match(await question.innerText(), /choose Trust project/)
    const off = question.getByRole('button', { name: 'Keep off' })
    if (key) await off.press('Enter')
    else await off.click()
    await page.getByText(/^Project settings stay off.*Trust project/).waitFor()
    await review.waitFor({ state: 'detached' })
  }
}

export default {
  bar,
  narrow: { ...bar, size: [390, 844] },
  question: { ...trust.question, run: keep(false) },
  keyboard: { ...trust.question, size: [390, 844], run: keep(true) },
} satisfies Shots
