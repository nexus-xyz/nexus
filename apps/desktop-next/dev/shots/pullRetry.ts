import type { Page } from 'playwright-core'
import changes from './changes'
import type { Shots } from './shots'

const refused = changes['push-denied']
const attempt = (phone: boolean) => ({
  ...refused,
  run: async (page: Page) => {
    await refused.run(page)
    if (phone) await page.setViewportSize({ width: 390, height: 844 })
    const form = page.getByRole('dialog')
    const title = form.getByRole('textbox', { name: 'Title' })
    const open = form.getByRole('button', { name: 'Open pull request' })
    const saved = await title.inputValue()
    await title.fill('')
    if (await open.isEnabled() || await form.getByRole('button', { name: 'Try again' }).count()) throw new Error('Opening a pull request needs a title')
    await title.fill(saved)
    if (!(await open.isEnabled())) throw new Error('Allow another attempt after restoring the title')
  },
})

export default { wide: attempt(false), phone: attempt(true) } satisfies Shots
