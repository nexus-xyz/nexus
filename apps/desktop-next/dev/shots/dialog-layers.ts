import assert from 'node:assert/strict'
import settings from './settings'
import type { Shots } from './shots'

const stacked = settings['disconnect-shared']
const call = settings['usage-drill']

export default {
  stacked: {
    ...stacked,
    run: async (page) => {
      await stacked.run(page)
      const dialog = page.getByRole('dialog').last()
      const shade = await dialog.evaluate((node) => {
        const behind = node.previousElementSibling!
        const sheet = document.querySelector('[role="dialog"]')!
        const level = Number(getComputedStyle(behind).zIndex)
        return sheet !== node && level >= Number(getComputedStyle(sheet).zIndex) && level <= Number(getComputedStyle(node).zIndex)
      })
      assert.ok(shade, 'the shade must cover the sheet behind the dialog')
    },
  },
  actions: {
    ...call,
    run: async (page) => {
      await call.run(page)
      const first = page.getByRole('button', { name: 'All calls of this session' })
      assert.ok(
        await first.evaluate((button) => {
          const footer = button.parentElement!
          return button.getBoundingClientRect().left >= footer.getBoundingClientRect().left + parseFloat(getComputedStyle(footer).paddingLeft)
        }),
        'the first button spills into the footer padding',
      )
    },
  },
} satisfies Shots
