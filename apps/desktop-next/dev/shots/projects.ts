import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = (tab: string) => `/project/pr_docs?tab=${tab}`
const open = async (page: Page, reload = false) => {
  // Home may have read the shared repository list before the test installed its route.
  if (reload) {
    await page.reload()
    await page.locator('html[data-ready]').waitFor()
  }
  const sidebar = page.getByRole('button', { name: 'Show sidebar' })
  if (await sidebar.isVisible()) await sidebar.click()
  await page.getByRole('button', { name: 'New', exact: true }).click()
  await page.getByRole('menuitem', { name: 'New project…' }).click()
  await page.getByRole('dialog', { name: 'New project' }).waitFor()
}
const row = (page: Page, name: string) => page.getByRole('option', { name, exact: true })
/** What GitHub lists, in the fake's place. */
const repositories = (page: Page, names: readonly string[], status = 200) =>
  page.route('**/v1/github/repositories', (route) =>
    route.fulfill({ status, json: status === 200 ? { repositories: names.map((fullName, at) => ({ id: `77:${9500 + at}`, fullName, defaultBranch: 'main', private: true, account: 'acme', url: '' })) } : { error: { code: 'unavailable', message: 'GitHub is not answering.' } } }),
  )
const many = ['acme-research-and-development/a-very-long-repository-name-that-goes-on-and-on-forever', ...Array.from({ length: 299 }, (_, at) => `acme/service-${String(at + 1).padStart(3, '0')}`)]
const SKY = ['acme/website', 'acme/docs', 'acme/api', 'acme/billing', 'acme/mobile-app', 'acme/design-system', 'acme/infra', 'acme/data-pipeline']
const listed = (names: readonly string[], then: (page: Page) => Promise<unknown>) => async (page: Page) => {
  await repositories(page, names)
  await open(page, true)
  await then(page)
}

/** Tab saves the name. Keys typed while that request is pending belong to Description. */
async function rename(page: Page) {
  let resume!: () => void
  const held = new Promise<void>((resolve) => (resume = resolve))
  await page.route('**/v1/projects/pr_docs', async (route) => {
    if (route.request().method() === 'PATCH') await held
    await route.continue()
  })
  const name = page.getByLabel('Project name')
  const description = page.getByLabel('Project description')
  await description.waitFor()
  await name.fill('handbook')
  await name.press('Tab')
  await page.keyboard.type('New ')
  resume()
  if (!(await description.inputValue()).includes('New ')) throw new Error('Tab lost the next keystrokes')
  await page.getByRole('heading', { name: 'handbook' }).waitFor()
  await description.and(page.locator(':focus')).waitFor()
}

