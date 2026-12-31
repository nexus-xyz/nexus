import { touch } from './phone-composer'
import type { Shots } from './shots'

export default {
  // A limit refused the call: one notice, and what helps.
  cloud: {
    world: 'over-limit',
    path: '/session/cs_off_cloud',
    run: async (page) => {
      await page.getByRole('button', { name: 'Pick a smaller model' }).waitFor()
      await page.getByText("Cloud sessions don't use this project's Claude settings").waitFor()
    },
  },
  'cloud-phone': { world: 'over-limit', path: '/session/cs_off_cloud', size: [390, 844], run: async (page) => (await touch(page), await page.getByRole('button', { name: 'Pick a smaller model' }).waitFor()) },
  // Its first button opens this session's models.
  pick: {
    world: 'over-limit',
    path: '/session/cs_off_cloud',
    run: async (page) => {
      await page.getByRole('button', { name: 'Pick a smaller model' }).click()
      await page.getByRole('dialog').waitFor()
      await page.waitForTimeout(500)
    },
  },
  trust: {
    world: 'over-limit',
    path: '/session/cs_off',
    run: async (page) => {
      await page.getByRole('button', { name: 'Trust project', exact: true }).click()
      await page.getByRole('group', { name: "Trust this project's Claude settings?" }).waitFor()
      await page.waitForTimeout(500)
    },
  },
} satisfies Shots
