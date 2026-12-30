import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/settings?section=general'
const phone: [number, number] = [390, 844]
const input = (page: Page, name: string) => page.getByRole('textbox', { name, exact: true })

async function editing(page: Page) {
  const moved: string[] = []
  for (const [label, value] of [['Organization name', 'Acme Labs'], ['Page address', 'acme-labs'], ['Description', 'Tools for teams']] as const) {
    const field = input(page, label)
    await field.waitFor()
    const before = (await field.boundingBox())!
    await field.fill(value)
    const after = (await field.boundingBox())!
    if (before.x !== after.x || before.y !== after.y || before.width !== after.width) moved.push(label)
  }
  if (moved.length) throw new Error(`Fields moved: ${moved.join(', ')}`)
}

async function addLink(page: Page) {
  const add = page.getByRole('button', { name: 'Add link' })
  await add.click()
  const name = input(page, 'Link 1 name')
  await name.fill('Handbook')
  await input(page, 'Link 1 address').fill('https://example.com/handbook')
  return { add, name }
}

async function links(page: Page) {
  const { add, name } = await addLink(page)
  if ((await add.boundingBox())!.y > (await name.boundingBox())!.y) throw new Error('Link appears above Links')
}

async function enter(page: Page) {
  await addLink(page)
  const address = input(page, 'Page address')
  await address.fill('acme-labs')
  await address.press('Enter')
  if (await page.getByRole('dialog').count()) throw new Error('Address change would discard the link')
  await input(page, 'Link 1 address').press('Enter')
  await page.getByText('Saved', { exact: true }).waitFor()
  const description = input(page, 'Description')
  await description.fill('Our handbook')
  await description.press('Enter')
  await page.getByRole('button', { name: 'Change', exact: true, disabled: false }).waitFor()
  await address.press('Enter')
  await page.getByRole('dialog', { name: 'Change the address to acme-labs?' }).waitFor()
  await page.reload()
  await page.waitForFunction(() => document.querySelector<HTMLInputElement>('input[aria-label="Description"]')?.value === 'Our handbook')
  if (await input(page, 'Link 1 name').inputValue() !== 'Handbook') throw new Error('The link did not save')
}

async function loading(page: Page) {
  let release!: () => void
  const held = new Promise<void>((resolve) => (release = resolve))
  await page.route('**/v1/orgs/page', async (route) => {
    await held
    await route.continue()
  })
  await page.reload()
  const later = page.getByText('What members can change')
  await later.waitFor({ state: 'attached' })
  if (await later.isVisible()) throw new Error('Later settings will move when the page arrives')
  release()
  await input(page, 'Page address').waitFor()
  await later.waitFor()
}

export default {
  editing: { path, run: editing },
  'editing-phone': { path, size: phone, run: editing },
  links: { path, run: links },
  'links-phone': { path, size: phone, run: links },
  enter: { path, world: 'default@company-enter', run: enter },
  loading: { path, run: loading },
  'loading-phone': { path, size: phone, run: loading },
} satisfies Shots
