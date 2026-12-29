import type { Page } from 'playwright-core'
import type { Shots } from './shots'
import { ask } from './nexus'

// Where a service is named, its logo is there: in what Nexus asks for, and in what an agent asks to do with one.

const phone: [number, number] = [390, 800]
const nexus = { world: 'nexus', refused: 'the server responded with a status of' }
const connect = async (page: Page) => {
  await ask(page, 'connect my calendar')
  await page.getByRole('button', { name: 'Connect Google Calendar' }).waitFor()
}
const linear = (page: Page) => page.getByRole('group', { name: /wants to use Linear · save issue/ }).waitFor()

/** The group of its calls, opened: a row for each. */
const open = async (page: Page) => {
  await page.getByText('One issue is open').waitFor()
  await page.getByRole('log').locator('button[aria-expanded=false]').first().click()
  await page.getByText('release checklist').waitFor()
}

export default {
  connect: { ...nexus, run: connect },
  write: { ...nexus, run: async (page) => (await ask(page, 'create an issue for the review'), await page.getByRole('group', { name: 'Create an issue: Review on Friday' }).waitFor()) },
  permission: { world: 'services', path: '/session/cs_ask_linear', run: linear },
  'permission-phone': { world: 'services', path: '/session/cs_ask_linear', size: phone, run: linear },
  permissions: { world: 'services', path: '/session/cs_ask_many', run: (page) => page.getByRole('group', { name: /5/ }).first().waitFor() },
  steps: { world: 'services', path: '/session/cs_services', run: (page) => page.getByText('One issue is open').waitFor() },
  'steps-open': { world: 'services', path: '/session/cs_services', run: open },
  'steps-phone': { world: 'services', path: '/session/cs_services', size: phone, run: open },
} satisfies Shots
