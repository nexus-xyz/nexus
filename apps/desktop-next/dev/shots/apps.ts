import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The apps that Nexus hosts: the list, one of them, and what is done to it.

const NARROW = { size: [390, 780] as [number, number] }
const at = (path: string, run: (page: Page) => Promise<unknown>, more: object = {}) => ({ world: 'apps', path: `/settings?section=apps${path}`, run, ...more })
const list = async (page: Page) => page.getByRole('button', { name: 'bakery-menu' }).waitFor()
const docs = async (page: Page) => page.getByText('$3.18 of $10.00').waitFor()
const cap = (page: Page) => page.getByRole('textbox', { name: 'Monthly cap in dollars' })

export default {
  list: at('', list),
  'list-narrow': at('', list, NARROW),
  one: at('&row=app_docs', docs),
  'one-narrow': at('&row=app_docs', docs, NARROW),
  // A paused app starts again with a higher cap.
  paused: at('&row=app_shop', async (page) => page.getByText('Hosting is paused. Raise the monthly cap').waitFor()),
  raised: at('&row=app_shop', async (page) => {
    await cap(page).fill('25')
    await page.getByRole('button', { name: 'Save' }).click()
    await page.getByText('$10.02 of $25.00').waitFor()
    await page.getByText('Hosting is paused').waitFor({ state: 'detached' })
  }),
  pausing: at('&row=app_blog', async (page) => page.getByRole('button', { name: 'Open billing' }).waitFor()),
  move: at('&row=app_docs', async (page) => {
    await page.getByRole('button', { name: 'Move' }).click()
    await page.getByRole('button', { name: 'Get the link' }).click()
    await page.getByRole('button', { name: 'Open Vercel' }).waitFor()
  }),
  deleted: at('&row=app_docs', async (page) => {
    await page.getByRole('button', { name: 'Delete' }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Delete' }).click()
    await list(page)
    await page.getByRole('button', { name: 'docs', exact: true }).waitFor({ state: 'detached' })
  }),
  deploy: at('&row=app_docs', async (page) => {
    await page.getByRole('button', { name: 'Deploy a new version' }).click()
    await page.getByText('nexus apps deploy --name docs').first().waitFor()
  }),
  // Never deployed: there is nothing to move.
  undeployed: at('&row=app_new', async (page) => {
    await page.getByText('Not deployed').waitFor()
    if (await page.getByRole('button', { name: 'Move' }).count()) throw new Error('An app without a deployment can be moved')
  }),
  none: at('', async (page) => page.getByText('No apps yet').waitFor(), { world: 'apps-none' }),
  // A member's refusal is said in words they can act on, and what they typed stays.
  member: at('&row=app_docs', async (page) => {
    await cap(page).fill('50')
    await page.getByRole('button', { name: 'Save' }).click()
    await page.getByText('Ask an owner or admin').waitFor()
    if ((await cap(page).inputValue()) !== '50') throw new Error('The typed cap is gone')
  }, { world: 'apps-member', refused: '403' }),
} satisfies Shots
