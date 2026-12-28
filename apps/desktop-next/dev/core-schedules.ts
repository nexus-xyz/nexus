import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import type { Page } from 'playwright-core'

// The steps of `npm run core:check` for Settings › Schedules: the engine keeps and runs them.

interface Context {
  page: Page
  until(check: () => Promise<boolean> | boolean, what: string): Promise<void>
}

export function scheduleSteps({ page, until }: Context): Record<string, () => Promise<unknown>> {
  const main = page.getByRole('main')
  const dialog = page.getByRole('dialog')
  const region = (name: string) => main.getByRole('region', { name, exact: true })
  const open = async (title?: string) => {
    await page.evaluate(() => void (location.hash = '#/settings?section=schedules'))
    await main.getByText('Schedules run only while Nexus is running on this computer.', { exact: false }).waitFor()
    if (title) await main.getByRole('button', { name: title, exact: true }).click()
  }
  const reload = async () => {
    await page.reload()
    await page.locator('html[data-ready]').waitFor()
    await page.evaluate('globalThis.__name = (value) => value')
  }
  return {
    'schedules: adds one, and has it after a reload': async () => {
      await open()
      await main.getByRole('button', { name: 'New schedule' }).click()
      // The form starts on the first project. After the other steps that is an empty folder, where no worktree can start.
      await dialog.getByRole('combobox', { name: 'Project' }).click()
      await page.getByRole('option', { name: 'bakery', exact: true }).click()
      await dialog.getByRole('textbox', { name: /^Message/ }).fill('count the loaves')
      await dialog.getByRole('textbox', { name: 'Name' }).fill('Loaves')
      const add = dialog.getByRole('button', { name: 'Add schedule' }).and(page.locator(':enabled'))
      await add.click()
      await dialog.waitFor({ state: 'detached' })
      await main.getByRole('heading', { name: 'Loaves' }).waitFor()
      await region('Message').getByText('count the loaves').waitFor()
      await main.getByText(/^Next: /).first().waitFor()
      await reload()
      await open('Loaves')
      await region('Details').getByText('Weekdays at 09:00').waitFor()
    },
    'schedules: changes it, and turns it off and on': async () => {
      await main.getByRole('button', { name: 'Edit' }).click()
      await dialog.getByRole('radio', { name: 'Every' }).click()
      await dialog.getByRole('textbox', { name: 'How many' }).fill('2')
      await dialog.getByRole('button', { name: 'Save' }).and(page.locator(':enabled')).click()
      await dialog.waitFor({ state: 'detached' })
      await region('Details').getByText('Every 2 hours').waitFor()
      const on = main.getByRole('switch', { name: 'Loaves: on' })
      await on.click()
      await until(async () => !(await on.isChecked()), 'it is still on')
      await main.getByText('Off', { exact: true }).first().waitFor()
      await on.click()
      await until(() => on.isChecked(), 'it is still off')
    },
    'schedules: runs now, and the run opens its session': async () => {
      await main.getByRole('button', { name: 'Run now' }).click()
      const run = region('Runs').getByText('Started with Run now', { exact: false })
      await run.waitFor().catch(async () => assert.fail(`the runs say: ${await region('Runs').innerText()} / ${(await page.getByRole('status').allInnerTexts()).join(' ')}`))
      await until(async () => (await region('Runs').getByRole('button').count()) === 1, 'the run does not open')
      await region('Runs').getByRole('button').click()
      await page.getByRole('log').getByText('count the loaves', { exact: true }).waitFor()
      await page.getByRole('log').getByText(/^Worked for/).waitFor({ timeout: 45_000 })
    },
    'schedules: its webhook starts a run with the token, and none without': async () => {
      await open('Loaves')
      await page.evaluate(() => void Object.assign(navigator.clipboard, { writeText: (text: string) => (Object.assign(globalThis, { copied: text }), Promise.resolve()) }))
      await region('Webhook').getByRole('button', { name: 'Turn on' }).click()
      await dialog.getByRole('button', { name: 'Copy as a command' }).click()
      const command = await page.evaluate(() => (globalThis as unknown as { copied: string }).copied)
      await dialog.getByRole('button', { name: 'Done' }).click()
      const token = /Bearer ([^']+)/.exec(command)![1]!
      assert.ok(!(await page.locator('body').innerText()).includes(token), 'the token is on the page')
      const url = /POST '([^']+)'/.exec(command)![1]!
      assert.equal((await fetch(url, { method: 'POST', headers: { Authorization: 'Bearer wrong' } })).ok, false)
      execFileSync('sh', ['-c', `${command} --silent --fail --max-time 20`], { stdio: 'ignore' })
      await region('Runs').getByText('Started from the webhook', { exact: false }).waitFor()
    },
    'schedules: deletes it after a yes, and the sessions stay': async () => {
      const runs = await region('Runs').getByRole('button').count()
      assert.equal(runs, 2, `sessions of its runs: ${runs}`)
      await main.getByRole('button', { name: 'Delete' }).click()
      await dialog.getByRole('button', { name: 'Delete' }).click()
      await main.getByText('No schedules yet').waitFor()
      await reload()
      await open()
      await main.getByText('No schedules yet').waitFor()
    },
  }
}
