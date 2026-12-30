import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import messages from './messages'
import rail from './rail'
import type { Shots } from './shots'

async function dots(page: Page) {
  const track = page.getByRole('group', { name: 'Your messages' })
  const rest = track.locator('button:not([aria-current]) span').first()
  await rest.waitFor()
  await page.mouse.move(0, 0)
  await page.waitForTimeout(400)
  assert.ok(
    await rest.evaluate((dot) => {
      const probe = document.createElement('span')
      probe.style.backgroundColor = 'var(--color-track)'
      dot.append(probe)
      const matches = getComputedStyle(dot).backgroundColor === getComputedStyle(probe).backgroundColor
      probe.remove()
      return matches
    }),
    'the resting dots use the track colour',
  )
}

export default {
  editor: {
    ...rail.ide,
    run: async (page) => {
      await rail.ide.run!(page)
      await page.setViewportSize({ width: 390, height: 844 })
      const options = page.getByRole('button', { name: 'Session options' })
      await options.waitFor()
      await page.waitForTimeout(500)
      const header = page.locator('header').filter({ has: options })
      const title = (await header.locator('h1').boundingBox())!
      const buttons = await header.locator('button:visible').evaluateAll((nodes) => nodes.map((node) => node.getBoundingClientRect().right))
      assert.ok(buttons.every((right) => right <= 390))
      assert.ok(title.y >= 40, 'the title needs its own row below the tools')
      await options.click({ trial: true })
    },
  },
  rail: {
    ...messages.rail,
    run: async (page) => {
      await messages.rail.run(page)
      await dots(page)
    },
  },
  stopped: {
    ...messages.stopped,
    run: async (page) => {
      await messages.stopped.run(page)
      await dots(page)
    },
  },
} satisfies Shots
