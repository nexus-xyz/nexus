import type { Shots } from './shots'

export default {
  home: { run: (page) => page.getByRole('button', { name: /website/ }).first().waitFor() },
  'home-narrow': { size: [900, 640], settings: { sidebar: false }, run: (page) => page.getByText('Pick up where you left off').waitFor() },
  empty: { world: 'empty', run: (page) => page.getByRole('button', { name: 'Open a folder' }).waitFor() },
  'signed-out': { world: 'signed-out', run: (page) => page.getByText('Sign in to Nexus').waitFor() },
  palette: {
    run: async (page) => {
      await page.getByRole('button', { name: 'Search', exact: true }).first().click()
      await page.getByRole('option').first().waitFor()
    },
  },
  'model-menu': {
    run: async (page) => {
      await page.getByRole('button', { name: /opus/i }).click()
      await page.getByRole('option').first().waitFor()
    },
  },
  appearance: { path: '/settings?section=appearance', run: (page) => page.getByRole('switch', { name: 'Sounds' }).waitFor() },
  account: { path: '/settings?section=account', run: (page) => page.getByText('sam@example.com').waitFor() },
} satisfies Shots
