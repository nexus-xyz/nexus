import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Members: who is invited, who has not joined, and what each address got.

const members = '/settings?section=members'
const region = (page: Page, name: string | RegExp) => page.getByRole('region', { name })
const down = (page: Page) => region(page, /^Not joined yet/).scrollIntoViewIfNeeded()
const shown = async (page: Page) => {
  await region(page, /^Pending invitations/).waitFor()
  await region(page, /^Not joined yet/).waitFor()
}
/** Types addresses and presses Send. */
const invite = async (page: Page, emails: string) => {
  await page.getByLabel('Emails, separated by commas').fill(emails)
  await page.getByRole('button', { name: /^Send invites?$/ }).click()
}

export default {
  page: {
    world: 'invites',
    path: members,
    size: [1280, 1200],
    run: async (page) => {
      await shown(page)
      await down(page)
    },
  },
  narrow: {
    world: 'invites',
    path: members,
    size: [390, 1400],
    run: async (page) => {
      await shown(page)
      await down(page)
    },
  },
  // What the seats cost is said before anything is sent.
  seats: {
    world: 'invites',
    path: members,
    run: async (page) => {
      await shown(page)
      await invite(page, 'lee@example.com, noa@example.com, ana@example.com')
      await page.getByRole('dialog', { name: 'Add a seat to invite' }).waitFor()
    },
  },
  'invite-all': {
    world: 'invites',
    path: members,
    run: async (page) => {
      await shown(page)
      await page.getByRole('button', { name: 'Invite all (2)' }).click()
      await page.getByRole('dialog').getByText(/2 people join as members/).waitFor()
    },
  },
  // One address does not get through: it says so, and goes again alone.
  results: {
    world: 'invites',
    path: members,
    size: [1280, 1200],
    run: async (page) => {
      await shown(page)
      await invite(page, 'lee@example.com, sam@bounces.example, ana@example.com')
      await page.getByRole('dialog').getByRole('button', { name: /invite$/ }).click()
      const results = page.getByRole('status', { name: 'Invitations sent' })
      await results.getByRole('button', { name: 'Send again' }).waitFor()
      await page.getByRole('dialog').waitFor({ state: 'hidden' })
      const left = await page.getByLabel('Emails, separated by commas').inputValue()
      if (left !== 'sam@bounces.example') throw new Error(`The box holds "${left}", not only the address that was not sent`)
    },
  },
  remove: {
    world: 'invites',
    path: members,
    run: async (page) => {
      await shown(page)
      await page.getByRole('button', { name: 'Remove new@example.com' }).click()
      await page.getByRole('dialog').getByText('They leave 2 teams and this list.').waitFor()
    },
  },
  // A member reads who is here, and is offered nothing of this.
  member: {
    world: 'member',
    path: members,
    run: async (page) => {
      await page.getByText('Kim Park').first().waitFor()
      const people = page.getByRole('table', { name: 'People' })
      const email = people.getByText(/sam@example\.com · you/)
      if (await email.evaluate((el) => el.scrollWidth > el.clientWidth)) throw new Error('The current person’s address or label is clipped')
      const watch = people.getByRole('button', { name: 'Watch' })
      await watch.waitFor()
      if (await people.getByRole('columnheader', { name: 'Activity' }).isVisible()) {
        const activity = people.getByRole('cell', { name: /Running 2 agents/ })
        const text = await activity.getByText('Running 2 agents').boundingBox()
        const button = await watch.boundingBox()
        if (!text || !button || button.y >= text.y + text.height) throw new Error('Watch wrapped below the activity')
      }
      for (const name of [/^Invite/, /^Pending invitations/, /^Not joined/, 'Email domains']) if (await region(page, name).count()) throw new Error(`A member sees ${name}`)
    },
  },
  // Where the sign-in provider holds the invitations, nothing lists them.
  elsewhere: {
    refused: '409',
    world: 'default',
    path: members,
    size: [1280, 1200],
    run: async (page) => {
      await page.route('**/v1/orgs/invitations', (route) => (route.request().method() === 'GET' ? route.fulfill({ status: 409, json: { error: { code: 'use_nexus_ui', message: 'Clerk holds these' } } }) : route.continue()))
      await page.reload()
      await page.getByText("This server doesn't list its invitations here.").scrollIntoViewIfNeeded()
    },
  },
} satisfies Shots
