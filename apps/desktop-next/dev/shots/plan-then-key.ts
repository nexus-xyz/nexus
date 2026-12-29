import type { Shots } from './shots'

export default {
  session: {
    world: 'plan-then-key',
    path: '/session/cs_key',
    run: async (page) => {
      await page.getByText("Your organization's key pays until").waitFor()
      await page.getByText('Your Claude plan pays again.').waitFor()
      // The session did not stop, so nothing asks the person to do anything.
      await page.getByText('is used up, so this session waits').waitFor({ state: 'detached' })
    },
  },
} satisfies Shots
