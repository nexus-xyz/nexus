import assert from 'node:assert/strict'
import type { Shots } from './shots'
import pages from './pages'

const setup = pages['catalog-setup-servers']

export default {
  pager: {
    ...setup,
    run: async (page) => {
      await setup.run(page)
      const name = page.getByText('pager', { exact: true })
      const label = page.getByText('Header Authorization', { exact: true })
      const left = await name.evaluate((element) => element.getBoundingClientRect().left)
      assert.equal(await label.evaluate((element) => element.getBoundingClientRect().left), left, 'Align the field with its server')
      const choose = page.getByRole('checkbox', { name: 'Add pager' })
      await choose.click()
      await label.waitFor({ state: 'hidden' })
      await choose.press('Space')
      await label.waitFor()
    },
  },
} satisfies Shots
