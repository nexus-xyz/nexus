import type { Page } from 'playwright-core'
import commands from './commands'
import type { Shots } from './shots'

const question = (page: Page) => page.getByRole('dialog', { name: 'Delete “Tests”?' })
async function fromMenu(page: Page) {
  await page.getByRole('button', { name: 'More for Tests' }).click()
  await page.getByRole('menuitem', { name: 'Delete' }).click()
}
const fromSettings = (page: Page) => page.getByRole('button', { name: 'Delete Tests' }).click()

const session = {
  ...commands.saved,
  size: [1280, 800] as [number, number],
  run: async (page: Page) => {
    await commands.saved.run(page)
    await fromMenu(page)
    await question(page).waitFor()
  },
}
const project = {
  path: '/settings?section=projects',
  world: 'clones',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'website', exact: true }).click()
    await page.getByRole('button', { name: 'Add command' }).click()
    const form = page.getByRole('dialog', { name: 'Add a command' })
    await form.getByRole('textbox', { name: 'Name' }).fill('Tests')
    await form.getByRole('textbox', { name: 'Command' }).fill('npm test')
    await form.getByRole('button', { name: 'Save' }).click()
    await fromSettings(page)
    await question(page).waitFor()
  },
}

async function decide(page: Page, remove: typeof fromMenu) {
  await question(page).getByRole('button', { name: 'Cancel' }).click()
  await page.getByText('npm test', { exact: true }).first().waitFor()
  await remove(page)
  await question(page).getByRole('button', { name: 'Delete' }).click()
  await question(page).waitFor({ state: 'hidden' })
}

export default {
  session,
  'session-phone': { ...session, size: [390, 844] },
  project,
  'project-phone': { ...project, size: [390, 844] },
  'session-deleted': { ...session, run: async (page) => {
    await session.run(page)
    await decide(page, fromMenu)
    await page.getByText(/None yet. Save commands/).waitFor()
  } },
  'project-deleted': { ...project, run: async (page) => {
    await project.run(page)
    await decide(page, fromSettings)
    await page.getByText('No commands yet').waitFor()
  } },
} satisfies Shots
