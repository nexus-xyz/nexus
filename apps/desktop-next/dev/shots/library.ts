import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Artifacts: 0, 3, 40 and 500 of them, and what a person does there.

const card = (page: Page, name: string) => page.getByRole('list', { name: 'Artifacts' }).getByRole('button', { name, exact: true })
const is = (what: string, found: unknown, wanted: unknown) => {
  if (found !== wanted) throw new Error(`${what}: ${String(found)}, not ${String(wanted)}`)
}
/** Until no card waits for its picture. */
const drawn = async (page: Page) => {
  await page.getByRole('list', { name: 'Artifacts' }).waitFor()
  await page.waitForFunction(() => {
    const all = Array.from(document.querySelectorAll('ul[aria-label="Artifacts"] [data-cover]'))
    return (all.length > 0 || !!document.querySelector('button[aria-label="List"][aria-pressed=true]')) && all.every((one) => one.getAttribute('data-cover') === 'there') && Array.from(document.images).every((one) => one.complete)
  })
}
const back = (page: Page) => page.keyboard.press('ControlOrMeta+[')
const top = (page: Page) => page.evaluate(() => document.querySelector('ul[aria-label="Artifacts"]')!.closest('.scroll-y')!.scrollTop)
const scroll = (page: Page, to: number) => page.evaluate((y) => document.querySelector('ul[aria-label="Artifacts"]')!.closest('.scroll-y')!.scrollTo(0, y), to)
const list = { gallery: false }
/** One of the pages has no picture, and the server says so with a 404. */
const at = (tab: string, extra: object = {}) => ({ world: 'gallery', refused: '404', path: `/library?tab=${tab}`, run: drawn, ...extra })
/** Opens one and comes back. */
const visit = async (page: Page, name: string) => {
  await card(page, name).click()
  await page.locator('iframe:not([aria-hidden=true])').waitFor()
  await page.getByRole('button', { name: 'Artifacts', exact: true }).last().click()
  await drawn(page)
}

