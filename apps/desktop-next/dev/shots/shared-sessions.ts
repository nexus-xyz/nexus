import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Sessions that somebody shared, to read and to go on from.

const world = 'shared-sessions'
const at = (id: string) => `/library?tab=shared&open=${id}`
/** With its picture, which comes after the words. */
const pictured = (words: string) => async (page: Page) => {
  await page.getByText(words).first().waitFor()
  await page.getByRole('button', { name: 'Open sign-up.webp' }).waitFor()
}

export default {
  chat: { world, path: at('art_chat'), run: pictured('everybody waits for the mail server') },
  agent: { world, path: at('art_run'), run: pictured('goes to the queue after the reply') },
  outside: { world, path: at('art_out'), run: (page) => page.getByText('Pick the day last').waitFor() },
  phone: { world, path: at('art_chat'), size: [390, 844], run: pictured('everybody waits for the mail server') },
} satisfies Shots
