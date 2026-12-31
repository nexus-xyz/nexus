import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/settings?section=skill-requests&row=request:spr_1'
const review = (keys: boolean) => ({
  path,
  run: async (page: Page) => {
    const button = (name: string) => page.getByRole('button', { name, exact: true })
    const press = (name: string) => keys ? button(name).press('Enter') : button(name).click()
    await press('Approve…')
    await page.getByRole('form', { name: 'Approve exactly this version?' }).waitFor()
    assert.ok(await button('Approve version').isVisible(), 'Name the decision')
    await page.getByText(/^Ana Lima, /).waitFor()
    await page.waitForTimeout(700)
    await press('Approve version')
    await page.getByText('Approved', { exact: true }).waitFor()
    assert.equal(await page.getByText(/before you approve/).count(), 0)
    await press('Withdraw…')
    await button('Withdraw version').waitFor()
    await press('Cancel')
    await press('Withdraw all versions…')
    await button('Withdraw all versions').waitFor()
  },
})

const spacing = (keys: boolean) => ({
  path,
  run: async (page: Page) => {
    const reject = page.getByRole('button', { name: 'Reject…', exact: true })
    if (keys) await reject.press('Enter')
    else await reject.click()
    await page.getByRole('textbox', { name: 'Reason' }).waitFor()
    for (const words of [/Read this carefully before you approve/, /Give a reason, so the author knows/]) {
      const spacing = await page.getByText(words).evaluate((text) => {
        const note = text.parentElement!
        const gap = note.nextElementSibling!.getBoundingClientRect().top - note.getBoundingClientRect().bottom
        return { gap, expected: parseFloat(getComputedStyle(note.parentElement!).rowGap) }
      })
      assert.equal(spacing.gap, spacing.expected, 'Use the same gap after each note')
    }
  },
})

export default {
  spacing: spacing(false),
  'spacing-keys': spacing(true),
  review: review(false),
  'review-keys': review(true),
  withdraw: {
    path,
    run: async (page) => {
      await page.getByRole('button', { name: 'Withdraw…', exact: true }).click()
      assert.ok(await page.getByRole('form', { name: 'Withdraw this request?', exact: true }).isVisible())
      await page.getByRole('button', { name: 'Withdraw request' }).waitFor()
    },
  },
} satisfies Shots
