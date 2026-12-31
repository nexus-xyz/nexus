import { mkdir, writeFile } from 'node:fs/promises'
import type { BrowserContext, Page, WebSocketRoute } from 'playwright-core'
import { openBrowser } from './browser'
import { startFake } from './fake/server'
import { buildPage } from './page'
import { nearestSince, wheelAsOlderRowsCome } from './wheel'

// `npm run long`: a long session opens with its last part, and the older parts come in above. The real page on the fake,
// with a wheel that turns, an answer that streams, pictures and open rows, on a slow line and on one that breaks.
// `npm run long wheel` runs those with the word in their name. `PAGE=<folder>` takes a page that is built already, and
// `GLIDES=1` scrolls as real browsers do: a turn of the wheel glides instead of jumping.

type Frame = { id?: number; call?: string; args?: { session?: string; after?: number }; event?: string }

/** The line between the page and its servers. */
class Line {
  readonly calls: Frame[] = []
  /** Reads of older parts wait here while it is on. */
  held: (() => void)[] | undefined
  /** ms and megabits a second, one way. */
  slow: { ms: number; mbit: number } | undefined
  readonly #open = new Set<WebSocketRoute>()
  /** Where each session's own watch begins, at each server: a page that just loaded asks two. */
  readonly #seen = new Map<string, number>()
  refuses = false
  #heard = 0
  hold = () => void (this.held = [])
  release() {
    const all = this.held ?? []
    this.held = undefined
    for (const go of all) go()
  }
  /** Until the servers have said nothing for a while. */
  async quiet() {
    while (performance.now() - this.#heard < 700) await new Promise((done) => setTimeout(done, 100))
  }
  parts = () => this.calls.filter(({ call }) => call === 'watchSession').length
  async drop() {
    await Promise.all([...this.#open].map((page) => page.close({ code: 1012 })))
  }
  /** Frames keep their order: each leaves after the one before it. */
  #queue() {
    let free = 0
    let last: Promise<void> = Promise.resolve()
    return (size: number, go: () => void) => {
      if (!this.slow) return void (last = last.then(go))
      free = Math.max(free, performance.now()) + size / (this.slow.mbit * 125)
      const at = free + this.slow.ms
      last = last.then(() => new Promise<void>((done) => setTimeout(done, Math.max(0, at - performance.now())))).then(go)
    }
  }
  async between(context: BrowserContext) {
    await context.routeWebSocket(/\/(v1\/core|engine)$/, (page) => {
      this.#open.add(page)
      const far = page.connectToServer()
      const [up, down] = [this.#queue(), this.#queue()]
      page.onMessage((message) => {
        const frame = JSON.parse(String(message)) as Frame
        if (frame.call) this.calls.push(frame)
        // The first watch of a session reads its last part, and the page may read that ahead. What begins before it is an older part.
        const { session = '', after = 0 } = frame.args ?? {}
        const key = `${page.url()} ${session}`
        const older = frame.call === 'watchSession' && after < (this.#seen.get(key) ?? 0)
        if (frame.call === 'watchSession' && !this.#seen.has(key)) this.#seen.set(key, after)
        if (older && this.refuses) return page.send(JSON.stringify({ id: frame.id, error: { type: 'invalid_request_error', code: 'not_now', message: 'Not now.' } }))
        const go = () => up(String(message).length, () => far.send(message))
        if (older && this.held) this.held.push(go)
        else go()
      })
      far.onMessage((message) => {
        this.#heard = performance.now()
        down(String(message).length, () => page.send(message))
      })
      page.onClose(() => {
        this.#open.delete(page)
        void far.close()
      })
    })
  }
}

function is(what: string, got: unknown, want: unknown) {
  if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: ${JSON.stringify(got)}, not ${JSON.stringify(want)}`)
}
const under = (what: string, got: number, most: number) => {
  if (!(got <= most)) throw new Error(`${what}: ${got}, over ${most}`)
}
const log = (page: Page) => page.locator('[role=log]:not([inert] *)')
const box = (page: Page) => page.locator('main textarea[data-composer]:not([inert] *)')
const atTop = (page: Page) => page.waitForFunction(() => window.watched!.view().scrollTop === 0 && window.watched!.view().textContent.includes('Step 1:'))

interface Watched {
  view(): HTMLElement
  /** The row that a person reads, and where it is on the screen. */
  row(): { key: string; top: number } | undefined
  frames: number
  /** px of the largest hole between rows that a frame showed. */
  hole: number
  /** Frames at the very top of what is here, while the session has more above. */
  waits: number
  /** px that a row went on the screen, in each frame. Up in the session is positive. */
  moves: number[]
  worst: number
}
declare global {
  interface Window {
    watched?: Watched
  }
}
/** Looks at every frame from now on. A row is known by its words, for its place in the list changes. */
const watch = (page: Page) =>
  page.evaluate(() => {
    const view = () => Array.from(document.querySelectorAll<HTMLElement>('[role=log]')).find((one) => !one.closest('[inert]'))!
// Words that are in every turn name no row.
    const words = (row: Element) => (/(Step|odule|END)[ -]\d/.test(row.textContent) ? row.textContent : '')
    const rows = () => {
      const area = view().getBoundingClientRect()
      return { area, all: Array.from(view().querySelectorAll('[data-index]')).map((row) => ({ key: words(row), at: row.getBoundingClientRect() })).filter(({ at }) => at.bottom > area.top && at.top < area.bottom).sort((a, b) => a.at.top - b.at.top) }
    }
    const now: Watched = { view, row: () => rows().all.map(({ key, at }) => ({ key, top: at.top }))[1], frames: 0, hole: 0, waits: 0, moves: [], worst: 0 }
    window.watched = now
    let was = new Map<string, number>()
    let last = performance.now()
    const look = () => {
      const { area, all } = rows()
      let end = area.top
      for (const { at } of all) {
        if (view().scrollTop > 30) now.hole = Math.max(now.hole, at.top - end)
        end = Math.max(end, at.bottom)
      }
      if (view().scrollHeight - view().scrollTop - view().clientHeight > 30) now.hole = Math.max(now.hole, area.bottom - end)
      const same = all.find(({ key }) => key && was.has(key))
      if (same) now.moves.push(Math.round(same.at.top - was.get(same.key)!))
      if (view().scrollTop <= 1 && !view().textContent.includes('Step 1:')) now.waits++
      was = new Map(all.map(({ key, at }) => [key, at.top]))
      now.worst = Math.max(now.worst, performance.now() - last)
      last = performance.now()
      now.frames++
      requestAnimationFrame(after)
    }
    // After the frame is drawn: before that, rows that are new in it do not have their real height yet.
    const drawn = new MessageChannel()
    drawn.port1.onmessage = look
    const after = () => drawn.port2.postMessage(0)
    requestAnimationFrame(after)
  })
const seen = (page: Page) =>
  page.evaluate(() => {
    const { frames, hole, waits, moves, worst } = window.watched!
    return { frames, compared: moves.length, hole: Math.round(hole), waits, down: Math.max(0, ...moves), up: -Math.min(0, ...moves), worst: Math.round(worst) }
  })
const fresh = (page: Page) => page.evaluate(() => void Object.assign(window.watched!, { frames: 0, hole: 0, waits: 0, moves: [], worst: 0 }))
/** Turns the wheel until `times`, or for 25 s: on a busy computer each turn waits for a frame. */
async function wheel(page: Page, by: number, times: number, every = 16) {
  const end = performance.now() + 25_000
  const area = (await log(page).boundingBox())!
  await page.mouse.move(area.x + area.width / 2, area.y + area.height / 2)
  for (let at = 0; at < times && performance.now() < end; at++) {
    await page.mouse.wheel(0, by)
    await page.waitForTimeout(every)
  }
}

interface Stage {
  line: Line
  open(path?: string, world?: string): Promise<Page>
}
const tests: Record<string, (stage: Stage) => Promise<void>> = {
  async 'older rows come in above and nothing moves: a streaming answer, pictures, an open row'({ line, open }) {
    line.hold()
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await watch(page)
    await box(page).fill('stream')
    await box(page).press('Enter')
    await log(page).getByText('Part 1', { exact: true }).waitFor()
    await wheel(page, -400, 14)
    // An open card and an open call in it, over what is read.
    const card = log(page).getByRole('button', { name: /Explored|Ran a command|Read/ })
    await card.first().click()
    await page.waitForTimeout(500)
    const before = await page.evaluate(() => window.watched!.view().scrollHeight)
    await fresh(page)
    line.release()
    await page.waitForFunction((was) => window.watched!.view().scrollHeight > was * 3, before)
    await page.waitForTimeout(1_500)
    const { down, up, hole, frames } = await seen(page)
    under('px that what is read moved', Math.max(down, up), 1)
    under('a hole', hole, 30)
    if (frames < 20) throw new Error('Too few frames to say.')
  },
  async 'a wheel goes up at full speed while older rows come in: no wait, no hole, no jump back'({ open }) {
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await watch(page)
    // At first two frames have rows in common, so a jump shows. Then as fast as it goes.
    await wheel(page, -300, 60, 8)
    const { compared } = await seen(page)
    await wheel(page, -4_000, 100, 8)
    await atTop(page)
    const { up, waits, worst, frames } = await seen(page)
    if (frames < 60 || compared < 20) throw new Error(`Only ${frames} frames, and ${compared} to compare: too few to say.`)
    is('frames at a top that was not the first message', waits, 0)
    under('px that rows went the wrong way', up, 1)
    console.log(`  longest frame ${worst} ms`)
  },
  async 'who scrolls up right after older rows came in leaves the end'({ line, open }) {
    line.hold()
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await page.waitForTimeout(1_000)
    if (!line.held!.length) throw new Error('No older part was asked for.')
    await wheelAsOlderRowsCome(page, 900)
    line.release()
    const left = await nearestSince(page)
    if (left < 800) throw new Error(`It was put ${left} px from the end.`)
    await page.getByRole('button', { name: 'Go to the end' }).waitFor({ timeout: 3_000 })
  },
  async 'who scrolls up leaves the end, also while the last row grows'({ line, open }) {
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await line.quiet()
    const toEnd = page.getByRole('button', { name: 'Go to the end' })
    const left = () => page.evaluate(() => { const view = Array.from(document.querySelectorAll<HTMLElement>('[role=log]')).find((one) => !one.closest('[inert]'))!; return Math.round(view.scrollHeight - view.scrollTop - view.clientHeight) })
    // As an answer that streams: taller in every frame.
    await page.evaluate(() => {
      const grow = () => {
        const last = Array.from(document.querySelectorAll<HTMLElement>('[role=log]:not([inert] *) [data-index]')).sort((a, b) => Number(b.dataset.index) - Number(a.dataset.index))[0]
        const row = last?.firstElementChild as HTMLElement | undefined
        if (row) row.style.paddingBottom = `${(parseFloat(row.style.paddingBottom) || 0) + 1}px`
        requestAnimationFrame(grow)
      }
      requestAnimationFrame(grow)
    })
    // Nobody scrolls: it stays at the end.
    await page.waitForTimeout(500)
    under('px from the end with nobody there', await left(), 48)
    for (const [what, by, times] of [['one turn of a wheel', -600, 1], ['a slow touchpad', -6, 40], ['a small step', -30, 1]] as const) {
      await wheel(page, by, times)
      await page.waitForTimeout(700)
      const gone = await left()
      console.log(`  ${what}: ${gone} px from the end`)
      if (gone < Math.abs(by * times)) throw new Error(`${what}: only ${gone} px from the end, it was pulled back`)
      // Back at the end it follows again.
      await wheel(page, 5_000, 2)
      await toEnd.waitFor({ state: 'detached' })
      await page.waitForTimeout(500)
      under(`px from the end after ${what} and back`, await left(), 48)
    }
  },
  async 'it stays at the end when the view grows: a shorter message box, a queue that goes'({ line, open }) {
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await line.quiet()
    const gone = await log(page).evaluate(async (view) => {
      const frames = async (n: number) => { while (n--) await new Promise(requestAnimationFrame) }
      // As the app does it: between two frames, and something reads the layout at once. The browser then moves the view
      // and tells of that scroll before anybody hears of its new height.
      const under = async (px: number) => {
        await new Promise((done) => setTimeout(done))
        view.parentElement!.style.paddingBottom = `${px}px`
        void view.scrollTop
        await frames(20)
      }
      // Twice: in the first round a row is measured once more, whose own scroll takes hold of the end again by luck.
      for (const px of [200, 0, 200, 0, 200]) await under(px)
      return Math.round(view.scrollHeight - view.scrollTop - view.clientHeight)
    })
    under('px from the end, and nobody scrolled', gone, 48)
  },
  async 'who scrolls up in the moment in which rows change their height is not sent back to the end'({ line, open }) {
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await line.quiet()
    // After the browser told of the scrolls of this frame, and before it tells that rows have another height.
    const left = await page.evaluate(async () => {
      const view = Array.from(document.querySelectorAll<HTMLElement>('[role=log]')).find((one) => !one.closest('[inert]'))!
      const frames = async (n: number) => { while (n--) await new Promise(requestAnimationFrame) }
      const rows = Array.from(view.querySelectorAll<HTMLElement>('[data-index]')).sort((a, b) => Number(a.dataset.index) - Number(b.dataset.index))
      await frames(1)
      view.dispatchEvent(new WheelEvent('wheel', { deltaY: -900, bubbles: true }))
      view.scrollTop -= 900
      for (const row of [rows[0]!, rows.at(-1)!]) (row.firstElementChild as HTMLElement).style.paddingBottom = '40px'
      await frames(30)
      return Math.round(view.scrollHeight - view.scrollTop - view.clientHeight)
    })
    if (left < 800) throw new Error(`It was put ${left} px from the end.`)
    await page.getByRole('button', { name: 'Go to the end' }).waitFor({ timeout: 3_000 })
  },
  async 'who scrolls up in a channel or with a bot in the moment in which more comes in stays there'({ open }) {
    const channel = await open('/channel/releases', 'channels')
    const messages = channel.getByRole('log', { name: 'Messages' })
    await messages.locator('[data-message]').first().waitFor()
    await channel.getByRole('textbox', { name: /^Message #/ }).fill('One more')
    const above = await messages.evaluate(async (view) => {
      const frames = async (n: number) => { while (n--) await new Promise(requestAnimationFrame) }
      ;(view.firstElementChild as HTMLElement).style.paddingTop = '3000px'
      view.scrollTop = view.scrollHeight
      await frames(3)
      view.scrollTop -= 900
      document.querySelector<HTMLElement>('main button[aria-label="Send"]')!.click()
      await frames(30)
      return Math.round(view.scrollHeight - view.scrollTop - view.clientHeight)
    })
    await messages.getByText('One more').waitFor()
    if (above < 800) throw new Error(`The channel was put ${above} px from its end.`)

    const bot = await open('/bot/bot_shepherd', 'bots')
    await bot.getByRole('article').first().waitFor()
    const left = await bot.getByRole('article').first().evaluate(async (row) => {
      const frames = async (n: number) => { while (n--) await new Promise(requestAnimationFrame) }
      const view = row.closest<HTMLElement>('.scroll-y')!
      const content = view.firstElementChild as HTMLElement
      const [above, below] = [document.createElement('div'), document.createElement('div')]
      above.style.height = '3000px'
      content.prepend(above)
      await frames(3)
      view.scrollTop -= 900
      below.style.height = '100px'
      content.append(below)
      await frames(30)
      return Math.round(view.scrollHeight - view.scrollTop - view.clientHeight)
    })
    if (left < 800) throw new Error(`The bot's chat was put ${left} px from its end.`)
    await bot.getByRole('button', { name: 'Go to the end' }).waitFor({ timeout: 3_000 })
  },
  async 'a very fast wheel shows no empty strip'({ open }) {
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await page.waitForTimeout(1_500)
    await watch(page)
    await wheel(page, -2_500, 60)
    await wheel(page, 2_500, 30)
    const { hole, frames, worst } = await seen(page)
    console.log(`  largest strip ${hole} px in ${frames} frames, longest ${worst} ms`)
    under('px of an empty strip', hole, 30)
  },
  async 'heights: the guess of rows that were not on the screen is near what they are'({ open }) {
    const page = await open('/session/cs_mid')
    await log(page).getByText('END-120.').waitFor()
    await page.waitForTimeout(3_000)
    await watch(page)
    const guess = await page.evaluate(() => window.watched!.view().scrollHeight)
    // Through all of it, one screen at a time: then each row has its real height.
    const real = await page.evaluate(async () => {
      const view = window.watched!.view()
      const rows: Record<string, [number, string]> = {}
      for (view.scrollTop = view.scrollHeight; ; view.scrollTop -= 600) {
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))
        for (const row of Array.from(view.querySelectorAll<HTMLElement>('[data-index]'))) rows[row.dataset.index!] = [row.offsetHeight, row.textContent.slice(0, 60)]
        if (view.scrollTop <= 0) return { height: view.scrollHeight, rows }
      }
    })
    await writeFile('out/long/heights.json', JSON.stringify(real.rows))
    console.log(`  guessed ${guess} px, it is ${real.height} px`)
    under('part that the guess is off', Math.abs(guess - real.height) / real.height, 0.05)
  },
  async 'the same wheel on 100 ms and 10 Mbit'({ line, open }) {
    line.slow = { ms: 100, mbit: 10 }
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await watch(page)
    await wheel(page, -300, 60, 8)
    const { compared } = await seen(page)
    if (compared < 20) throw new Error(`Only ${compared} frames to compare.`)
    await wheel(page, -2_000, 60, 8)
    const { up, waits } = await seen(page)
    is('frames at a top that was not the first message', waits, 0)
    under('px that rows went the wrong way', up, 1)
  },
  async 'it stays at the end when its first scroll is late, and leaves it when the person goes up'({ line, open }) {
    line.hold()
    const page = await open('/')
    // A busy computer: older rows are there before the transcript hears of its first scroll, which tells an old place.
    await page.evaluate(() => {
      const listen = EventTarget.prototype.addEventListener
      const held: EventListener[] = []
      let [heard, waits] = [0, true]
      const late = (view: HTMLElement, listener: EventListener, how: Parameters<typeof listen>[2]) => {
        held.push(listener)
        listen.call(view, 'scroll', (event) => waits || listener(event), how)
        if (held.length > 1) return
        const before = view.scrollHeight
        const look = () => {
          if (view.scrollHeight < before + 2_000) return requestAnimationFrame(look)
          // Older rows have just come in, and the place is still the one from before them.
          view.scrollTop = before - view.clientHeight
          waits = false
          view.dispatchEvent(new Event('scroll'))
          Object.assign(window, { late: held.length })
        }
        requestAnimationFrame(look)
      }
      EventTarget.prototype.addEventListener = function (this: EventTarget, ...args: Parameters<typeof listen>) {
        // The list itself listens first, and hears all. The transcript hears the late one.
        if (args[0] !== 'scroll' || !(this instanceof HTMLElement) || this.getAttribute('role') !== 'log' || ++heard === 1) return listen.apply(this, args)
        late(this, args[1] as EventListener, args[2])
      }
    })
    await page.evaluate(() => void (location.hash = '/session/cs_long'))
    await log(page).getByText('END-400.').waitFor()
    await page.waitForTimeout(500)
    await watch(page)
    line.release()
    await page.waitForFunction(() => 'late' in window)
    await page.waitForTimeout(1_500)
    const left = () => page.evaluate(() => { const v = window.watched!.view(); return Math.round(v.scrollHeight - v.scrollTop - v.clientHeight) })
    under('px from the end, and nobody scrolled', await left(), 2)
    await log(page).focus()
    await page.keyboard.press('PageUp')
    await page.waitForTimeout(1_000)
    if ((await left()) < 200) throw new Error('Page Up did not leave the end.')
  },
  async 'back in a session that got older rows meanwhile: it shows as it was at once, and draws no other rows first'({ line, open }) {
    line.hold()
    const page = await open('/session/cs_short')
    const go = (session: string) => page.evaluate((to) => void (location.hash = `/session/${to}`), session)
    /** Away, until the older rows are here, and back. Answers the steps whose rows came into the page meanwhile. */
    const away = async (until: string | RegExp) => {
      await go('cs_short')
      await log(page).getByText('Hi there.').waitFor()
      line.release()
      await page.waitForTimeout(300)
      await line.quiet()
      line.hold()
      await page.evaluate(() => {
        const steps: number[] = []
        Object.assign(window, { steps })
        new MutationObserver((all) => {
          for (const { addedNodes } of all) for (const one of Array.from(addedNodes)) if (one instanceof HTMLElement && one.matches('[data-index]')) for (const [, step] of one.textContent.matchAll(/(?:Step|Module|END-) ?(\d+)/g)) steps.push(Number(step))
        }).observe(document.querySelector('main')!, { subtree: true, childList: true })
      })
      await go('cs_long')
      await log(page).getByText(until).first().waitFor()
      // The older rows come in above.
      await page.waitForTimeout(1_500)
      return page.evaluate(() => (window as unknown as { steps: number[] }).steps)
    }
    await log(page).getByText('Hi there.').waitFor()
    await go('cs_long')
    await log(page).getByText('END-400.').waitFor()
    await page.waitForTimeout(500)
    await watch(page)
    const height = () => page.evaluate(() => window.watched!.view().scrollHeight)
    const before = await height()
    const end = await away('END-400.')
    is('steps far from the end that were drawn', end.filter((step) => step < 390), [])
    under('px from the end', await page.evaluate(() => { const v = window.watched!.view(); return Math.round(v.scrollHeight - v.scrollTop - v.clientHeight) }), 2)
    if ((await height()) < before * 1.5) throw new Error('No older rows came in.')
    // The same, from a place further up.
    await wheel(page, -500, 6)
    await page.waitForTimeout(1_000)
    const taller = await height()
    const place = await page.evaluate(() => {
      const view = window.watched!.view()
      const area = view.getBoundingClientRect()
      const row = Array.from(view.querySelectorAll('[data-index]')).find((row) => /Step \d|END-\d/.test(row.textContent) && row.getBoundingClientRect().bottom > area.top + 40)!
      return { key: row.textContent, top: row.getBoundingClientRect().top }
    })
    await away(/END-39\d/)
    const top = await page.evaluate((key) => Array.from(window.watched!.view().querySelectorAll('[data-index]')).find((row) => row.textContent === key)?.getBoundingClientRect().top, place.key)
    if (top === undefined) throw new Error(`What was read is not there: ${place.key.slice(0, 60)}`)
    under('px that what was read moved', Math.abs(top - place.top), 2)
    console.log(`  ${Math.round((await height()) / taller * 10) / 10} times as tall the second time`)
  },
  async 'an old request shows and is answered'({ open }) {
    const page = await open('/session/cs_asks')
    await page.locator('[data-prompts]').getByText('npm run deploy').first().waitFor()
  },
  async 'find looks in all of it'({ line, open }) {
    line.hold()
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await page.keyboard.press('Control+f')
    await page.getByRole('textbox', { name: 'Find in this session' }).fill('END-3.')
    await page.getByRole('search').getByText('Searching…').waitFor()
    line.release()
    await page.getByRole('search').getByText('1 of 1', { exact: true }).waitFor()
    await log(page).getByText('END-3.').waitFor()
  },
  async 'what counts the whole session says nothing until it is here, and a copy has all of it'({ line, open }) {
    line.hold()
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await page.waitForTimeout(1_000)
    // Its card is in an old part: a line for it would come and go.
    is('lines of subsessions', await page.getByRole('list', { name: 'Subsessions' }).count(), 0)
    await page.evaluate(() => Object.defineProperty(navigator.clipboard, 'writeText', { value: (text: string) => Promise.resolve(void Object.assign(window, { copied: text })) }))
    await page.keyboard.press('Control+k')
    await page.getByPlaceholder(/Search|Find/).last().fill('Copy the conversation as')
    await page.getByText('Copy the conversation as Markdown').click()
    await page.getByText('Loading the whole session…').first().waitFor()
    is('copied before all is here', await page.evaluate(() => 'copied' in window), false)
    line.release()
    const copied = (await (await page.waitForFunction(() => (window as unknown as { copied?: string }).copied)).jsonValue())!
    is('steps in the copy', copied.match(/Step \d+: move/g)?.length, 400)
    is('lines of subsessions', await page.getByRole('list', { name: 'Subsessions' }).count(), 0)
  },
  async 'the Agents tab names the steps once it knows them all'({ line, open }) {
    line.hold()
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await page.getByRole('button', { name: 'Show the side pane' }).click()
    await page.getByRole('tab', { name: 'Agents' }).click()
    const tree = page.getByRole('tree', { name: 'Agents' })
    await tree.getByText('Your session').waitFor()
    is('steps before all is here', await tree.getByTitle(/\d steps/).count(), 0)
    line.release()
    await tree.getByTitle(/\b802 steps\b/).waitFor()
  },
  async 'the top, and a message picked from the list, are reached'({ line, open }) {
    line.hold()
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await page.getByRole('main').click({ position: { x: 300, y: 200 } })
    await page.keyboard.press('Control+Home')
    line.release()
    await log(page).getByText('Step 1: move').waitFor()
    await page.getByRole('button', { name: 'Jump to a message' }).click()
    await page.getByRole('menuitem', { name: 'Step 200: move' }).click()
    await log(page).getByText('END-200.').waitFor()
  },
  async 'a connection that breaks in the middle, and a message sent then'({ line, open }) {
    line.hold()
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await box(page).fill('Do one more')
    await box(page).press('Enter')
    await log(page).getByText('Do one more', { exact: true }).waitFor()
    await line.drop()
    line.release()
    await log(page).getByText('I looked at the code and made a small change.').waitFor()
    is('times that it shows', await log(page).getByText('Do one more', { exact: true }).count(), 1)
    await page.keyboard.press('Control+Home')
    await log(page).getByText('Step 1: move').waitFor()
  },
  async 'a pointer that rests on a row reads that session ahead'({ line, open }) {
    const page = await open('/session/cs_short')
    await log(page).getByText('Hi there.').waitFor()
    const watched = () => line.calls.filter(({ call }) => call === 'watchSession').map(({ args }) => args!.session)
    const row = (name: string) => page.locator('[data-session]').filter({ hasText: name }).first()
    const names = ['Move every module', 'Move them again', 'Deploy and go on']
    // The moves are made in the page: one from here can take longer than a rest.
    await page.evaluate(async (names) => {
      const rows = names.map((name) => Array.from(document.querySelectorAll('[data-session]')).find((row) => row.textContent.includes(name))!)
      let was: Element = document.querySelector('main')!
      for (const to of [...rows, ...rows, was]) {
        const how = { bubbles: true, pointerType: 'mouse' }
        was.dispatchEvent(new PointerEvent('pointerout', { ...how, relatedTarget: to }))
        to.dispatchEvent(new PointerEvent('pointerover', { ...how, relatedTarget: was }))
        was = to
        await new Promise((done) => setTimeout(done, 40))
      }
    }, names)
    await page.waitForTimeout(400)
    // The open one can be read twice: ahead as the page loads, and as it shows.
    is('read by a pointer that passes', new Set(watched()), new Set(['cs_short']))
    await row('Move every module').hover()
    await page.waitForTimeout(700)
    is('read by one that rests', new Set(watched()), new Set(['cs_short', 'cs_long']))
    // Open, with all lines held: what shows was read before.
    line.hold()
    const start = performance.now()
    await row('Move every module').click()
    await log(page).getByText('END-400.').waitFor()
    console.log(`  its end shows ${Math.round(performance.now() - start)} ms after the click began`)
  },
  async 'an unread session that is read ahead stays unread'({ line, open }) {
    const page = await open('/session/cs_other')
    await log(page).getByText('END-400.').waitFor()
    await box(page).fill('Do one more')
    await box(page).press('Enter')
    await log(page).getByText('Do one more', { exact: true }).waitFor()
    // To a new window, for this one keeps the session.
    await page.goto('about:blank')
    const other = await open('/session/cs_short')
    const row = other.getByRole('button', { name: /^Move them again.*unread/ })
    await row.waitFor()
    const before = line.parts()
    await row.hover()
    await other.waitForTimeout(700)
    if (line.parts() === before) throw new Error('It was not read ahead.')
    await other.locator('main').hover()
    await other.waitForTimeout(300)
    await row.waitFor({ timeout: 1_000 })
  },
  async 'it comes back to the place where the person was, far up'({ open }) {
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await page.getByRole('button', { name: 'Jump to a message' }).click()
    await page.getByRole('menuitem', { name: 'Step 60: move' }).click()
    await log(page).getByText('Step 60: move').waitFor()
    await page.waitForTimeout(800)
    await page.reload()
    await log(page).getByText('Step 60: move').waitFor()
  },
  async 'parts that do not come say so once, and come when asked again'({ line, open }) {
    line.refuses = true
    const page = await open('/session/cs_long')
    await log(page).getByText('END-400.').waitFor()
    await page.getByText("Couldn't load earlier messages").waitFor()
    line.refuses = false
    await page.getByRole('button', { name: 'Try again' }).click()
    await page.getByText("Couldn't load earlier messages").waitFor({ state: 'detached' })
    await page.keyboard.press('Control+Home')
    await log(page).getByText('Step 1: move').waitFor()
  },
  async 'two windows of one session, and an older message that one of them changes'({ open }) {
    const [one, two] = [await open('/session/cs_other'), await open('/session/cs_other')]
    for (const page of [one, two]) await log(page).getByText('END-400.').waitFor()
    await one.getByRole('button', { name: 'Jump to a message' }).click()
    await one.getByRole('menuitem', { name: 'Step 20: move' }).click()
    const old = log(one).locator('[data-index]').filter({ hasText: 'Step 20: move' })
    await old.hover()
    await old.getByRole('button', { name: 'Edit this message' }).click()
    await one.getByRole('textbox', { name: 'Edit this message' }).fill('Step 20 again')
    await one.getByRole('textbox', { name: 'Edit this message' }).press('Enter')
    for (const page of [one, two]) {
      await log(page).getByText('Step 20 again', { exact: true }).waitFor()
      await log(page).getByText('END-400.').waitFor({ state: 'detached' })
      await log(page).getByText('END-19.').waitFor()
    }
  },
}

const asked = process.argv.slice(2).join(' ')
const jobs = Object.entries(tests).filter(([name]) => name.includes(asked))
if (jobs.length === 0) throw new Error(`No test with "${asked}" in its name. There are:\n${Object.keys(tests).join('\n')}`)
await mkdir('out/long', { recursive: true })
const built = process.env.PAGE ? { folder: process.env.PAGE, remove: () => Promise.resolve() } : await buildPage()
const fake = await startFake({ page: built.folder })
const browser = await openBrowser(process.env.GLIDES ? ['--enable-smooth-scrolling'] : [])
let failed = 0
for (const [name, test] of jobs) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, reducedMotion: 'reduce' })
  context.setDefaultTimeout(30_000)
  const tab = Math.random().toString(36).slice(2, 8)
  await context.addInitScript((id) => window.origin !== 'null' && sessionStorage.setItem('nexus.tab', id), tab)
  const line = new Line()
  await line.between(context)
  const open = async (path = '/', world = 'older') => {
    const page = await context.newPage()
    page.on('pageerror', (error) => console.error(`  page: ${error.message}`))
    await page.goto(`${fake.origin}/?world=${world}#${path}`)
    await page.evaluate('globalThis.__name = (value) => value')
    return page
  }
  const start = performance.now()
  try {
    await test({ line, open })
    console.log(`✓ ${name} (${((performance.now() - start) / 1000).toFixed(1)} s)`)
  } catch (error) {
    failed++
    console.error(`✗ ${name}\n  ${String(error).split('\n').slice(0, 6).join('\n  ')}`)
    console.error(`  last calls: ${line.calls.filter(({ call }) => call !== 'ping').slice(-30).map(({ call, args }) => `${call}${args?.after === undefined ? '' : ` ${args.session} ${args.after}`}`).join(', ')}`)
    for (const page of context.pages()) console.error(`  the page ends with: ${(await log(page).innerText({ timeout: 5_000 }).catch(() => '?')).slice(-260).replace(/\n+/g, ' / ')}`)
    for (const [at, page] of context.pages().entries()) await page.screenshot({ path: `out/long/${name.replace(/\W+/g, '-').slice(0, 60)}.${at}.png`, timeout: 10_000 }).catch(() => {})
  }
  await context.close()
}
await Promise.all([browser.close(), fake.close(), built.remove()])
process.exit(failed ? 1 : 0)
