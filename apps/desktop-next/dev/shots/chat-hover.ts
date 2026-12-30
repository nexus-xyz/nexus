import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import bots from './bots'
import pdf from './pdf'
import type { Shots } from './shots'

const latest = {
  ...bots.chat,
  size: [1280, 480] as [number, number],
  run: async (page: Page) => {
    const newest = page.getByText('I am reading their threads.')
    await newest.waitFor()
    await newest.evaluate((el) => el.closest('.scroll-y')!.scrollTo(0, 0))
    const jump = page.getByRole('button', { name: 'Go to the end' })
    await jump.hover()
    assert.ok(await jump.evaluate((el) => getComputedStyle(el.parentElement!).backgroundColor !== 'rgba(0, 0, 0, 0)'))
  },
}
const child = {
  path: '/session/cs_talk',
  world: 'conversation',
  run: async (page: Page) => {
    const row = page.getByRole('list', { name: 'Subsessions' }).getByRole('button').first()
    await row.hover()
    await row.evaluate((el) => Promise.all(el.getAnimations().map((a) => a.finished)))
    assert.match(await row.evaluate((el) => getComputedStyle(el).backgroundColor), /^rgb\(/)
  },
}
const flag = {
  ...pdf.notesAgain,
  run: async (page: Page) => {
    await pdf.notesAgain.run(page)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Note on page 2' }).hover()
    const number = page.getByText('Page 2', { exact: true }).last()
    await number.waitFor()
    assert.equal(await number.evaluate((el) => getComputedStyle(el.closest('.floats')!).paddingLeft), '0px')
  },
}
const size: [number, number] = [390, 700]
export default {
  latest,
  'latest-phone': { ...latest, size },
  child,
  'child-phone': { ...child, size },
  flag,
  'flag-phone': { ...flag, size },
} satisfies Shots
