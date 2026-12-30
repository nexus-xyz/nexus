import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const tray = (page: Page) => page.getByRole('region', { name: 'Commands for you to run' })

/** Try the button as the commands come back into view, then use it once the row has settled. */
function review(all: boolean, key: boolean) {
  return {
    world: 'workbench',
    path: all ? '/session/cs_asks' : '/session/cs_bench',
    run: async (page: Page) => {
      const list = tray(page)
      if (all) await list.getByRole('button', { name: 'Review' }).click()
      const toggle = list.getByRole('button', { name: /approval to run/ })
      const name = all ? 'Run all' : 'Run'
      const run = list.getByRole('button', { name, exact: true })
      await run.waitFor()
      await toggle.click()
      await page.waitForTimeout(700)
      const held = await toggle.evaluate(
        (button, { name, key }) =>
          new Promise<boolean>((resolve) => {
            const list = button.closest('section')!
            const watch = new MutationObserver(() => {
              const run = Array.from(list.querySelectorAll('button')).find((node) => node.textContent === name)
              if (!run || !run.offsetWidth) return
              watch.disconnect()
              if (key) {
                run.focus()
                resolve(!run.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })))
              } else {
                run.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }))
                resolve(true)
              }
            })
            watch.observe(list, { attributes: true, childList: true, subtree: true })
            button.dispatchEvent(new MouseEvent('click', { bubbles: true }))
          }),
        { name, key },
      )
      assert.ok(held, 'Enter waits for the row to settle')
      await page.waitForTimeout(700)
      assert.ok(await run.isVisible(), 'the command still waits for a click')
      if (key) await run.press('Enter')
      else await run.click()
      await list.waitFor({ state: 'detached' })
    },
  }
}

export default {
  click: review(false, false),
  enter: review(false, true),
  batch: review(true, false),
  keys: review(true, true),
} satisfies Shots
