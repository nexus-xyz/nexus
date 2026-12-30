import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Gateway has no app at Google, and Google takes no key: there is nothing to press, and the drawer says why.
const noApp = (page: Page) =>
  page.route('**/v1/connectors', async (route) => {
    const body = (await (await route.fetch()).json()) as { connectors: { name: string }[] }
    await route.fulfill({ json: { ...body, connectors: body.connectors.map((one) => (one.name === 'google-calendar' ? { ...one, oauth: false, form: null, connects: ['user', 'org'] } : one)) } })
  })

const opened = (section: string, name: string) => ({
  run: async (page: Page) => {
    await noApp(page)
    await page.evaluate((section) => (location.hash = `#/settings?section=${section}`), section)
    await page.getByRole('button', { name, exact: true }).click()
    return page.getByRole('dialog', { name })
  },
})

const without = (section: string) => ({
  run: async (page: Page) => {
    const panel = await opened(section, 'Google Calendar').run(page)
    await panel.getByText("Google Calendar sign-in isn't set up here yet", { exact: false }).waitFor()
    if (await panel.getByText(/Each person connects their own account/).count()) throw new Error('Only describe accounts that can be connected')
    if (await panel.getByRole('button', { name: /^Connect/ }).count()) throw new Error('Connect shows, and it cannot work')
  },
})

export default {
  mine: without('connections'),
  organization: without('connector-rules'),
  // A key form has one Connect: the button over it closes it.
  key: {
    run: async (page: Page) => {
      const panel = await opened('connections', 'Jira').run(page)
      await panel.getByRole('button', { name: 'Connect', exact: true }).click()
      await panel.getByRole('button', { name: 'Cancel', exact: true }).waitFor()
      if ((await panel.getByRole('button', { name: 'Connect', exact: true }).count()) !== 1) throw new Error('Two buttons say Connect')
    },
  },
} satisfies Shots
