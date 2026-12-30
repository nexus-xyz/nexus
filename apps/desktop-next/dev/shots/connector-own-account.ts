import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The organization's rules say that each person connects their own account. The one who reads that can do it there.

const path = '/settings?section=connector-rules'
const opened = async (page: Page, name: string) => {
  await page.getByRole('button', { name, exact: true }).click()
  const drawer = page.getByRole('dialog', { name, exact: true })
  await drawer.waitFor()
  return drawer
}

const none = async (page: Page) => {
  const drawer = await opened(page, 'Google Calendar')
  await drawer.getByRole('region', { name: 'Your account' }).getByText('Not connected').waitFor()
  await drawer.getByRole('button', { name: 'Connect your Google Calendar account' }).waitFor()
}

const changed = (keyboard: boolean) => ({
  path,
  world: 'mixed-up',
  refused: '412',
  run: async (page: Page) => {
    const drawer = await opened(page, 'GitHub')
    const level = drawer.getByRole('combobox', { name: 'Access to GitHub' })
    const everyone = page.getByRole('option', { name: 'Everyone' })
    if (keyboard) {
      await level.press('Enter')
      await everyone.press('Enter')
    } else {
      await level.click()
      await everyone.click()
    }
    const question = page.getByRole('dialog', { name: 'Change access to GitHub?' })
    const save = question.getByRole('button', { name: 'Change', exact: true })
    if (keyboard) await save.press('Enter')
    else await save.click()
    await page.getByText(/Someone else changed this/).waitFor()
    await question.waitFor({ state: 'hidden' })
    await level.filter({ hasText: 'Off' }).waitFor()
    const actions = drawer.getByRole('region', { name: 'Actions' })
    await actions.getByRole('region', { name: 'Off' }).waitFor()
    assert.doesNotMatch(await actions.innerText(), /Without asking|Asks first/)
    await actions.scrollIntoViewIfNeeded()
  },
})
const unread = (retry: boolean) => ({
  path,
  refused: '503',
  run: async (page: Page) => {
    await page.route('**/v1/connections', (route) => route.fulfill({ status: 503, json: { error: { message: 'Try later.' } } }))
    await page.reload()
    const drawer = await opened(page, 'GitHub')
    await drawer.getByRole('region', { name: 'Actions' }).waitFor()
    assert.doesNotMatch(await drawer.innerText(), /Not connected/)
    const again = drawer.getByRole('button', { name: 'Try again' })
    await again.waitFor()
    if (!retry) return
    await page.unroute('**/v1/connections')
    await again.click()
    await drawer.getByRole('region', { name: 'Your account' }).getByText('Only you, in Acme').waitFor()
    await drawer.getByRole('region', { name: "Acme's account" }).getByText('Shared by Acme').waitFor()
  },
})

export default {
  changed: changed(false),
  'changed-keyboard': changed(true),
  unread: unread(false),
  recovered: unread(true),
  none: { path, run: none },
  phone: { path, size: [390, 844], run: none },
  // Yours and the organization's stand apart, each with its owner.
  both: {
    path,
    run: async (page) => {
      const drawer = await opened(page, 'GitHub')
      await drawer.getByRole('region', { name: 'Your account' }).getByText('Only you, in Acme').waitFor()
      await drawer.getByRole('region', { name: "Acme's account" }).getByText('Shared by Acme').waitFor()
      assert.doesNotMatch(await drawer.innerText(), /Used by people without their own account/)
    },
  },
  // A key is saved for the person, not for the organization.
  key: {
    path,
    run: async (page) => {
      const drawer = await opened(page, 'Jira')
      await drawer.getByRole('button', { name: 'Connect your Jira account' }).click()
      const [site, email, token] = await drawer.getByRole('region', { name: 'Your account' }).getByRole('textbox').or(drawer.locator('input[type=password]')).all()
      await site!.fill('acme.atlassian.net')
      await email!.fill('sam@acme.com')
      await token!.fill('ATATT-1')
      const sent = page.waitForRequest((request) => request.method() === 'POST' && request.url().endsWith('/v1/connections/jira'))
      await drawer.getByRole('button', { name: 'Connect', exact: true }).click()
      assert.equal((await sent).postDataJSON().scope, 'user')
      await drawer.getByText('Only you, in Acme').waitFor()
    },
  },
  // Only the organization connects Slack, so there is nothing of one's own to add.
  organization: {
    path,
    run: async (page) => {
      const drawer = await opened(page, 'Slack')
      await drawer.getByRole('region', { name: "Acme's account" }).waitFor()
      assert.equal(await drawer.getByRole('region', { name: 'Your account' }).count(), 0)
      assert.doesNotMatch(await drawer.innerText(), /without their own account/)
    },
  },
} satisfies Shots
