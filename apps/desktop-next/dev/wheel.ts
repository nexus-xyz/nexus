import type { Page } from 'playwright-core'

/**
 * One turn of the wheel, up by `by` px, in the moment after the list moved its place for older rows and before the
 * browser tells the page of that move: both reach the page as one scroll. By hand it comes once in hundreds of times,
 * so this puts it there. Call it before the older rows come in. `body[data-wheeled]` says that it happened, and
 * how near to the end the page has put the list since, in px: a row that turns out taller can hide that it was sent back.
 */
export const wheelAsOlderRowsCome = (page: Page, by: number) =>
  page.evaluate((by) => {
    const { get, set } = Object.getOwnPropertyDescriptor(Element.prototype, 'scrollTop')!
    const { scrollTo } = Element.prototype
    /** Where the page last heard that each list stands. */
    const told = new WeakMap(Array.from(document.querySelectorAll('[role=log]')).map((view) => [view, view.scrollTop] as const))
    document.addEventListener('scroll', ({ target }) => target instanceof Element && void told.set(target, target.scrollTop), { passive: true, capture: true })
    const land = (view: Element) =>
      queueMicrotask(() => {
        const was = told.get(view)
        const { wheeled } = document.body.dataset
        const left = () => view.scrollHeight - view.scrollTop - view.clientHeight
        if (wheeled && view.role === 'log') document.body.dataset.wheeled = String(Math.min(Number(wheeled), Math.round(left())))
        // It stood at the end of the last part, and the rows above that came in.
        if (wheeled || view.role !== 'log' || !was || was < 5_000 || view.scrollTop < was + 2_000) return
        view.dispatchEvent(new WheelEvent('wheel', { deltaY: -by, bubbles: true }))
        set!.call(view, view.scrollTop - by)
        document.body.dataset.wheeled = String(Math.round(left()))
      })
    Element.prototype.scrollTo = function (this: Element, ...to: unknown[]) {
      Reflect.apply(scrollTo, this, to)
      land(this)
    }
    Object.defineProperty(Element.prototype, 'scrollTop', {
      configurable: true,
      get,
      set(this: Element, to: number) {
        set!.call(this, to)
        land(this)
      },
    })
  }, by)

/** How near to its end the page has put the list since then, in px. */
export const nearestSince = async (page: Page) => {
  await page.locator('body[data-wheeled]').waitFor({ timeout: 30_000 })
  await page.waitForTimeout(1_000)
  return Number(await page.evaluate(() => document.body.dataset.wheeled))
}
