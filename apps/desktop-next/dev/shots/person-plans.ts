import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

/** Opens the person menu from the foot of the rail. */
const open = async (page: Page) => {
  const sidebar = page.getByRole('button', { name: 'Show sidebar' })
  const person = page.getByRole('button', { name: /Sam/ })
  await sidebar.or(person).first().waitFor()
  if (await sidebar.isVisible()) await sidebar.click()
  await person.click()
  await page.getByText('Plans', { exact: true }).waitFor()
}

export default {
  // Each account with the limit that ends first; one is near it, so the button has a dot.
  menu: { world: 'accounts-limits', path: '/', run: open },
  // Pointed at, a row shows every limit and when it resets.
  pointed: {
    world: 'accounts-limits',
    path: '/',
    run: async (page) => {
      await open(page)
      const row = page.getByRole('menuitem').filter({ has: page.getByRole('meter') }).first()
      // At rest only the limit that ends first is there: the folded bars are hidden from the accessibility tree too.
      assert.equal(await row.getByRole('meter').count(), 1)
      await row.hover()
      // The bars fold out: the picture is of where they end.
      await row.evaluate((el) => Promise.all(el.getAnimations({ subtree: true }).flatMap((one) => (one instanceof CSSTransition ? [one.finished] : []))))
      assert.ok((await row.getByRole('meter').count()) > 1)
    },
  },
} satisfies Shots
