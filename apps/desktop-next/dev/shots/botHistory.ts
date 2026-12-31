import type { Page } from 'playwright-core'
import bots from './bots'
import type { Shots } from './shots'

const history = bots['talk-history']
const opened = {
  ...history,
  run: async (page: Page) => {
    await history.run(page)
    await page.getByRole('button', { name: 'Open Fix the test of #412' }).waitFor()
    const event = page.getByRole('button', { name: /CI failed on #412/ })
    const label = await event.getAttribute('aria-label')
    if (!label?.match(/\d:\d\d [AP]M/)) throw new Error(`Match the conversation time: ${label}`)
    if (await event.getByText(/\d:\d\d [AP]M/).evaluate((time) => time.scrollWidth > time.clientWidth)) throw new Error('Show the full time')
    await page.getByRole('button', { name: 'Open A session it started', exact: true }).waitFor()
  },
}

export default { wide: opened, phone: { ...opened, size: [390, 844] } } satisfies Shots
