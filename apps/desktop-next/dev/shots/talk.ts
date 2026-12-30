import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const say = async (page: Page, words: string) => {
  await page.getByText('All 48 tests pass.').waitFor()
  await page.locator('main textarea:not([inert] *)').fill(words)
  await page.locator('main textarea:not([inert] *)').press('Enter')
}

const table = async (page: Page) => {
  await say(page, 'a table please')
  await page.getByText('Done.', { exact: true }).waitFor()
}

export default {
  table: { path: '/session/cs_login', run: table },
  'table-narrow': { path: '/session/cs_login', size: [640, 700], run: table },
  plan: {
    path: '/session/cs_login',
    run: async (page) => {
      await say(page, 'make a plan')
      await page.getByRole('group', { name: /has a plan/ }).waitFor()
    },
  },
  'plan-narrow': {
    path: '/session/cs_login',
    size: [640, 700],
    run: async (page) => {
      await say(page, 'make a plan')
      await page.getByRole('group', { name: /has a plan/ }).waitFor()
    },
  },
  unreachable: {
    path: '/session/cs_login',
    run: async (page) => {
      await say(page, 'unreachable please')
      await page.getByRole('button', { name: 'Show details' }).click()
    },
  },
  answered: {
    path: '/session/cs_login',
    run: async (page) => {
      await say(page, 'a question please')
      const card = page.getByRole('group', { name: /has a question/ })
      await card.getByRole('radio', { name: /Yes, for now/ }).click()
      await card.getByRole('button', { name: 'Submit answer' }).click()
      await card.waitFor({ state: 'detached' })
      await page.getByText('Tell me if you want the same change in the tests.').waitFor()
    },
  },
  // Not a picture to look at: it fails where the cursor is not in the message box afterwards (app/typing.ts).
  cursor: {
    path: '/session/cs_login',
    run: async (page) => {
      const box = page.locator('main textarea[data-composer]:not([inert] *)').first()
      const inBox = async (after: string) => {
        await page.waitForFunction(() => document.activeElement?.matches('main textarea[data-composer]:not([inert] *)'), undefined, { timeout: 4_000 }).catch(() => {
          throw new Error(`The cursor is not in the message box after ${after}.`)
        })
      }
      await say(page, 'permission please')
      await page.getByRole('button', { name: /^Allow( Ctrl.*)?$/ }).waitFor()
      // A card takes no click in its first moment (ui/Card.tsx).
      await page.waitForTimeout(800)
      await page.getByRole('button', { name: /^Allow( Ctrl.*)?$/ }).click()
      await inBox('Allow')
      await page.getByRole('button', { name: /^Allow( Ctrl.*)?$/ }).waitFor({ state: 'detached' })
      await page.getByText('Tell me if you want the same change in the tests.').waitFor()
      await say(page, 'a question please')
      await page.getByRole('radio', { name: /Yes, for now/ }).click()
      await page.getByRole('button', { name: 'Submit answer' }).click()
      await inBox('an answer')
      await page.keyboard.press('Control+k')
      await page.getByRole('dialog').waitFor()
      await page.keyboard.press('Escape')
      await inBox('Escape in the palette')
      await page.keyboard.press('F2')
      await page.getByRole('textbox', { name: 'Session title' }).press('Enter')
      await inBox('a rename')
      await page.keyboard.press('Control+Shift+D')
      await page.keyboard.press('Control+Shift+D')
      await inBox('Changes, shown and hidden')
      await box.fill('/side')
      await box.press('Enter')
      await page.waitForFunction(() => document.activeElement?.matches('[data-composer]') && !!document.activeElement.closest('[data-drop-zone]'), undefined, { timeout: 8_000 }).catch(() => {
        throw new Error('The cursor is not in the box of the side chat that opened.')
      })
    },
  },
} satisfies Shots
