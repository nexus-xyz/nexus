import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The app for somebody who has no Nexus account. Each state but the two that sign in also fails when a call goes to Nexus.

const card = (page: Page, name: RegExp) => page.getByRole('region', { name })
const none = { world: 'no-account', search: '&none', alone: true } as const
/** Until they sign in, which is what these do. */
const joins = { ...none, alone: undefined }
const model = (page: Page) => page.getByRole('button', { name: /Opus 5\.6/ }).first()
const box = (page: Page) => page.getByRole('textbox', { name: /message/i }).or(page.locator('textarea[data-composer]')).first()
const cloud = async (page: Page) => {
  await model(page).waitFor()
  await page.getByRole('button', { name: /^(Local|Worktree)$/ }).click()
  await page.getByRole('menuitemcheckbox', { name: /Cloud/ }).click()
  await card(page, /use cloud/).waitFor()
}

export default {
  home: { ...none, run: (page) => model(page).waitFor() },
  first: { world: 'no-account-new', search: '&none', alone: true, run: (page) => page.getByRole('button', { name: 'Connect it' }).waitFor() },
  place: {
    ...none,
    run: async (page) => {
      await model(page).waitFor()
      await page.getByRole('button', { name: /^(Local|Worktree)$/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /Cloud/ }).waitFor()
    },
  },
  cloud: { ...none, run: cloud },
  narrow: { ...none, size: [720, 640], run: cloud },
  code: {
    ...joins,
    run: async (page) => {
      await page.evaluate('window.open = () => null')
      await cloud(page)
      await page.getByRole('button', { name: 'Sign up' }).click()
      await page.getByText('Finish in your browser').waitFor()
      if (!(await card(page, /use cloud/).evaluate((el) => el.contains(document.activeElement)))) throw new Error('Keep focus in the sign-in card')
    },
  },
  // The same words go on after the sign-in, and the app is open all the while.
  joined: {
    ...joins,
    run: async (page) => {
      await page.evaluate('window.open = () => null')
      await model(page).waitFor()
      await box(page).fill('Make the footer smaller')
      await page.waitForTimeout(700)
      await cloud(page)
      await page.getByRole('button', { name: 'Sign up' }).click()
      await page.getByRole('button', { name: /^Sam Example/ }).waitFor()
      await page.waitForFunction(() => document.querySelector<HTMLTextAreaElement>('[data-view]:not([inert]) textarea')?.value === 'Make the footer smaller')
    },
  },
  'sign-in': {
    ...none,
    run: async (page) => {
      await model(page).waitFor()
      const sidebar = page.getByRole('button', { name: 'Show sidebar' })
      if (await sidebar.isVisible()) await sidebar.click()
      await page.getByRole('button', { name: 'Sign in', exact: true }).click()
      const buttons = card(page, /without an account/).getByRole('button')
      if ((await buttons.first().innerText()) !== 'Sign in') throw new Error('Sign in comes before Not now')
      await buttons.first().press('Tab')
      if (!(await buttons.last().evaluate((el) => el === document.activeElement))) throw new Error('Tab goes to Not now')
    },
  },
  models: {
    ...none,
    run: async (page) => {
      await model(page).click()
      await page.getByRole('tab', { name: /^Nexus/ }).click()
      await card(page, /provider key/).waitFor()
    },
  },
  picker: { ...none, run: async (page) => (await model(page).click(), await page.getByRole('option', { name: /Sonnet 5\.6/ }).first().waitFor()) },
  channels: { ...none, run: async (page) => (await page.getByRole('tab', { name: 'Channels' }).click(), await card(page, /channels/).waitFor()) },
  artifacts: { ...none, run: async (page) => (await page.getByRole('tab', { name: 'Artifacts' }).click(), await card(page, /artifacts/).waitFor()) },
  dictate: { ...none, run: async (page) => (await page.getByRole('button', { name: 'Dictate' }).click(), await card(page, /dictate/).waitFor()) },
  session: { ...none, path: '/session/cs_login', run: (page) => page.getByText('All 48 tests pass').waitFor() },
  settings: { ...none, path: '/settings?section=appearance', run: (page) => page.getByRole('heading', { name: 'Appearance' }).first().waitFor() },
  agents: { world: 'no-account-new', search: '&none', alone: true, path: '/settings?section=agents', run: (page) => page.getByRole('button', { name: 'Connect Claude' }).waitFor() },
  account: {
    ...none,
    path: '/settings?section=account',
    run: async (page) => {
      await card(page, /without an account/).waitFor()
      if (await page.getByText('Public profile', { exact: true }).count()) throw new Error('Only list the profile after sign-in')
    },
  },
  locked: {
    ...none,
    path: '/settings?section=instructions',
    run: async (page) => {
      await card(page, /needs a Nexus account/).waitFor()
      const nav = page.getByRole('navigation', { name: 'Settings' })
      if (await nav.isVisible()) {
        const row = nav.getByRole('button', { name: 'Instructions Sign in' })
        if (await row.evaluate((el) => getComputedStyle(el).opacity !== '1')) throw new Error('Keep Sign in at full contrast')
      }
    },
  },
  // Every page of the settings, one after the other.
  crawl: {
    ...none,
    path: '/settings?section=appearance',
    run: async (page) => {
      const list = page.getByRole('navigation', { name: 'Settings' })
      const pages = list.getByRole('button')
      for (let at = 0; at < (await pages.count()); at++) {
        const name = await pages.nth(at).textContent()
        await pages.nth(at).click()
        await page.waitForTimeout(250)
        const bad = await page.getByText(/Couldn.t|needs a Nexus account\.|stopped working|Loading/).allTextContents()
        if (bad.length) throw new Error(`${name}: ${bad.join(' | ')}`)
      }
    },
  },
} satisfies Shots
