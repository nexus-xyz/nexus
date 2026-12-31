import { touch } from './phone-composer'
import type { Shots } from './shots'

const says = (id: string, words: string): Shots[string] => ({
  world: 'free-plan',
  path: `/session/cs_free_${id}`,
  run: (page) => page.getByRole('alert').filter({ hasText: words }).waitFor(),
})
/** The same on a phone: narrow, and with a finger. */
const onPhone = (shot: Shots[string]): Shots[string] => ({ ...shot, size: [390, 844], run: async (page) => (await touch(page), await shot.run?.(page)) })
const long = says('long', 'Start a new one, or continue tomorrow.')
const month = says('month', 'DeepSeek V4.1 Flash still works, slower.')

/** Each thing the Free plan does not cover: one notice, and what helps. */
export default {
  long,
  'long-phone': onPhone(long),
  // The new session has the message that was not answered.
  fresh: {
    ...long,
    run: async (page) => {
      await page.getByRole('button', { name: 'Start new session' }).click()
      await page.getByText('Fix the login test').and(page.locator('[contenteditable] *, textarea')).first().waitFor()
      await page.waitForTimeout(500)
    },
  },
  month,
  'month-phone': onPhone(month),
  // One press changes the model and sends the message again.
  used: {
    ...month,
    run: async (page) => {
      await page.getByRole('button', { name: 'Use DeepSeek V4.1 Flash' }).click()
      await page.getByRole('alert').waitFor({ state: 'detached' })
      await page.waitForTimeout(500)
    },
  },
  // Picked in the list, the message goes again with one press.
  picked: {
    ...month,
    run: async (page) => {
      await page.getByRole('button', { name: 'Use DeepSeek V4.1 Flash' }).waitFor()
      if (await page.getByRole('button', { name: 'Try again' }).count()) throw new Error('Try again shows before a covered model is picked')
      await page.getByRole('button', { name: /Opus 5\.6/ }).last().click()
      await page.getByRole('combobox', { name: 'Search models' }).fill('DeepSeek')
      await page.getByRole('option', { name: /DeepSeek V4\.1 Flash/ }).first().click()
      await page.keyboard.press('Escape')
      await page.getByRole('button', { name: 'Try again' }).waitFor()
      await page.waitForTimeout(500)
    },
  },
  claude: says('claude', 'DeepSeek V4.1 Flash still works, slower.'),
  models: says('models', 'Use DeepSeek V4.1 Flash or GLM-5.3.'),
  'models-phone': onPhone(says('models', 'Use DeepSeek V4.1 Flash or GLM-5.3.')),
  'busy-phone': onPhone(says('busy', 'one session at a time')),
  'day-phone': onPhone(says('day', "Today's free use is used up.")),
  'paused-phone': onPhone(says('paused', 'paused for everyone until Feb 1')),
  paused: says('paused', 'paused for everyone until Feb 1'),
  busy: says('busy', 'one session at a time'),
  day: says('day', "Today's free use is used up."),
} satisfies Shots
