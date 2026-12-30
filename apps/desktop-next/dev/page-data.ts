import type { Page } from 'playwright-core'
import type { Stage } from './faults'

// The live data of a page (`npm run faults page data`): it comes with the owner's yes, for every open copy.

const path = '/library?tab=yours&open=page%3Apag_pulse'
const inside = (page: Page) => page.frameLocator('iframe:not([aria-hidden=true])')
const query = (page: Page, name: string) => page.getByRole('dialog', { name: 'Data' }).getByRole('region', { name })

export function pageDataTests({ go }: { go(page: Page, path: string): Promise<void> }): Record<string, (stage: Stage) => Promise<void>> {
  const review = async (page: Page) => page.getByRole('alertdialog').getByRole('button', { name: 'Review' }).click()
  return {
    async 'page data: the owner approves a query, and every open copy gets its rows'({ open }) {
      const [one, two] = [await open(), await open()]
      for (const page of [one, two]) {
        await go(page, path)
        await inside(page).getByText('No rows yet').waitFor()
      }
      await review(one)
      await query(one, 'signups').getByRole('button', { name: 'Approve' }).click()
      await query(one, 'signups').getByText('The first 5 of 6 rows').waitFor()
      for (const page of [one, two]) {
        await inside(page).getByText('6 weeks').waitFor()
        await page.getByRole('alertdialog').waitFor({ state: 'detached' })
      }
    },
    async 'page data: SQL that Nexus refuses stays in its field, and a removed query is gone'({ open }) {
      const page = await open()
      await go(page, path)
      await review(page)
      const signups = query(page, 'signups')
      await signups.getByRole('button', { name: 'Edit' }).click()
      await signups.getByLabel('SQL of signups').fill('delete from people')
      await signups.getByRole('button', { name: 'Save and approve' }).click()
      await signups.getByText('A query may only read. Start it with SELECT or WITH.').waitFor()
      if ((await signups.getByLabel('SQL of signups').inputValue()) !== 'delete from people') throw new Error('What they typed is gone.')
      await signups.getByRole('button', { name: 'Cancel' }).click()
      await signups.getByRole('button', { name: 'Remove…' }).click()
      await signups.getByRole('button', { name: 'Remove query' }).click()
      await signups.waitFor({ state: 'detached' })
      await query(page, 'teams').waitFor()
    },
  }
}
