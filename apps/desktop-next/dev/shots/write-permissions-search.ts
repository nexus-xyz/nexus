import assert from 'node:assert/strict'
import type { Locator, Page } from 'playwright-core'
import type { Shots } from './shots'

const open = async (page: Page) => {
  await page.getByRole('button', { name: 'Jira', exact: true }).click()
  await page.getByRole('button', { name: 'Edit write permissions of Jira' }).click()
  await page.getByRole('dialog', { name: 'Write permissions of Jira' }).waitFor()
}

const search = (page: Page) => page.getByRole('dialog', { name: 'Write permissions of Jira' }).getByRole('textbox', { name: 'Search write permissions' })

const writes = { world: 'tools', path: '/settings?section=connector-rules', run: open }

const press = (button: Locator, keyboard: boolean) => keyboard ? button.press('Enter') : button.click()
const failedRead = (keyboard: boolean) => ({
  ...writes,
  refused: '503',
  run: async (page: Page) => {
    const endpoint = '**/v1/connectors/jira'
    await page.route(endpoint, (route) => route.fulfill({ status: 503, json: {} }))
    await press(page.getByRole('button', { name: 'Jira', exact: true }), keyboard)
    await press(page.getByRole('button', { name: 'Edit write permissions of Jira' }), keyboard)
    const dialog = page.getByRole('dialog', { name: 'Write permissions of Jira' })
    await dialog.getByText(/Couldn't load what it can change/).waitFor()
    assert.equal(await dialog.getByText('No longer listed').count(), 0)
    assert.equal(await dialog.getByRole('checkbox').count(), 0)
    assert.ok(await dialog.getByRole('button', { name: 'Review' }).isDisabled())
    const retry = dialog.getByRole('button', { name: 'Try again' })
    await retry.waitFor()
    if (!keyboard) return
    await page.unroute(endpoint)
    await retry.press('Enter')
    await search(page).waitFor()
  },
})

const failedSave = (keyboard: boolean) => ({
  ...writes,
  refused: '503',
  run: async (page: Page) => {
    await page.route('**/v1/policies/chat-writes', (route) => route.request().method() === 'PUT' ? route.fulfill({ status: 503, json: {} }) : route.continue())
    await open(page)
    const dialog = page.getByRole('dialog', { name: 'Write permissions of Jira' })
    await press(dialog.getByRole('button', { name: 'None', exact: true }), keyboard)
    await press(dialog.getByRole('button', { name: 'Review' }), keyboard)
    const review = page.getByRole('dialog', { name: 'Save write permissions of Jira?' })
    await press(review.getByRole('button', { name: 'Save', exact: true }), keyboard)
    const alert = review.getByRole('alert')
    await alert.waitFor()
    assert.ok(await alert.evaluate((el) => {
      const rect = el.getBoundingClientRect()
      const box = el.closest('.scroll-y')!.getBoundingClientRect()
      return rect.top >= box.top && rect.bottom <= box.bottom
    }), 'The save error must be visible without scrolling')
  },
})

export default {
  wide: writes,
  'load-failed': failedRead(false),
  'load-keyboard': failedRead(true),
  'save-failed': failedSave(false),
  'save-keyboard': failedSave(true),
  filtered: {
    ...writes,
    size: [860, 900] as [number, number],
    run: async (page: Page) => {
      await open(page)
      await search(page).fill('issue')
      const dialog = page.getByRole('dialog', { name: 'Write permissions of Jira' })
      await dialog.getByText('2 of 3').waitFor()
      if (await dialog.getByRole('checkbox', { name: 'All of Sprint' }).count()) throw new Error('A group with no match stays shown')
      await dialog.getByRole('button', { name: 'Select shown' }).waitFor()
      await dialog.getByRole('button', { name: 'Clear shown' }).waitFor()
      if (await dialog.getByRole('button', { name: /^Issue/ }).count()) throw new Error('A group header is a button while searching')
    },
  },
  nothing: {
    ...writes,
    size: [390, 844] as [number, number],
    run: async (page: Page) => {
      await open(page)
      await search(page).fill('zzzz')
      await page.getByText('Nothing found for “zzzz”.').waitFor()
      const dialog = page.getByRole('dialog', { name: 'Write permissions of Jira' })
      if (await dialog.getByRole('button', { name: /^(All|None|Select shown|Clear shown)$/ }).count()) throw new Error('All or None shows with nothing found')
    },
  },
  review: {
    ...writes,
    run: async (page: Page) => {
      await open(page)
      const dialog = page.getByRole('dialog', { name: 'Write permissions of Jira' })
      await search(page).fill('issue')
      await dialog.getByRole('checkbox', { name: 'Delete issue' }).click()
      await dialog.getByRole('checkbox', { name: 'Update issue' }).click()
      await search(page).fill('sprint')
      await dialog.getByRole('checkbox', { name: 'Delete sprint' }).waitFor()
      if (await dialog.getByRole('checkbox', { name: /^(Delete|Update) issue$/ }).count()) throw new Error('A change to an issue is still shown')
      await dialog.getByRole('button', { name: 'Review' }).click()
      const saved = page.getByRole('dialog', { name: 'Save write permissions of Jira?' })
      await saved.getByText('Delete issue').waitFor()
      await saved.getByText('issue_delete').waitFor()
      await saved.getByText('Update issue').waitFor()
      await saved.getByText('issue_update').waitFor()
    },
  },
} satisfies Shots
