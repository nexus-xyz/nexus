import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const open = async (page: Page) => {
  await page.getByRole('button', { name: 'Jira', exact: true }).click()
  await page.getByRole('button', { name: 'Edit write permissions of Jira' }).click()
  await page.getByRole('dialog', { name: 'Write permissions of Jira' }).waitFor()
}

const search = (page: Page) => page.getByRole('dialog', { name: 'Write permissions of Jira' }).getByRole('textbox', { name: 'Search write permissions' })

const writes = { world: 'tools', path: '/settings?section=connector-rules', run: open }

export default {
  wide: writes,
  filtered: {
    ...writes,
    size: [860, 900] as [number, number],
    run: async (page: Page) => {
      await open(page)
      await search(page).fill('issue')
      const dialog = page.getByRole('dialog', { name: 'Write permissions of Jira' })
      await dialog.getByText('2 of 3').waitFor()
      if (await dialog.getByRole('checkbox', { name: 'All of Sprint' }).count()) throw new Error('A group with no match stays shown')
      await dialog.getByRole('button', { name: 'All shown' }).waitFor()
      await dialog.getByRole('button', { name: 'None shown' }).waitFor()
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
      if (await dialog.getByRole('button', { name: /^(All|None)( shown)?$/ }).count()) throw new Error('All or None shows with nothing found')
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
