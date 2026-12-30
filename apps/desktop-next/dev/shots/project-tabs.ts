import assert from 'node:assert/strict'
import projects from './projects'
import type { Shots } from './shots'

export default {
  selected: {
    ...projects.instructions,
    size: [390, 844],
    run: async (page) => {
      await projects.instructions.run(page)
      const tab = page.getByRole('tab', { name: 'Instructions', selected: true })
      await tab.waitFor()
      assert.ok(
        await tab.evaluate((node) => {
          const view = node.parentElement!.getBoundingClientRect()
          const box = node.getBoundingClientRect()
          return box.left >= view.left && box.right <= view.right
        }),
        'the selected project tab is cut off',
      )
    },
  },
} satisfies Shots