export default {
  rename: { world: 'default@rename', path: at('general'), run: rename },
  'rename-phone': { world: 'default@rename-phone', path: at('general'), size: [390, 844], run: rename },
  general: {
    path: at('general'),
    run: async (page) => {
      const about = page.getByLabel('Project description')
      await about.fill('The handbook everyone reads.')
      await about.press('Enter')
      const name = page.getByLabel('Project name')
      await name.fill('handbook')
      await name.press('Enter')
      await page.getByRole('heading', { name: 'handbook' }).waitFor()
      // Escape keeps what was there.
      await name.fill('oops')
      await name.press('Escape')
      if ((await name.inputValue()) !== 'handbook') throw new Error('Escape did not put the name back')
      // Each fact of the overview opens its own page.
      await page.getByRole('region', { name: 'Ready for new sessions' }).getByRole('button', { name: /Secrets/ }).waitFor()
    },
  },
  repositories: {
    path: at('repositories'),
    run: async (page) => {
      await page.getByRole('combobox', { name: 'Add a repository' }).click()
      await page.getByRole('option', { name: 'acme/api' }).click()
      await page.getByLabel('Branch of acme/api').waitFor()
      await page.getByRole('button', { name: 'More for acme/api' }).click()
      await page.getByRole('menuitem', { name: 'Open on GitHub' }).waitFor()
    },
  },
  // The list of pages steps aside for a menu over the page.
  'general-narrow': {
    path: at('repositories'),
    size: [900, 700],
    run: async (page) => {
      await page.getByLabel('Branch of acme/docs').waitFor()
      await page.getByRole('combobox', { name: 'Project settings page' }).waitFor()
      if (await page.getByRole('navigation', { name: 'Project settings' }).isVisible()) throw new Error('The list of pages takes the narrow page')
    },
  },
  members: {
    path: at('members'),
    run: async (page) => {
      await page.getByText('Kim Park').waitFor()
      await page.getByText('Platform').click()
      await page.getByRole('button', { name: 'Add 1' }).click()
      await page.getByText('4 members').waitFor()
    },
  },
  // A member reads it all, changes nothing, and still has this computer's own settings.
  'not-admin': {
    world: 'member',
    path: at('general'),
    run: async (page) => {
      await page.getByText('Only a project admin can change these.').waitFor()
      if (!(await page.getByLabel('Project name').isDisabled())) throw new Error('A member can type a new name')
      await page.getByRole('navigation', { name: 'Project settings' }).getByRole('button', { name: 'Setup', exact: true }).click()
      await page.getByText('Only a project admin can change these.').waitFor()
    },
  },
  setup: {
    path: at('setup'),
    run: async (page) => {
      await page.getByText('Version 3 failed at “npm run db:migrate”.').waitFor()
      await page.getByRole('button', { name: 'Edit', exact: true }).click()
      await page.getByRole('textbox', { name: 'Setup script' }).fill('npm ci')
      await page.getByRole('button', { name: 'Save version 4' }).click()
      await page.getByRole('region', { name: 'Check', exact: true }).getByText('Checking', { exact: true }).waitFor()
      await page.getByText(/Version 4 passed on a clean cloud machine/).waitFor()
    },
  },
  'secret-fields': {
    path: at('secrets'),
    run: async (page) => {
      await page.getByRole('button', { name: 'Add a secret' }).click()
      const name = page.getByLabel('Name', { exact: true })
      const value = page.getByLabel('Value')
      await name.fill('NAME')
      await page.getByRole('button', { name: 'Save', exact: true }).click()
      await page.getByText('A secret needs a value.').waitFor()
      if ((await name.getAttribute('aria-invalid')) === 'true' || (await value.getAttribute('aria-invalid')) !== 'true') throw new Error('Mark the value')
      await name.fill('1NAME')
      await name.press('Enter')
      await page.getByText(/can't start with a digit/).waitFor()
      if ((await name.getAttribute('aria-invalid')) !== 'true' || (await value.getAttribute('aria-invalid')) === 'true') throw new Error('Mark the name')
    },
  },
  secrets: { path: at('secrets'), run: (page) => page.getByText('Changed by Ana Lima').waitFor() },
  // The value is nowhere once it is sent: not in the page, its fields, its address or its storage.
  'secret-saved': {
    path: at('secrets'),
    run: async (page) => {
      const said: string[] = []
      page.on('console', (message) => said.push(message.text()))
      await page.getByRole('button', { name: 'Add a secret' }).click()
      await page.getByLabel('Name', { exact: true }).fill('stripe key')
      const value = page.getByLabel('Value')
      if ((await value.getAttribute('type')) !== 'password') throw new Error('the value can be read as it is typed')
      await value.fill('sk-not-a-real-one')
      await page.getByRole('button', { name: 'Save', exact: true }).click()
      await page.getByText('STRIPE_KEY').waitFor()
      const left = await page.evaluate(() => [document.documentElement.outerHTML, location.href, JSON.stringify(localStorage), JSON.stringify(sessionStorage), ...Array.from(document.querySelectorAll('input'), (one) => one.value)].join('\n'))
      if ((left + said.join('\n')).includes('sk-not-a-real-one')) throw new Error('the value is still in the page')
    },
  },
  // From the project as Gateway keeps it to a folder here: the clone goes on in the dialog, then the row is a copy.
  here: {
    world: 'clones',
    path: at('here'),
    run: async (page) => {
      await page.getByText('Not on this computer').waitFor()
      await page.getByRole('button', { name: 'Clone acme/docs' }).click()
      await page.getByRole('button', { name: 'Clone', exact: true }).click()
      await page.getByRole('button', { name: 'New session in docs', exact: true }).last().waitFor()
      await page.getByRole('dialog').waitFor({ state: 'detached' })
      await page.getByRole('button', { name: 'More for docs' }).last().click()
    },
  },
  // Trust and memory of the project's folders here, set for all of them at once.
  trust: {
    world: 'clones',
    path: at('trust'),
    run: async (page) => {
      await page.getByRole('heading', { name: 'Trust', exact: true }).waitFor()
      await page.getByText(/Trust goes to this project's cloud machines|folders is on this computer yet/).waitFor()
    },
  },
  // Once a repository is cloned here, its folder has its own row, and the project's switch speaks for all of them.
  'trust-cloned': {
    world: 'clones',
    path: at('here'),
    run: async (page) => {
      await page.getByRole('button', { name: 'Clone acme/docs' }).click()
      await page.getByRole('button', { name: 'Clone', exact: true }).click()
      await page.getByRole('button', { name: 'New session in docs', exact: true }).last().waitFor()
      await page.getByRole('dialog').waitFor({ state: 'detached' })
      await page.getByRole('navigation', { name: 'Project settings' }).getByRole('button', { name: 'Trust', exact: true }).click()
      await page.getByRole('switch', { name: 'Trust docs', exact: true }).click()
      await page.getByRole('region', { name: 'Folders on this computer' }).getByText('Trusted', { exact: true }).waitFor()
    },
  },
  memory: {
    world: 'clones',
    path: at('memory'),
    run: async (page) => {
      await page.getByRole('heading', { name: 'Memory', exact: true }).waitFor()
      await page.getByRole('region', { name: /^(Notes|No notes yet|\d+ notes?)$/ }).last().waitFor()
    },
  },
  'here-narrow': { world: 'clones', path: at('here'), size: [560, 700], run: (page) => page.getByText('Not on this computer').waitFor() },
  cloning: {
    world: 'clones',
    path: at('here'),
    run: async (page) => {
      await page.getByRole('button', { name: 'Clone acme/docs' }).click()
      await page.getByRole('button', { name: 'Clone', exact: true }).click()
      await page.getByText('Receiving objects').waitFor()
    },
  },
  // Hidden while it runs, it says by itself how it ended.
  'clone-hidden': {
    world: 'clones',
    path: at('here'),
    run: async (page) => {
      await page.getByRole('button', { name: 'Clone acme/docs' }).click()
      await page.getByRole('button', { name: 'Clone', exact: true }).click()
      await page.getByRole('button', { name: 'Hide' }).click()
      await page.getByText('docs is cloned', { exact: true }).waitFor()
    },
  },
  'clone-failed': {
    world: 'clones',
    run: async (page) => {
      await page.getByRole('button', { name: 'New', exact: true }).click()
      await page.getByRole('menuitem', { name: 'Clone a repository…' }).click()
      await page.getByRole('textbox', { name: 'Repository' }).fill('acme/private')
      await page.getByRole('textbox', { name: 'Repository' }).press('Enter')
      await page.getByRole('alert').getByText('Git could not read').waitFor()
      await page.getByRole('button', { name: 'Try again' }).waitFor()
    },
  },
  add: {
    world: 'clones',
    path: '/settings?section=projects',
    run: async (page) => {
      await page.getByRole('button', { name: 'Add projects to the organization…' }).click()
      await page.getByText('New project with acme/website').waitFor()
      await page.getByText('ana/api-old isn\'t linked', { exact: false }).waitFor()
    },
  },
  'add-done': {
    world: 'clones',
    path: '/settings?section=projects',
    size: [560, 700],
    run: async (page) => {
      await page.getByRole('button', { name: 'Add projects to the organization…' }).click()
      await page.getByRole('button', { name: 'Add 1 project' }).click()
      const added = page.getByText('Added, with acme/website')
      await added.waitFor()
      const title = page.getByRole('dialog').getByRole('heading').first()
      const left = (await title.boundingBox())!.x
      if (Math.round((await added.boundingBox())!.x) !== Math.round(left)) throw new Error('Align completed rows with the dialog title')
      await page.getByRole('button', { name: 'Done' }).waitFor()
    },
  },
  'setup-session': {
    path: at('setup'),
    run: async (page) => {
      await page.getByText('Version 2', { exact: true }).waitFor()
      await page.getByRole('button', { name: 'Fix it in a session' }).click()
      await page.getByRole('textbox').filter({ hasText: 'npm run db:migrate' }).waitFor()
    },
  },
  instructions: {
    path: at('instructions'),
    run: async (page) => {
      await page.getByText('Write in short sentences.').waitFor()
      await page.getByRole('button', { name: 'Draft in a session' }).waitFor()
    },
  },
  // The list says which secret the setup script reads.
  'secrets-named': { path: at('secrets'), run: (page) => page.getByRole('button', { name: /^Delete / }).first().waitFor() },
  new: {
    run: async (page) => {
      await open(page)
      await row(page, 'acme/website').click()
      const name = page.getByLabel('Name', { exact: true })
      if ((await name.inputValue()) !== 'website') throw new Error('The name is not taken from the repository')
      await name.fill('Checkout')
      await row(page, 'acme/api').click()
      if ((await name.inputValue()) !== 'Checkout') throw new Error('A typed name was replaced')
      await page.getByRole('button', { name: 'Add people and teams' }).click()
      await page.getByRole('option', { name: /Kim Park/ }).click()
      await page.keyboard.press('Escape')
      await page.getByRole('button', { name: 'People and teams: Kim Park' }).waitFor()
    },
  },
  'new-open': { run: open },
  'new-people': {
    run: async (page) => {
      await open(page)
      await row(page, 'acme/website').click()
      await page.getByRole('button', { name: 'Add people and teams' }).click()
      await page.getByRole('option', { name: /Kim Park/ }).click()
    },
  },
  // With keys only: search, choose, create, and type the first message.
  'new-keys': {
    run: async (page) => {
      await open(page)
      await row(page, 'acme/api').waitFor()
      // The cursor is in Name, and the search is next.
      await page.locator('[role=dialog] input[aria-label=Name]:focus').waitFor()
      await page.keyboard.press('Tab')
      await page.keyboard.type('api')
      await page.keyboard.press('Enter')
      await page.keyboard.press('Escape')
      if (!(await page.getByRole('dialog').isVisible())) throw new Error('Escape in a search closed the window')
      await page.keyboard.press('Control+Enter')
      await page.getByRole('dialog').waitFor({ state: 'detached' })
      await page.locator('textarea[data-composer]:focus').waitFor()
    },
  },
  'new-none': {
    run: listed([], async (page) => {
      const connect = page.getByRole('button', { name: 'Connect GitHub' })
      await connect.click({ trial: true })
      const create = page.getByRole('button', { name: 'Create project' })
      const fill = (el: HTMLElement | SVGElement) => getComputedStyle(el).backgroundColor
      if ((await connect.evaluate(fill)) === (await create.evaluate(fill))) throw new Error('Keep Create project as the primary action')
    }),
  },
  'new-none-member': { world: 'member', run: listed([], (page) => page.getByText(/can connect repositories/).waitFor()) },
  'new-one': {
    run: listed(['acme/website'], async (page) => {
      await row(page, 'acme/website').click()
      await page.getByLabel('Description', { exact: true }).fill('The public website and its docs.')
    }),
  },
  'new-eight': { run: listed(SKY, (page) => row(page, 'acme/billing').click()) },
  'new-many': {
    run: listed(many, async (page) => {
      for (const name of [many[0]!, many[1]!, many[2]!, many[3]!, many[4]!]) await row(page, name).click()
    }),
  },
  'new-loading': {
    run: async (page) => {
      await page.route('**/v1/github/repositories', () => {})
      await open(page, true)
      await page.getByRole('status', { name: 'Loading repositories' }).waitFor()
    },
  },
  'new-failed': {
    refused: '503',
    run: async (page) => {
      await repositories(page, [], 503)
      await open(page, true)
      await page.getByRole('button', { name: 'Try again' }).waitFor()
    },
  },
  'new-phone': {
    size: [390, 760],
    run: async (page) => {
      await open(page)
      await row(page, 'acme/website').click()
    },
  },
  // One part is refused: the project stays, and only that part is tried again.
  'new-half': {
    refused: '404',
    run: async (page) => {
      await open(page)
      await row(page, 'acme/unlinked').click()
      await page.getByLabel('Name', { exact: true }).fill('Checkout')
      await page.getByRole('button', { name: 'Create project' }).click()
      const dialog = page.getByRole('dialog', { name: 'Checkout was created' })
      await dialog.getByRole('alert').getByText('Not saved: acme/unlinked').waitFor()
      await page.getByRole('button', { name: 'Try again' }).waitFor()
    },
  },
} satisfies Shots
