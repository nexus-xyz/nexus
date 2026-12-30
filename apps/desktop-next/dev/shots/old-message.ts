import assert from 'node:assert/strict'
import often from './often'
import type { Shots } from './shots'

const previous = often['old-version']

export default {
  phone: {
    ...previous,
    size: [390, 844],
    run: async (page) => {
      await previous.run(page)
      const old = page.getByRole('note', { name: 'Version 1, replaced' })
      const message = old.getByText(/^People land on the home page/)
      const answer = old.getByText(/^The redirect lost its/)
      const bubble = (await message.boundingBox())!
      assert.ok(bubble.y + bubble.height < (await answer.boundingBox())!.y, 'the answer touches the message')
      assert.notEqual(await message.evaluate((node) => getComputedStyle(node).backgroundColor), 'rgba(0, 0, 0, 0)')
    },
  },
} satisfies Shots
