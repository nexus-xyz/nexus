import type { Shots } from './shots'

const says = (id: string, words: string): Shots[string] => ({
  world: 'free-plan',
  path: `/session/cs_free_${id}`,
  run: (page) => page.getByRole('alert').filter({ hasText: words }).waitFor(),
})
const phone = { size: [390, 844] } satisfies Shots[string]
const long = says('long', 'Start a new one, or continue tomorrow.')
const month = says('month', 'DeepSeek V4.1 Flash still works, slower.')

/** Each thing the Free plan does not cover: one notice, and what helps. */
export default {
  long,
  'long-phone': { ...long, ...phone },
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
  'month-phone': { ...month, ...phone },
  models: says('models', 'Pick DeepSeek V4.1 Flash or GLM-5.3.'),
  paused: says('paused', 'paused for everyone until Feb 1'),
  busy: says('busy', 'one session at a time'),
  day: says('day', "Today's free use is used up."),
} satisfies Shots
