import limits from './nexus-goes-on'
import safety from './safety'
import type { Shots } from './shots'

export default {
  off: limits.off,
  chat: {
    ...safety['cloud-reads-chat'],
    run: async (page) => {
      await safety['cloud-reads-chat'].run(page)
      await page.getByText('Searched the web', { exact: true }).waitFor({ timeout: 4000 })
    },
  },
} satisfies Shots
