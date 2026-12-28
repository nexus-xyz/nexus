import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Settings › Schedules: the list, one of them, its form, and what each press does.

const at = (row?: string) => ({ world: 'schedules', path: `/settings?section=schedules${row ? `&row=${row}` : ''}`, size: [1280, 1000] as [number, number] })
const dialog = (page: Page) => page.getByRole('dialog')
const main = (page: Page) => page.getByRole('main')
const fill = async (page: Page) => {
  await main(page).getByRole('button', { name: 'New schedule' }).click()
  await dialog(page).getByRole('textbox', { name: /^Message/ }).fill('List the open issues that nobody answered.')
  await dialog(page).getByRole('combobox', { name: 'Billing' }).getByText("Your organization's key").waitFor()
}
const pick = async (page: Page, of: string, option: string) => {
  await dialog(page).getByRole('combobox', { name: of }).click()
  await page.getByRole('option', { name: option }).click()
}

export default {
  list: {
    ...at(),
    run: async (page) => {
      await main(page).getByText('Schedules run only while Nexus is running on this computer.', { exact: false }).waitFor()
      await main(page).getByRole('region', { name: 'Closed projects' }).waitFor()
      assert.equal(await main(page).getByRole('switch', { name: 'Check the deploy: on' }).count(), 0, 'one that an agent added turns on without a look at it')
      assert.equal(await main(page).getByText('Do everything: never asks').count(), 2)
    },
  },
  narrow: { ...at(), size: [700, 900], settings: { sidebar: false }, run: (page) => main(page).getByText('Morning review').waitFor() },
  empty: { path: '/settings?section=schedules', run: (page) => main(page).getByText('No schedules yet').waitFor() },
  one: {
    ...at('sch_review'),
    size: [1280, 1500],
    run: async (page) => {
      await main(page).getByText('List what looks risky', { exact: false }).waitFor()
      await main(page).getByText('Review of Friday’s changes', { exact: false }).waitFor()
    },
  },
  'agent-added': {
    ...at('sch_agent'),
    run: async (page) => {
      await main(page).getByText('An agent added this schedule.', { exact: false }).waitFor()
      await main(page).getByText('roll it back', { exact: false }).waitFor()
      await main(page).getByRole('region', { name: 'Details' }).getByText('Do everything: never asks').waitFor()
    },
  },
  newer: {
    ...at('sch_newer'),
    run: async (page) => {
      await main(page).getByText('A newer Nexus made this schedule.', { exact: false }).waitFor()
      assert.equal(await main(page).getByRole('button', { name: 'Edit' }).count(), 0)
      await main(page).getByRole('switch').click()
      await main(page).getByRole('switch').waitFor({ state: 'detached' })
    },
  },
  form: { ...at(), run: fill },
  'form-more': {
    ...at(),
    size: [1280, 1200],
    run: async (page) => {
      await fill(page)
      await pick(page, 'Permissions', 'Do everything: never asks')
      await dialog(page).getByText('with nobody watching', { exact: false }).waitFor()
      await dialog(page).getByRole('radio', { name: 'Every' }).click()
      await dialog(page).getByRole('button', { name: 'More options' }).click()
      await dialog(page).getByRole('textbox', { name: 'Maximum runs per day' }).fill('90')
      await dialog(page).getByRole('button', { name: 'Add schedule' }).click()
      await dialog(page).getByText('must be from 1 to 48', { exact: false }).waitFor()
    },
  },
  added: {
    ...at(),
    run: async (page) => {
      await fill(page)
      await dialog(page).getByRole('button', { name: 'Add schedule' }).click()
      await dialog(page).waitFor({ state: 'detached' })
      await main(page).getByRole('heading', { name: 'List the open issues that nobody answered.' }).waitFor()
      await main(page).getByText('Weekdays at 09:00').first().waitFor()
    },
  },
  edited: {
    ...at('sch_review'),
    run: async (page) => {
      await main(page).getByRole('button', { name: 'Edit' }).click()
      const message = dialog(page).getByRole('textbox', { name: /^Message/ })
      assert.match(await message.inputValue(), /^Review yesterday/)
      await dialog(page).getByRole('button', { name: 'Friday' }).click()
      await dialog(page).getByRole('button', { name: 'Save' }).click()
      await dialog(page).waitFor({ state: 'detached' })
      await main(page).getByText('Mon, Tue, Wed, Thu at 09:00').first().waitFor()
    },
  },
  ran: {
    ...at('sch_deps'),
    run: async (page) => {
      await main(page).getByRole('button', { name: 'Run now' }).click()
      await page.getByText('Started a session', { exact: true }).waitFor()
      await main(page).getByRole('region', { name: 'Runs' }).getByText('Started with Run now', { exact: false }).waitFor()
    },
  },
  token: {
    ...at('sch_deps'),
    run: async (page) => {
      await main(page).getByRole('region', { name: 'Webhook' }).getByRole('button', { name: 'Turn on' }).click()
      await dialog(page).getByRole('button', { name: 'Copy token' }).waitFor()
    },
  },
  delete: {
    ...at('sch_deps'),
    run: async (page) => {
      await main(page).getByRole('button', { name: 'Delete' }).click()
      await dialog(page).getByText("Sessions it started aren't deleted.", { exact: false }).waitFor()
    },
  },
  deleted: {
    ...at('sch_deps'),
    run: async (page) => {
      await main(page).getByRole('button', { name: 'Delete' }).click()
      await dialog(page).getByRole('button', { name: 'Delete' }).click()
      await main(page).getByText('Morning review').waitFor()
      assert.equal(await main(page).getByText('Update the dependencies').count(), 0)
    },
  },
  sidebar: {
    world: 'schedules',
    run: async (page) => {
      await page.getByRole('button', { name: 'Schedule needs your approval' }).click()
      await main(page).getByText('An agent added this schedule.', { exact: false }).waitFor()
      await page.getByRole('button', { name: 'Back to app' }).click()
      await page.getByRole('button', { name: 'Schedule needs your approval' }).waitFor()
    },
  },
} satisfies Shots
