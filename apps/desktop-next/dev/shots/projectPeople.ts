import type { Page } from 'playwright-core'
import projects from './projects'
import type { Shots } from './shots'

const create = (modifier: 'Control' | 'Meta', finish: boolean) => ({
  run: async (page: Page) => {
    const members: string[] = []
    page.on('request', (request) => {
      if (request.method() === 'PUT' && request.url().includes('/members/')) members.push(request.url().split('/members/')[1]!)
    })
    let resume!: () => void
    const paused = new Promise<void>((resolve) => { resume = resolve })
    await page.route('**/v1/projects', async (route) => {
      if (route.request().method() === 'POST') await paused
      await route.continue()
    })
    await projects['new-open'].run(page)
    await page.getByLabel('Name', { exact: true }).fill('Train times')
    await page.getByRole('button', { name: 'Add people and teams' }).click()
    const search = page.getByRole('combobox', { name: 'Search people and teams' })
    await search.fill('Kim Park')
    const kim = page.getByRole('option', { name: /Kim Park/ })
    await kim.waitFor()
    await search.press('Enter')
    if (await kim.getAttribute('aria-selected') !== 'true') throw new Error('Enter should select Kim')
    const sent = page.waitForRequest((req) => req.method() === 'POST' && req.url().endsWith('/v1/projects'))
    await search.press(`${modifier}+Enter`)
    await sent
    if (await kim.getAttribute('aria-selected') !== 'true') throw new Error('Create should keep the highlighted person selected')
    if (!finish) return
    resume()
    await page.getByText('Train times was created', { exact: true }).first().waitFor()
    if (members.join() !== 'user/u_kim') throw new Error(`Expected only Kim, got ${members.join()}`)
  },
})

export default {
  control: create('Control', true),
  meta: create('Meta', true),
  selected: create('Control', false),
  'selected-phone': { ...create('Meta', false), size: [390, 844] },
} satisfies Shots
