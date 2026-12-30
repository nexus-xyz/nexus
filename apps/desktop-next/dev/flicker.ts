import { mkdir, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { ElementHandle, Page } from 'playwright-core'
import { openBrowser } from './browser'
import { startFake } from './fake/server'
import { buildPage } from './page'

// `npm run flicker [names]`: presses one of each kind of thing that opens, and looks at every picture the page draws
// from the press until all is still, and from Escape until it is gone. It exits with 1 when something with words or
// icons in it is scaled, when a box shows empty, changes its size or jumps, when a part of it comes later than the
// rest, or when the button's fill goes back and forth. `app`: in the built app (`npm run build`) instead of a browser.
// Then each once more in the light look with nothing got ready ahead and all code that the press asks for held back, as
// right after a start on a slow computer (`late`: only that).
// `light`, `light-glass`, `dark`, `dark-glass`: only in that look; glass is the see-through window.
// `1/2`, `2/2`: share the scenes by running time between two computers.
// `film`: at a tenth of the speed also a strip of real pictures, to out/flicker/<name>.<theme>.png.

const words = process.argv.slice(2)
// Importing the launcher downloads Electron. The browser checks do not need it.
const inApp = words.includes('app') ? await import('./launch') : undefined
const film = words.includes('film')
const onlyLate = words.includes('late')
const looks = ['light', 'light-glass', 'dark', 'dark-glass'].filter((one) => words.includes(one))
const [part = 1, parts = 1] = words.find((word) => /^\d+\/\d+$/.test(word))?.split('/').map(Number) ?? []
const asked = words.filter((word) => !['app', 'film', 'late', ...looks].includes(word) && !/^\d+\/\d+$/.test(word))
if (part < 1 || part > parts) throw new Error(`Invalid flicker part: ${part}/${parts}`)
inApp?.needScreen()

interface Scene {
  path?: string
  world?: string
  /** What the network answers only a moment after the first press. Only in a browser. */
  slow?: string
  /** The same for a call of the core, by its name. */
  slowCall?: string
  /** The app has nothing like it on the fake. */
  page?: boolean
  size?: { width: number; height: number }
  /** Before the press, such as the menu whose row opens another. */
  before?(page: Page): Promise<unknown>
  /** What is pressed. */
  on(page: Page): ReturnType<Page['getByRole']>
  /** Only the pointer: nothing is pressed. */
  hover?: boolean
  /** It opens when the pointer comes over it. */
  opensOver?: boolean
  /** Nothing opens. */
  only?: boolean
}
const session = '/session/cs_login'
const button = (name: string | RegExp) => (page: Page) => page.getByRole('button', { name, exact: typeof name === 'string' }).locator('visible=true').first()
const SCENES: Record<string, Scene> = {
  'icon button': { path: session, on: button(/ sidebar$/), only: true },
  'text button': { path: '/settings?section=account', on: button('Sign out') },
  menu: { path: session, on: button('Session options') },
  submenu: { path: session, before: (page) => button('Session options')(page).click(), on: (page) => page.getByRole('menuitem').filter({ has: page.locator('svg.lucide-chevron-right') }).first(), opensOver: true },
  'right click': { path: session, on: button(/Fix the login redirect/) },
  popover: { page: true, path: session, on: button('Trust this folder?') },
  select: { path: '/settings?section=subsessions', on: (page) => page.getByRole('combobox', { name: 'When an agent starts one' }) },
  dialog: { path: '/settings?section=keys', on: button(/^Revoke/) },
  sheet: { path: '/settings?section=connections', on: button('GitHub') },
  search: { path: session, on: button('Search') },
  tooltip: { path: session, on: button('Show the side pane'), hover: true },
  'project picker': { path: '/', on: (page) => page.locator('main [aria-haspopup]').filter({ hasText: 'website' }).first() },
  // Many repositories, and GitHub takes its time: the list must not jump or go to the other side of its button.
  'project picker, slow': { path: '/', world: 'github', slow: '**/v1/github/repositories', size: { width: 1100, height: 700 }, on: (page) => page.locator('main button[aria-haspopup=dialog]').first() },
  // Its height is the same while the repositories load and after.
  'new project': { path: '/', slow: '**/v1/github/repositories', before: (page) => button('New')(page).click(), on: (page) => page.getByRole('menuitem', { name: 'New project…' }) },
  'people of a new project': { path: '/', before: async (page) => (await button('New')(page).click(), await page.getByRole('menuitem', { name: 'New project…' }).click()), on: button('Add people and teams') },
  // Its rows come from the system.
  microphones: { path: session, on: button('Choose a microphone') },
  'model picker': { path: session, on: button(/Opus/) },
  usage: { page: true, world: 'accounts-four', path: '/session/cs_codex', on: button(/^Your ChatGPT plan/) },
  'pull request': { page: true, world: 'workbench', path: '/session/cs_bench', on: button(/^Pull request #12/) },
  'cloud machine': { path: '/session/cs_docs', on: button('Cloud') },
  background: { path: '/', on: button('Background') },
  'session card': { world: 'workbench', path: '/session/cs_bench', hover: true, on: (page) => page.locator('[data-session]', { hasText: 'Add a dark theme' }).first() },
  // A picture has no room over its name. With a card that says "Loading…" first, it went to the other side.
  'file link, slow': { page: true, world: 'workbench', path: '/session/cs_names', hover: true, slowCall: 'readSessionFile', on: button('public/logo.png') },
  'file link': { page: true, world: 'workbench', path: '/session/cs_names', hover: true, on: button('public/logo.png') },
  'no account': { page: true, world: 'no-account&none', path: '/', on: button('Sign in') },
  permissions: { path: session, on: button(/^Permissions/) },
  'joined sidebar': { page: true, world: 'joined', path: '/', before: async (page) => { await page.locator('span[role="img"][title]').first().waitFor() }, on: button('More for docs') },
  'sidebar tab': { path: session, on: (page) => page.getByRole('tab', { name: /Inbox/ }), only: true },
}

/** Runs in the page. It takes a note of all that is open, and of the button, just after each picture:
 *  before it, a box that has just got its content is not in its place yet, and nobody ever sees that. */
const PROBE = `(() => {
  const near = (value) => Math.round(value * 100) / 100
  const shows = (node) => (node.innerText || '').trim().length > 0 || !!node.querySelector('svg, img, canvas, input')
  const nameOf = (node) => (node.getAttribute('role') || node.tagName.toLowerCase()) + (node.getAttribute('aria-label') ? ' "' + node.getAttribute('aria-label') + '"' : '')
  // A mark that turns has its own size all the time.
  const scaleOf = (node) => { const style = getComputedStyle(node); const m = style.transform === 'none' ? 1 : (({ a, b }) => Math.hypot(a, b))(new DOMMatrix(style.transform)); return near((style.scale === 'none' ? 1 : parseFloat(style.scale)) * m) }
  window.watchFrames = (button) => {
    const frames = []
    const from = performance.now()
    let on = true
    const look = () => {
      if (!on) return
      const boxes = [...document.querySelectorAll('[data-radix-popper-content-wrapper] > *, [role=dialog], [role=tooltip]')].filter((node) => !node.closest('[data-ghost]') && node.parentElement.closest('[role=dialog], [role=tooltip]') === null).map((node) => {
        const at = node.getBoundingClientRect(), style = getComputedStyle(node)
        const here = at.width > 0 && at.bottom > 0 && at.right > 0 && at.top < innerHeight && at.left < innerWidth
        node.frameId ??= nameOf(node) + ' ' + (window.frameIds = (window.frameIds || 0) + 1)
        return { id: node.frameId, here, seen: Number(style.opacity), left: near(at.left), top: near(at.top), width: node.offsetWidth, height: node.offsetHeight, side: node.dataset.side, full: shows(node), waits: !!node.querySelector('[data-skeleton], [aria-busy=true]'), closing: node.dataset.state === 'closed' }
      })
      const scaled = [], late = []
      for (const one of document.getAnimations()) {
        const node = one.effect && one.effect.target
        if (!node || !node.isConnected || one.timeline !== document.timeline) continue
        if (scaleOf(node) !== 1 && shows(node)) scaled.push(nameOf(node) + ' ' + scaleOf(node))
        const box = node.closest('[data-radix-popper-content-wrapper] > *, [role=dialog]')
        // A sign of waiting may come late: that is its point.
        if (box && box !== node && !node.closest('[data-ghost], [role=status], .animate-wait') && Number(getComputedStyle(node).opacity) < 1 && Number(getComputedStyle(box).opacity) > 0.9) late.push(nameOf(node) + '.' + String(node.getAttribute('class')).split(' ').slice(0, 3).join('.'))
      }
      const style = button.isConnected ? getComputedStyle(button) : undefined
      const pressed = style && [style.backgroundColor, style.color, style.opacity, style.filter, style.boxShadow, style.outlineStyle === 'none' ? 'no ring' : 'ring'].join(' | ')
      frames.push({ time: Math.round(performance.now() - from), boxes, scaled: [...new Set(scaled)], late: [...new Set(late)], button: pressed, fill: style && style.backgroundColor, ring: style && style.outlineStyle !== 'none' && style.outlineWidth !== '0px', tip: !!document.querySelector('[role=tooltip]:not([data-ghost])') })
    }
    const drawn = new MessageChannel()
    drawn.port1.onmessage = look
    const next = () => { if (on) { drawn.port2.postMessage(0); requestAnimationFrame(next) } }
    requestAnimationFrame(next)
    window.framesSeen = () => { on = false; return frames }
  }
})()`

interface Box {
  id: string
  here: boolean
  seen: number
  left: number
  top: number
  width: number
  height: number
  side?: string
  full: boolean
  waits: boolean
  closing: boolean
}
interface Frame {
  time: number
  boxes: Box[]
  scaled: string[]
  late: string[]
  button?: string
  fill?: string
  ring?: boolean
  tip: boolean
}

/** How strong a fill is. All fills of a button are one colour, more or less of it. */
const strength = (fill: string) => {
  const parts = fill.match(/[\d.]+/g)?.map(Number) ?? []
  return parts.length > 3 ? parts[3]! * 255 : parts.length ? 255 : 0
}
/** What went wrong between the press and the rest, in words. */
function faults(frames: Frame[], phase: string, menu: boolean): string[] {
  const found = new Set<string>()
  const say = (what: string, time: number) => [...found].some((one) => one.startsWith(what)) || found.add(`${what} (${time} ms after ${phase})`)
  const first = new Map<string, Box>()
  const last = new Map<string, Box>()
  for (const { time, boxes, scaled, late } of frames) {
    for (const one of scaled) say(`scaled: ${one.replace(/ [\d.]+$/, '')}`, time)
    for (const one of late) say(`comes later than its box: ${one}`, time)
    for (const box of boxes) {
      if (!box.here || box.seen < 0.02) continue
      if (!box.full) say(`empty: ${box.id}`, time)
      if (box.waits) say(`still loading: ${box.id}`, time)
      const start = first.get(box.id)
      const before = last.get(box.id)
      if (!start) first.set(box.id, box)
      else if (start.width !== box.width || start.height !== box.height) say(`changes its size: ${box.id} ${start.width}x${start.height} to ${box.width}x${box.height}`, time)
      if (before && before.side !== box.side) say(`changes its side: ${box.id}`, time)
      if (before && Math.abs(before.top - box.top) > 12 && !/dialog/.test(box.id)) say(`jumps: ${box.id} ${before.top} to ${box.top}`, time)
      last.set(box.id, box)
    }
  }
  // One way, and at most once back: rest, pressed, open. A button that opens a dialog also loses the pointer to it.
  // Less than 2 of 255 back is a change of course that nobody sees.
  let turns = 0
  let way = 0
  let furthest = strength(frames[0]?.fill ?? '')
  for (const { fill } of frames) {
    const now = strength(fill ?? '')
    if (way && (now - furthest) * way > 0) furthest = now
    if (Math.abs(now - furthest) < 2) continue
    if (way) turns++
    way = Math.sign(now - furthest)
    furthest = now
  }
  if (turns > (menu ? 1 : 2)) found.add(`the button's fill goes back and forth ${turns} times after ${phase}`)
  // One that was there from the keyboard goes with the first press, and that is right.
  if (!frames[0]?.ring && !frames.at(-1)?.ring && frames.some(({ ring }) => ring)) found.add(`a focus ring flashes after ${phase}`)
  return [...found]
}

const out = join(import.meta.dirname, '..', 'out', 'flicker')
await rm(out, { recursive: true, force: true })
await mkdir(out, { recursive: true })
const runsLate = (scene: Scene) => !scene.slow && !scene.slowCall && !scene.only

/** Give the longest scenes to the lightest part first. Play them in their original order. */
function share(all: [string, Scene][]) {
  if (parts === 1) return all
  // Seconds in 20 CI runs of the light look. A scene with no box skips closing. A late pass adds about 3.5 s.
  const seconds = (scene: Scene) => scene.only ? 4.5 : runsLate(scene) ? 10 : 6.5
  const loads = Array<number>(parts).fill(0)
  const chosen = new Set<string>()
  for (const [name, scene] of all.toSorted(([, a], [, b]) => seconds(b) - seconds(a))) {
    const lightest = loads.indexOf(Math.min(...loads))
    loads[lightest]! += seconds(scene)
    if (lightest === part - 1) chosen.add(name)
  }
  return all.filter(([name]) => chosen.has(name))
}
const scenes = share(Object.entries(SCENES).filter(([, { slow, page }]) => !((slow || page) && inApp)).filter(([name]) => !asked.length || asked.some((one) => name.includes(one))))
const built = inApp ? undefined : await buildPage()
const fake = await startFake(built && { page: built.folder })
const browser = await openBrowser()
const report: Record<string, { faults: string[]; frames: Record<string, Frame[]> }> = {}

/** What follows the scroll is always on, and so is what turns for ever. */
const MOVES = 'document.getAnimations().some((one) => one.timeline === document.timeline && one.playState === "running" && one.effect.getTiming().iterations !== Infinity)'
const OPEN = `!!document.querySelector('[data-radix-popper-content-wrapper], [role=dialog]')`
const still = async (page: Page) => {
  await page.waitForTimeout(600)
  for (let tries = 0; tries < 40 && (await page.evaluate<boolean>(MOVES)); tries++) await page.waitForTimeout(100)
}
/** From one act to when all is still: every picture. */
async function watch(page: Page, target: ElementHandle, act: () => Promise<unknown>, opens?: string) {
  await target.evaluate((node) => (window as unknown as { watchFrames(node: Node): void }).watchFrames(node))
  await act()
  // A slow computer takes longer until it is there. One that never comes is told of by who asked.
  if (opens) await page.waitForFunction(opens, undefined, { timeout: 5_000 }).catch(() => {})
  await page.waitForTimeout(700)
  return page.evaluate<Frame[]>('window.framesSeen()')
}

/** Lets go of what is `slow`. */
const held = () => {
  let resolve = () => {}
  const promise = new Promise<void>((done) => (resolve = done))
  return { promise, resolve }
}
let answers = held()
/** The answers of the core to `call` wait for `answers`. All else goes on. */
const slowCall = (page: Page, call: string) =>
  page.routeWebSocket(/\/(v1\/core|engine)$/, (socket) => {
    const server = socket.connectToServer()
    const asked = new Set<number>()
    const read = (message: string | Buffer) => JSON.parse(String(message)) as { id?: number; call?: string }
    socket.onMessage((message) => {
      const { id, call: name } = read(message)
      if (name === call && id !== undefined) asked.add(id)
      server.send(message)
    })
    server.onMessage((message) => {
      if (asked.has(read(message).id ?? -1)) void answers.promise.then(() => socket.send(message))
      else socket.send(message)
    })
  })
/** From here on code comes late. */
let holds = false
async function play(page: Page, name: string, scene: Scene, theme: string, glass: boolean, late = false) {
  const go = scene.path ?? '/'
  await page.evaluate((to) => void (location.hash = to), go)
  await page.evaluate(PROBE)
  await scene.before?.(page)
  await scene.on(page).waitFor()
  await page.mouse.move(640, 5)
  await still(page)
  const all: string[] = []
  const frames: Record<string, Frame[]> = {}
  for (const time of late ? ['first'] : ['first', 'second']) {
    // Itself, and not how to find it: what lies under a menu has no name for as long as that is open.
    const target = (await scene.on(page).elementHandle())!
    holds = late
    if (!scene.opensOver) await target.hover()
    if (!scene.hover) await page.waitForTimeout(250)
    const opens = await watch(page, target, async () => {
      if (late) setTimeout(answers.resolve, scene.hover ? 750 : 350)
      if (scene.opensOver) return target.hover()
      if (scene.slowCall) setTimeout(answers.resolve, scene.hover ? 750 : 250)
      if (scene.hover) return page.waitForTimeout(600)
      if (name === 'right click') return target.click({ button: 'right' })
      // As a finger does: down, a moment, up.
      await target.click({ delay: 70 })
      if (scene.slow) setTimeout(answers.resolve, 250)
    }, scene.only ? undefined : name === 'tooltip' ? `!!document.querySelector('[role=tooltip]:not([data-ghost])')` : OPEN)
    const menu = (await target.getAttribute('aria-haspopup').catch(() => null)) !== null
    const closes = scene.only ? [] : await watch(page, target, () => (scene.hover ? page.mouse.move(640, 5) : page.keyboard.press('Escape')))
    frames[`${time} open`] = opens
    frames[`${time} close`] = closes
    if (!scene.only && !opens.some(({ boxes }) => boxes.some((one) => one.here))) all.push(`${time}: nothing opened`)
    all.push(...faults(opens, 'the press', menu).map((one) => `${time} time: ${one}`), ...faults(closes, 'closing', menu).map((one) => `${time} time: ${one}`))
    // In a browser each thing has a page of its own, which closes now.
    if (!inApp && !film && (late || time === 'second')) break
    // Gone, and back where it was. One Escape too many leaves Settings.
    if (await page.evaluate<boolean>(OPEN)) await page.keyboard.press('Escape')
    await page.mouse.move(640, 5)
    // Keep both waits when resetting the scene or waiting for the first press to fetch the pull request details.
    if (scene.only || scene.before || name === 'pull request') await still(page)
    if (scene.only) await page.evaluate((to) => void (location.hash = to), go)
    if (name === 'icon button') await button(/ sidebar$/)(page).click()
    if (name === 'sidebar tab') await page.getByRole('tab', { name: 'Work' }).click()
    if (time === 'first') await scene.before?.(page)
    await still(page)
  }
  const title = `${name}, ${theme}${glass ? ', see-through' : ''}${late ? ', late' : ''}`
  report[title] = { faults: all, frames }
  console.log(`${all.length ? '✗' : '✓'} ${title}${all.map((one) => `\n    ${one}`).join('')}`)
  if (film) await strip(page, title, scene, name)
}

/** The same press at a tenth of the speed, in the pictures that the window itself shows. */
async function strip(page: Page, title: string, scene: Scene, name: string) {
  const tools = await page.context().newCDPSession(page)
  await tools.send('Animation.enable')
  await tools.send('Animation.setPlaybackRate', { playbackRate: 0.1 })
  const pictures: { data: string; at: number }[] = []
  tools.on('Page.screencastFrame', ({ data, sessionId, metadata }) => {
    pictures.push({ data, at: metadata.timestamp ?? 0 })
    void tools.send('Page.screencastFrameAck', { sessionId }).catch(() => {})
  })
  await scene.before?.(page)
  const target = scene.on(page)
  if (!scene.opensOver) await target.hover()
  await page.waitForTimeout(scene.hover ? 0 : 1_200)
  await tools.send('Page.startScreencast', { format: 'png', everyNthFrame: 1 })
  if (scene.opensOver) await target.hover()
  else if (name === 'right click') await target.click({ button: 'right' })
  else if (!scene.hover) await target.click({ delay: 700 })
  await page.waitForTimeout(2_600)
  await tools.send('Page.stopScreencast')
  await tools.send('Animation.setPlaybackRate', { playbackRate: 1 })
  const from = pictures[0]?.at ?? 0
  const folder = join(out, title.replace(/[^a-z]+/g, '-'))
  await mkdir(folder, { recursive: true })
  await Promise.all(pictures.map(({ data, at }, n) => writeFile(join(folder, `${String(n).padStart(3, '0')}-${Math.round((at - from) * 100)}ms.png`), Buffer.from(data, 'base64'))))
  if (await page.evaluate<boolean>(OPEN)) await page.keyboard.press('Escape')
  if (name === 'icon button') await button(/ sidebar$/)(page).click()
  if (name === 'sidebar tab') await page.getByRole('tab', { name: 'Work' }).click()
  await tools.detach()
  await still(page)
}

/** One window for each look: light, dark, and both see-through. */
async function look(theme: 'light' | 'dark', glass: boolean, late = false) {
  const prepare = async (page: Page) => {
    await page.emulateMedia({ colorScheme: theme, reducedMotion: 'no-preference' })
    await page.evaluate(PROBE)
    if (glass) await page.evaluate(`document.documentElement.toggleAttribute('data-glass', true)`)
  }
  if (inApp) {
    const app = await inApp.launch(fake.at('default', `flicker-${theme}-${glass}`), '/', undefined, ['--force-device-scale-factor=2'])
    try {
      await prepare(app.page)
      for (const [name, scene] of scenes) await play(app.page, name, scene, theme, glass).catch((error: Error) => fail(name, theme, glass, error))
    } finally {
      await app.close()
    }
    return
  }
  for (const [name, scene] of scenes) {
    if (late && !runsLate(scene)) continue
    answers = held()
    holds = false
    const page = await browser.newPage({ viewport: scene.size ?? { width: 1280, height: 800 }, deviceScaleFactor: 2 })
    page.setDefaultTimeout(8_000)
    try {
      await page.addInitScript('globalThis.__name = (value) => value')
      if (late) {
        // Nothing is idle yet, and a file that is asked for from the press on is not there yet.
        await page.addInitScript('window.requestIdleCallback = () => 0')
        await page.route('**/*.js', (route) => void (holds ? answers.promise : Promise.resolve()).then(() => route.continue().catch(() => {})))
      }
      if (scene.slow) await page.route(scene.slow, (route) => void answers.promise.then(() => route.continue().catch(() => {})))
      if (scene.slowCall) await slowCall(page, scene.slowCall)
      await page.goto(`${fake.origin}/?world=${scene.world ?? 'default'}#${scene.path ?? '/'}`)
      // Check on each frame instead of backing off between attempts.
      await page.waitForFunction(() => {
        const html = document.documentElement
        return html.hasAttribute('data-ready') && html.checkVisibility({ visibilityProperty: true }) && html.offsetWidth > 0 && html.offsetHeight > 0
      }, undefined, { timeout: 30_000 })
      await prepare(page)
      await play(page, name, scene, theme, glass, late)
    } catch (error) {
      fail(`${name}${late ? ', late' : ''}`, theme, glass, error as Error)
    } finally {
      await page.close()
    }
  }
}
function fail(name: string, theme: string, glass: boolean, error: Error) {
  const title = `${name}, ${theme}${glass ? ', see-through' : ''}`
  report[title] = { faults: [`did not run: ${error.message.split('\n').slice(0, 3).join(' ')}`], frames: {} }
  console.log(`✗ ${title}\n    ${report[title].faults[0]}`)
}

// One after the other: two windows at once wait for each other, and frames go missing.
if (!onlyLate) for (const theme of ['light', 'dark'] as const) for (const glass of [false, true]) if (!looks.length || looks.includes(`${theme}${glass ? '-glass' : ''}`)) await look(theme, glass)
if (!inApp && !film && (onlyLate || !looks.length || looks.includes('light'))) await look('light', false, true)
await writeFile(join(out, 'frames.json'), JSON.stringify(report))
await Promise.all([browser.close(), fake.close(), built?.remove()])
const wrong = Object.values(report).filter(({ faults }) => faults.length).length
if (wrong) console.error(`${wrong} of ${Object.keys(report).length} flicker.`)
process.exit(wrong ? 1 : 0)