export default {
  recent: { ...at('recent'), path: '/library' },
  /** What was open here is first, and says so. */
  opened: {
    ...at('org'),
    run: async (page) => {
      await drawn(page)
      await visit(page, 'Vier Tage in Lissabon: Reiseplan für das Teamtreffen')
      await page.evaluate(() => void (location.hash = '/library'))
      await page.getByText('Opened just now').waitFor()
      await drawn(page)
    },
  },
  yours: at('yours'),
  shared: {
    ...at('shared'),
    run: async (page) => {
      await drawn(page)
      const item = page.locator('li[data-index]').filter({ has: page.locator('p span.truncate') }).first()
      const by = item.locator('p span.truncate')
      const author = (await by.innerText()).replace(/^\s*·\s*/, '')
      const title = await item.locator('button[data-open]').getAttribute('title')
      if (!author || !title?.includes(author)) throw new Error('Include the full author in the card title')
    },
  },
  org: at('org'),
  list: at('yours', { settings: list }),
  wide: at('yours', { size: [1680, 1000] }),
  middle: { ...at('recent', { size: [860, 900] }), path: '/library' },
  narrow: { ...at('recent', { size: [430, 860] }), path: '/library' },
  'narrow-list': at('yours', { size: [430, 860], settings: list }),
  few: { world: 'gallery-few', path: '/library', run: drawn },
  /** Nothing of their own: the way to what the others made. */
  newcomer: {
    world: 'gallery-new',
    path: '/library',
    run: async (page) => {
      await page.getByRole('button', { name: "See your organization's" }).waitFor()
    },
  },
  none: { world: 'gallery-none', path: '/library', run: async (page) => { await page.getByText('Nothing here yet').waitFor() } },
  /** 500: few are in the page, and the place is there again after one was open. */
  many: {
    world: 'gallery-many',
    refused: '404',
    path: '/library?tab=org',
    run: async (page) => {
      await drawn(page)
      await scroll(page, 9000)
      await page.waitForTimeout(400)
      await drawn(page)
      const rows = await page.locator('ul[aria-label="Artifacts"] > li').count()
      if (rows > 24) throw new Error(`${rows} cards are in the page`)
      const before = await top(page)
      const one = page.locator('ul[aria-label="Artifacts"] > li [data-open]').nth(6)
      await one.evaluate((button) => (button as HTMLElement).focus({ preventScroll: true }))
      await page.keyboard.press('Enter')
      await page.getByRole('list', { name: 'Artifacts' }).waitFor({ state: 'detached' })
      await back(page)
      await drawn(page)
      is('place', await top(page), before)
    },
  },
  /**
   * How a fast scroll through 500 goes on a computer that is busy: the page gets a quarter of the processor. It prints
   * what it saw. With nothing beside it: `npm run shots library/speed`.
   */
  speed: {
    world: 'gallery-many',
    refused: '404',
    path: '/library?tab=org',
    run: async (page) => {
      await drawn(page)
      const slow = await page.context().newCDPSession(page)
      await slow.send('Emulation.setCPUThrottlingRate', { rate: 4 })
      await page.mouse.move(800, 600)
      for (const [way, by] of [['down', 180], ['back up', -180], ['down again', 180]] as const) {
        // As text: the tool that runs this puts a helper of its own into functions.
        await page.evaluate(`(() => {
          const seen = (window.seen = { frames: [], long: [], on: true })
          new PerformanceObserver((all) => seen.on && seen.long.push(...all.getEntries().map((one) => one.duration))).observe({ type: 'longtask' })
          let last = performance.now()
          const next = () => {
            const now = performance.now()
            seen.frames.push(now - last)
            last = now
            if (seen.on) requestAnimationFrame(next)
          }
          requestAnimationFrame(next)
        })()`)
        for (let n = 0; n < 90; n++) {
          await page.mouse.wheel(0, by)
          await page.waitForTimeout(16)
        }
        const { frames, long } = await page.evaluate<{ frames: number[]; long: number[] }>('Object.assign(window.seen, { on: false })')
        const sorted = frames.sort((x, y) => x - y)
        const part = (p: number) => Math.round(sorted[Math.floor(sorted.length * p)]!)
        console.log(`500 artifacts, ${way}: ${frames.length} frames, middle ${part(0.5)} ms, p95 ${part(0.95)} ms, longest ${part(0.999)} ms; ${long.length} stops over 50 ms, ${Math.round(long.reduce((x, y) => x + y, 0))} ms in all`)
        // What is in view gets its pictures: the way back is over cards that have them.
        await page.waitForTimeout(1_500)
      }
      await slow.send('Emulation.setCPUThrottlingRate', { rate: 1 })
      await drawn(page)
    },
  },
  /** No card is plain while the theme changes: the old picture stays until the new one is there. */
  theme: at('org', {
    run: async (page: Page) => {
      await drawn(page)
      await page.evaluate(`(() => {
        window.covers = new Set()
        const next = () => { document.querySelectorAll('[data-cover]').forEach((one) => window.covers.add(one.getAttribute('data-cover'))); requestAnimationFrame(next) }
        next()
      })()`)
      await page.emulateMedia({ colorScheme: 'dark' })
      await page.waitForFunction(() => (window as unknown as { covers: Set<string> }).covers.has('old'))
      await drawn(page)
      const seen = await page.evaluate(() => [...(window as unknown as { covers: Set<string> }).covers].sort().join(' '))
      is('covers in a change of theme', seen, 'old there')
      await page.emulateMedia({ colorScheme: 'light' })
      await page.waitForTimeout(300)
      await drawn(page)
    },
  }),
  /** A picture has the pixels of its place on the screen, and is made again on a screen of another scale. */
  sharp: at('yours', {
    run: async (page: Page) => {
      const right = async (scale: number) => {
        await page.waitForFunction((by) => devicePixelRatio === by, scale)
        await page.waitForTimeout(300)
        await drawn(page)
        const off = await page.evaluate((by) => Array.from(document.querySelectorAll<HTMLImageElement>('[data-cover] img[src^="data:image/png"]')).filter((one) => one.naturalWidth !== one.clientWidth * by || one.naturalHeight !== one.clientHeight * by).map((one) => `${one.naturalWidth}x${one.naturalHeight} for ${one.clientWidth}x${one.clientHeight}`), scale)
        if (off.length) throw new Error(`At ${scale}x: ${off.join(', ')}`)
      }
      await drawn(page)
      const screen = await page.context().newCDPSession(page)
      for (const scale of [2, 1]) {
        await screen.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: scale, mobile: false })
        // This browser changes the scale and does not say so. A real window does (tried in Electron with the zoom).
        await page.evaluate(() => dispatchEvent(new Event('resize')))
        await right(scale)
      }
    },
  }),
  /** A computer that falls behind: cards that a fast scroll passes are plain, with their name and size, and only until it slows down. */
  rush: {
    world: 'gallery-many',
    refused: '404',
    path: '/library?tab=org',
    run: async (page) => {
      await drawn(page)
      const slow = await page.context().newCDPSession(page)
      await slow.send('Emulation.setCPUThrottlingRate', { rate: 6 })
      await page.mouse.move(800, 600)
      await page.evaluate(`(() => {
        const list = document.querySelector('ul[aria-label="Artifacts"]')
        const seen = (window.rush = { plain: 0, wrong: [], on: true, wheel: 0, whole: 0, pictures: 0 })
        const whole = new WeakSet()
        addEventListener('wheel', () => { seen.wheel = performance.now(); seen.whole = seen.pictures = 0 }, { capture: true, passive: true })
        const size = list.firstElementChild.offsetWidth + 'x' + list.firstElementChild.offsetHeight
        const next = () => {
          const cards = [...list.children]
          const plain = cards.filter((one) => one.firstElementChild.dataset.cover === 'waits')
          seen.plain = Math.max(seen.plain, plain.length)
          for (const one of cards) {
            if (!one.querySelector('[data-open]').textContent) seen.wrong.push('no name')
            if (one.offsetWidth + 'x' + one.offsetHeight !== size) seen.wrong.push('another size')
            if (!plain.includes(one)) whole.add(one)
            else if (whole.has(one)) seen.wrong.push('plain again')
          }
          const now = performance.now()
          if (!plain.length) seen.whole ||= now
          if (!list.querySelector('[data-cover="waits"]')) seen.pictures ||= now
          if (seen.on) requestAnimationFrame(next)
        }
        next()
      })()`)
      for (const way of [180, -180]) {
        for (let n = 0; n < 70; n++) {
          await page.mouse.wheel(0, way)
          await page.waitForTimeout(16)
        }
        await page.waitForFunction('window.rush.pictures')
        const { plain, wrong, whole, pictures, wheel } = await page.evaluate<{ plain: number; wrong: string[]; whole: number; pictures: number; wheel: number }>('window.rush')
        console.log(`A rush, ${way > 0 ? 'down' : 'back up'}: ${plain} plain cards at the most, whole ${Math.round(whole - wheel)} ms after the last move, with their pictures ${Math.round(pictures - wheel)} ms`)
        is('what is wrong with a plain card', [...new Set(wrong)].join(', '), '')
        if (whole - wheel > 1_000) throw new Error('Cards stay plain for too long')
      }
      await page.evaluate('void (window.rush.on = false)')
      await slow.send('Emulation.setCPUThrottlingRate', { rate: 1 })
      await drawn(page)
    },
  },
  /** A search in Recent finds what is in none of its rows, from the last part of a list. */
  search: {
    world: 'gallery-many',
    refused: '404',
    path: '/library',
    run: async (page) => {
      await page.getByRole('textbox', { name: 'Search artifacts' }).fill('security part 15')
      await card(page, 'Security review of the import step, part 15').waitFor()
      await drawn(page)
    },
  },
  'no-match': at('shared', { run: async (page: Page) => { await page.getByRole('textbox', { name: 'Search artifacts' }).fill('budget'); await page.getByRole('button', { name: 'Search everywhere' }).waitFor() } }),
  types: at('yours', { run: async (page: Page) => { await drawn(page); await page.getByRole('combobox', { name: 'Type' }).click(); await page.getByRole('option', { name: 'Whiteboards' }).waitFor() } }),
  public: at('yours', { run: async (page: Page) => { await page.getByRole('combobox', { name: 'Access' }).click(); await page.getByRole('option', { name: 'Public' }).click(); await card(page, 'Launch plan').waitFor({ state: 'detached' }); await drawn(page) } }),
  new: at('yours', { run: async (page: Page) => { await drawn(page); await page.getByRole('button', { name: 'New', exact: true }).click(); await page.getByRole('menuitem', { name: 'Whiteboard' }).waitFor() } }),
  /** A tile puts words in the message box, and sends nothing. Another tile takes their place. */
  make: {
    ...at('recent'),
    path: '/library',
    run: async (page) => {
      await page.getByRole('region', { name: 'Make something new' }).getByRole('button', { name: 'Doc' }).click()
      await page.getByText('Write a doc about').waitFor()
      await back(page)
      await page.getByRole('region', { name: 'Make something new' }).getByRole('button', { name: 'Slides' }).click()
      await page.getByText('Make slides about').waitFor()
      is('words of the first tile', await page.getByText('Write a doc about').count(), 0)
    },
  },
  keyboard: at('yours', {
    run: async (page: Page) => {
      await drawn(page)
      await card(page, 'Spend dashboard').focus()
      for (const key of ['ArrowRight', 'ArrowDown', 'ArrowLeft', 'End', 'Home', 'ArrowDown']) {
        await page.keyboard.press(key)
        await page.waitForTimeout(120)
      }
      is('card', await page.evaluate(() => document.activeElement?.closest('[data-index]')?.getAttribute('data-index')), '3')
      await drawn(page)
    },
  }),
  menu: at('yours', { run: async (page: Page) => { await drawn(page); await page.getByRole('button', { name: 'Actions for Launch plan', exact: true }).click(); await page.getByRole('menuitem', { name: 'Share…' }).waitFor() } }),
  /** The lists take their time. */
  slow: {
    ...at('recent'),
    path: '/library',
    run: async (page) => {
      await page.route(/\/v1\/pages\?/, () => {})
      await page.reload()
      await page.getByRole('status', { name: 'Loading your artifacts' }).waitFor()
      await page.waitForTimeout(500)
    },
  },
  /** The pictures take their time: the cards are there, and quiet. */
  'pictures-slow': { ...at('org'), run: async (page) => { await page.route(/\/(poster|source)$/, () => {}); await page.reload(); await page.getByRole('list', { name: 'Artifacts' }).waitFor(); await page.waitForTimeout(600) } },
  /** No picture comes: each card has the drawing of its kind. */
  'pictures-failed': { ...at('org'), refused: '404', run: async (page) => { await page.route(/\/(poster|source)$/, (route) => route.fulfill({ status: 404, json: { error: { code: 'poster_unavailable', message: 'No picture.' } } })); await page.reload(); await drawn(page) } },
  /** A server that makes no pictures: each page draws its own, and none stays open for it. */
  'pictures-own': {
    ...at('org'),
    refused: '503',
    run: async (page) => {
      await page.route(/\/poster$/, (route) => route.fulfill({ status: 503, json: { error: { code: 'poster_not_configured', message: 'No pictures here.' } } }))
      await page.reload()
      await drawn(page)
      is('pages without a picture', await page.locator('ul[aria-label="Artifacts"] [data-cover] svg[viewBox="0 0 160 100"]').count(), 0)
      is('pages that are still open', await page.locator('iframe').count(), 0)
    },
  },
  /** The first part came, and the older ones did not. */
  'older-failed': { world: 'gallery-many', path: '/library?tab=org', refused: 'the server responded with a status of', run: async (page) => { await page.route(/cursor=/, (route) => route.fulfill({ status: 500, json: { error: { message: 'Not now.' } } })); await page.reload(); await drawn(page); await page.getByText("Older artifacts didn't load.").waitFor({ timeout: 15_000 }); await scroll(page, 99_999); await page.waitForTimeout(500); await drawn(page) } },
} satisfies Shots
