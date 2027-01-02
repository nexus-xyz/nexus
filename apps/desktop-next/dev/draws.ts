import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { gzipSync } from 'node:zlib'
import type { Page } from 'playwright-core'
import { openBrowser } from './browser'
import { startFake } from './fake/server'
import { buildPage } from './page'

// Part of `npm run check`: what draws again on one token, one key, one scroll and one change of the list, in a session
// of 1,000 rows, and how large the page is. It counts, and measures no time, so a busy computer gives the same answer.
//
// Over a limit? `DRAWS=1 npx tsx dev/draws.ts` lists each part that drew. docs/ARCHITECTURE.md, "What makes it slow".

/** The most components that may draw again, by the part of the app they are in. New ones do not count: a scroll makes rows. */
const LIMITS: Record<string, Record<Part, number>> = {
  'one token': { sidebar: 0, transcript: 17, box: 0, rest: 0 },
  'one key': { sidebar: 0, transcript: 0, box: 5, rest: 0 },
  // The list itself, at the step and when the scroll rests. A row that draws again adds 100 and more.
  'one scroll': { sidebar: 0, transcript: 5, box: 0, rest: 0 },
  'another session changes': { sidebar: 80, transcript: 0, box: 0, rest: 2 },
  // Its view is kept, hidden (app/Views.tsx).
  'one token of a hidden session': { sidebar: 0, transcript: 0, box: 0, rest: 0 },
}
/** Going back to a session that is kept: pictures until all of it shows, and elements that are made for it. */
const BACK = { pictures: 2, elements: 60 }
/** Views in the page: the one on screen and three hidden. */
const VIEWS = 4
/**
 * KB of JavaScript, packed as a web server sends it, of the build that ships. A part of its own (`part`, `import()`) keeps these down.
 *
 * Until 2026-12-29 these were read off the build with names that counts draws, and were 355 and 610. On main at 0e14929c6 that
 * build was 354 and 610, and the shipped build 332 and 579. So 610 let about 579 ship, and the session limit of 590 lets 11 KB
 * more ship than that. The first load's 340 lets about 7 KB more ship than 355 did.
 *
 * 2027-01-02: 591 with a session open. Main was at 590, and the bots that wait on the person now show under "Needs input"
 * on every screen. What hears the host loads when the page is idle, and the rows load when a bot waits.
 */
const SIZES = { 'first load': 340, 'with a session open': 591 }

/** Of a list of 1,000 sessions, in the page at one time. */
const ROWS = 200

/** An account of months (`?world=heavy`: 60 projects, 800 sessions): what the sidebar makes and moves of it. */
const HEAVY = {
  /** Session rows in the page at one time, and projects whose rows are. */
  rows: 70,
  projects: 15,
  /** Elements that a click on Work makes. */
  opens: 1_500,
  /** Motions while the servers' lists come in at a start. */
  motions: 20,
  /** Layouts in 2 s in which agents work and nothing else happens. Their marks tick 20 times a second. */
  layouts: 4,
}

type Part = 'sidebar' | 'transcript' | 'box' | 'rest'
type Drawn = Record<Part, Record<string, number>>

/** Runs in the page before React: React tells its devtools hook of each commit. */
const HOOK = `(() => {
  const PARTS = { Aside: 'sidebar', Sidebar: 'sidebar', Rail: 'sidebar', Transcript: 'transcript', SessionComposer: 'box' }
  const fresh = () => ({ sidebar: {}, transcript: {}, box: {}, rest: {} })
  window.drawn = fresh()
  window.newDrawn = () => { const was = window.drawn; window.drawn = fresh(); return was }
  const nameOf = (type) => typeof type === 'function' ? type.displayName || type.name : type && (type.displayName || nameOf(type.type || type.render))
  const walk = (fiber, part) => {
    for (; fiber; fiber = fiber.sibling) {
      const name = [0, 1, 11, 14, 15].includes(fiber.tag) ? nameOf(fiber.type) || '?' : undefined
      const here = (name && PARTS[name]) || part
      const was = fiber.alternate
      // The clock of the line that says what the agent does ticks by itself.
      if (name === 'NowLine') continue
      if (name && was && fiber.flags & 1) window.drawn[here][name] = (window.drawn[here][name] || 0) + 1
      // A part whose children are the same ones did not draw below here.
      if (was && fiber.child !== was.child) walk(fiber.child, here)
    }
  }
  window.__REACT_DEVTOOLS_GLOBAL_HOOK__ = { supportsFiber: true, renderers: new Map(), inject: () => 1, onCommitFiberUnmount() {}, onPostCommitFiberRoot() {}, onCommitFiberRoot: (_, root) => walk(root.current, 'rest') }
})()`

const problems: string[] = []
const folderOf = await buildPage({ names: true })
/** As it ships. The names that count draws add some 30 KB, so the size is not read off the page above. */
const shipped = await buildPage({ name: 'shipped' })
const fake = await startFake({ page: folderOf.folder })
const serves = await startFake({ page: shipped.folder })
const browser = await openBrowser()
try {
  // Side by side, each in a browser window of its own. What goes on where another one ended is in one row with it.
  await Promise.all(
    [[counts, repaints], [longList], [heavy, turns], [sizes]].map(async (row) => {
      const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, reducedMotion: 'reduce' })
      page.setDefaultTimeout(30_000)
      for (const part of row) await part(page)
    }),
  )
} finally {
  await Promise.all([browser.close(), fake.close(), serves.close(), folderOf.remove(), shipped.remove()])
}
if (problems.length) console.error(problems.join('\n'))
process.exit(problems.length ? 1 : 0)

async function counts(page: Page) {
  await page.addInitScript(HOOK)
  // The page takes the world of its tab's name, and the agent below works in the same one.
  await page.addInitScript("sessionStorage.setItem('nexus.tab', 'draws')")
  await page.goto(`${fake.origin}/?world=long#/session/cs_long`)
  await page.getByRole('log').getByText(/Module 150 uses/).waitFor()
  const agent = await fake.agent(fake.at('long', 'draws'))
  const still = async () => {
    // Ends when nothing drew for a while: fonts, colours and parts fetched ahead come first.
    for (let quiet = 0; quiet < 4; ) {
      await page.waitForTimeout(100)
      const drawn = await page.evaluate<Drawn>('window.newDrawn()')
      // Colours come from a worker, whenever it is ready.
      const plain = await page.evaluate(`[...document.querySelectorAll('[data-streamdown="code-block-body"]:not([inert] *)')].some((code) => !/--sdm-c:\\s*#/.test(code.innerHTML))`)
      quiet = !plain && Object.values(drawn).every((part) => Object.keys(part).length === 0) ? quiet + 1 : 0
    }
  }
  /** A clock or a list that is asked for again can draw in one round. What the act itself draws is in all: the fewest counts. */
  const measure = async (name: string, act: () => Promise<unknown>, { times = 1, between = still }: { times?: number; between?: () => Promise<unknown> } = {}) => {
    const rounds: Drawn[] = []
    for (let round = 0; round < 3; round++) {
      await between()
      await page.evaluate('window.newDrawn()')
      await act()
      await page.waitForTimeout(400)
      rounds.push(await page.evaluate<Drawn>('window.newDrawn()'))
    }
    const sum = (part: Record<string, number>) => Object.values(part).reduce((sum, n) => sum + n, 0)
    for (const part of Object.keys(LIMITS[name]!) as Part[]) {
      const drawn = rounds.map((round) => round[part]).sort((a, b) => sum(a) - sum(b))[0]!
      const total = Math.ceil(sum(drawn) / times)
      const what = Object.entries(drawn).sort(([, a], [, b]) => b - a).map(([one, n]) => `${one} ${n}`).join(', ')
      if (process.env.DRAWS) console.log(`${name}, ${part}: ${total}${what && ` (${what})`}`)
      // Nothing drew where something must: the check looks at the wrong thing.
      if (total === 0 && LIMITS[name]![part] > 2) problems.push(`${name} drew nothing in the ${part}. Did it happen? Names may have changed: see PARTS.`)
      if (total > LIMITS[name]![part]) problems.push(`${name} drew ${total} components of the ${part}, and ${LIMITS[name]![part]} is the limit: ${what}`)
    }
  }

  await still()
  const box = page.locator('main textarea:not([inert] *)')
  await box.pressSequentially('ab')
  await measure('one key', () => box.press('c'))
  await box.fill('')

  const log = page.getByRole('log')
  await log.hover()
  await page.mouse.wheel(0, -1500)
  // One step. The browser cuts a turn of the wheel in one to three, by how busy the computer is.
  await measure('one scroll', () => log.evaluate((one) => one.scrollBy(0, -120)))
  await page.mouse.wheel(0, 5000)
  await still()

  // It begins to work: each round another one.
  const others = ['cs_7', 'cs_8', 'cs_9']
  await measure('another session changes', () => agent.emit(others.shift()!, { kind: 'turnStart', turnId: 'turn_other' }))
  await still()

  await agent.emit('cs_long', { kind: 'user', text: 'Say more' })
  await agent.emit('cs_long', { kind: 'turnStart', turnId: 'turn_draws' })
  let said = 'A first paragraph.\n\nThe agent writes '
  await agent.delta('cs_long', 'm_draws', said)
  await log.getByText('The agent writes').waitFor()
  await page.waitForTimeout(500)
  const WORDS = ['one ', 'word ', 'after ', 'the ', 'other. ']
  await measure(
    'one token',
    async () => {
      for (const word of WORDS) {
        await agent.delta('cs_long', 'm_draws', word, said.length)
        said += word
        await log.getByText(said.split('\n').at(-1)!.trim()).waitFor()
      }
    },
    // While an answer streams there is always something to draw.
    { times: WORDS.length, between: () => page.waitForTimeout(300) },
  )
  await agent.emit('cs_long', { kind: 'text', id: 'm_draws', text: said })
  await agent.emit('cs_long', { kind: 'turnEnd', turnId: 'turn_draws', status: 'completed' })

  // ---- Elsewhere, and back

  await still()
  /** From the change of the address to the picture that has the last words of the session in it. */
  const goTo = (session: string, words: string) => page.evaluate<{ pictures: number; elements: number }>(`(async () => {
    let elements = 0
    const seen = new MutationObserver((all) => all.forEach((one) => one.addedNodes.forEach((node) => node instanceof Element && (elements += 1 + node.getElementsByTagName('*').length))))
    seen.observe(document.querySelector('main'), { subtree: true, childList: true })
    location.hash = '/session/${session}'
    let pictures = 0
    const there = () => [...document.querySelectorAll('main [role=log]')].some((log) => log.offsetHeight > 0 && log.innerText.includes(${JSON.stringify(words)}))
    do { await new Promise(requestAnimationFrame); pictures++ } while (!there() && pictures < 600)
    await new Promise((done) => setTimeout(done, 500))
    seen.disconnect()
    return { pictures, elements }
  })()`)
  await goTo('cs_20', 'Hi.')
  await still()
  await agent.emit('cs_long', { kind: 'user', text: 'More still' })
  await agent.emit('cs_long', { kind: 'turnStart', turnId: 'turn_hidden' })
  await agent.delta('cs_long', 'm_hidden', 'Nobody sees this ')
  await still()
  await measure('one token of a hidden session', async () => {
    for (const word of WORDS) {
      await agent.delta('cs_long', 'm_hidden', word)
      await page.waitForTimeout(60)
    }
  })
  await agent.emit('cs_long', { kind: 'text', id: 'm_hidden', text: 'Nobody saw this come.' })
  await agent.emit('cs_long', { kind: 'turnEnd', turnId: 'turn_hidden', status: 'completed' })
  await still()
  // With what came meanwhile, and once more with nothing new.
  const back = [await goTo('cs_long', 'Nobody saw this come.')]
  await still()
  await goTo('cs_20', 'Hi.')
  await still()
  back.push(await goTo('cs_long', 'Nobody saw this come.'))
  if (process.env.DRAWS) console.log(`back to a session: ${back.map(({ pictures, elements }) => `${pictures} pictures, ${elements} elements`).join('; ')}`)
  for (const { pictures } of back) if (pictures > BACK.pictures) problems.push(`Going back to a session took ${pictures} pictures, and ${BACK.pictures} is the limit. Is its view still kept? See app/Views.tsx.`)
  if (back[1]!.elements > BACK.elements) problems.push(`Going back to a session with nothing new made ${back[1]!.elements} elements, and ${BACK.elements} is the limit. See app/Views.tsx.`)
  for (let n = 21; n < 27; n++) await goTo(`cs_${n}`, 'Hi.')
  const views = await page.locator('main [data-view]').count()
  if (process.env.DRAWS) console.log(`views in the page: ${views}`)
  if (views !== VIEWS) problems.push(`${views} views are in the page, and it must be ${VIEWS}: the one on screen and the last three.`)
}

/**
 * What makes the window draw again and again while an agent works, whatever React does. The screen's own rate is too
 * often for a mark that turns for minutes: it ticks in steps. A mask on a list that scrolls draws all of it each time.
 */
async function repaints(page: Page) {
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  await page.waitForTimeout(200)
  const found = await page.evaluate<{ endless: number; smooth: string[]; masked: string[] }>(`(() => {
    const endless = document.getAnimations().filter((one) => one.effect.getTiming().iterations === Infinity)
    const smooth = endless.filter((one) => !getComputedStyle(one.effect.target, one.effect.pseudoElement).animationTimingFunction.startsWith('steps')).map((one) => one.animationName)
    const masked = [...document.querySelectorAll('.scroll-y')].filter((one) => getComputedStyle(one).maskImage !== 'none').map((one) => one.getAttribute('aria-label') || one.className)
    return { endless: endless.length, smooth, masked }
  })()`)
  if (process.env.DRAWS) console.log(`endless animations: ${found.endless}, not in steps: ${found.smooth.join(', ') || 'none'}; masked lists: ${found.masked.join(', ') || 'none'}`)
  if (found.endless === 0) problems.push('Nothing turns while the agent works. Did the turn run?')
  for (const name of new Set(found.smooth)) problems.push(`The animation "${name}" never ends and ticks with the screen. Give it steps(), about 20 a second.`)
  for (const name of found.masked) problems.push(`The list "${name}" scrolls under a mask. Fade its ends with gradients of the pane's colour.`)
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await arrives(page)
  await blurs(page)
}

/** A row that comes into a list is styled, and the other rows of the list are not: our styles can have it otherwise. */
async function arrives(page: Page) {
  const devtools = await page.context().newCDPSession(page)
  const styled: number[] = []
  devtools.on('Tracing.dataCollected', ({ value }) => {
    for (const one of value as unknown as { name: string; args: { elementCount?: number } }[]) if (one.name === 'UpdateLayoutTree') styled.push(one.args.elementCount ?? 0)
  })
  await page.evaluate(`(() => {
    const row = () => {
      const one = document.createElement('div')
      one.innerHTML = '<div class="prose"><div><h2 data-streamdown="heading-2">a</h2><p>b</p><ul><li>c</li><li>d</li></ul></div></div><button>e</button>'
      return one
    }
    const list = document.createElement('div')
    list.id = 'arrives'
    list.append(...Array.from({ length: 100 }, row))
    document.body.append(list)
    window.oneMore = () => (list.prepend(row()), list.offsetHeight)
  })()`)
  await page.waitForTimeout(300)
  await devtools.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { includedCategories: ['devtools.timeline'] } })
  await page.evaluate('window.oneMore()')
  const over = new Promise<void>((done) => devtools.once('Tracing.tracingComplete', () => done()))
  await devtools.send('Tracing.end')
  await over
  await devtools.detach()
  await page.evaluate(`document.querySelector('#arrives').remove()`)
  const most = Math.max(...styled)
  if (process.env.DRAWS) console.log(`one row into a list of 100: ${most} elements styled`)
  // 1,000 are in that list.
  if (!(most > 0 && most < 200)) problems.push(`One row that came into a list of 100 had ${most} elements styled, and 200 is the limit. A style with a \`+\` or a \`~\` after a bare element does this: see docs/ARCHITECTURE.md, "What makes it slow".`)
}

/**
 * On a see-through window one blur of the page's own makes a Mac draw the whole window for each picture, instead of only
 * moving what is drawn. So only what the person opens has one. Looked at where most lies over the text: scrolled up.
 */
async function blurs(page: Page) {
  const seen = () =>
    page.evaluate<string[]>(`[...document.querySelectorAll('*')].filter((one) => getComputedStyle(one).backdropFilter !== 'none').map((one) => {
      const { width, height } = one.getBoundingClientRect()
      return (one.getAttribute('aria-label') || one.getAttribute('role') || String(one.className).slice(0, 60)) + ', ' + Math.round(width) + ' by ' + Math.round(height)
    })`)
  await page.evaluate(`location.hash = '/session/cs_long'`)
  await page.locator('[role=log]:not([inert] *)').getByText('Nobody saw this come.').waitFor()
  await page.evaluate(`document.documentElement.toggleAttribute('data-glass', true)`)
  // With the wheel: a scroll that no person made goes back to the end.
  await page.locator('[role=log]:not([inert] *)').hover()
  await page.mouse.wheel(0, -2600)
  await page.getByRole('button', { name: 'Go to the end' }).waitFor()
  const rest = await seen()
  for (const one of rest) problems.push(`A blur is on the screen though nothing is open: ${one}. Take bg-lid instead of bg-menu floats: see "What makes it slow" in docs/ARCHITECTURE.md.`)
  // And the check sees one that is there.
  await page.getByRole('button', { name: 'Session options' }).locator('visible=true').first().click()
  await page.getByRole('menu').waitFor()
  const open = await seen()
  if (process.env.DRAWS) console.log(`blurs in a see-through window: ${rest.join('; ') || 'none'}; with a menu: ${open.join('; ')}`)
  if (open.length === rest.length) problems.push('A menu on a see-through window blurs nothing under it.')
  await page.keyboard.press('Escape')
  // The app keeps the place in a session, and what comes next looks for its last words.
  const toEnd = page.getByRole('button', { name: 'Go to the end' })
  await toEnd.click()
  await toEnd.waitFor({ state: 'detached' })
  await page.evaluate(`document.documentElement.toggleAttribute('data-glass', false)`)
}

/** A project of 1,000 sessions, opened up: the rows near what the person sees are in the page, and a selection with Shift counts all. */
async function longList(page: Page) {
  await page.goto('about:blank')
  await page.addInitScript(`(() => {
    window.loose = 0
    const look = () => {
      window.loose = Math.max(window.loose, document.querySelectorAll('nav section[aria-label="No project"] [data-session]').length)
      requestAnimationFrame(look)
    }
    requestAnimationFrame(look)
  })()`)
  await page.goto(`${fake.origin}/?world=many#/`)
  const list = page.getByRole('navigation', { name: 'Sessions' })
  const rows = list.locator('[data-session]')
  // Its own button: the short projects have one too.
  await list.getByRole('region', { name: 'project-1', exact: true }).getByRole('button', { name: /^Show \d+ more$/ }).click()
  await page.waitForTimeout(500)
  const loose = [await page.evaluate<number>('window.loose'), await list.getByRole('region', { name: 'No project', exact: true }).locator('[data-session]').count()] as const
  if (loose[0] > loose[1]) problems.push(`While the lists came in, ${loose[0]} sessions stood under "No project", and ${loose[1]} belong there. See isListed in models/sessions/lists.ts.`)
  const top = await rows.count()
  const first = rows.first().getByRole('button').first()
  await first.click({ modifiers: ['ControlOrMeta'] })
  // To the middle of the long project, where other rows are in the page.
  const scroller = list.locator('.scroll-y').first()
  await page.waitForFunction(() => document.querySelector('nav[aria-label="Sessions"] .scroll-y')!.scrollHeight > 8000)
  await scroller.evaluate((one) => one.scrollTo(0, 6000))
  await page.waitForTimeout(500)
  const middle = await rows.count()
  const seen = await rows.evaluateAll((all) => all.findIndex((one) => one.getBoundingClientRect().top > 300))
  await rows.nth(seen).getByRole('button').first().click({ modifiers: ['Shift'] })
  const picked = Number((await list.getByText(/^\d+ selected$/).textContent())!.split(' ')[0])
  if (process.env.DRAWS) console.log(`a long list: ${top} rows in the page, ${middle} in its middle, ${picked} selected across it`)
  for (const count of [top, middle]) if (count > ROWS) problems.push(`A list of 1,000 sessions has ${count} rows in the page, and ${ROWS} is the limit. See Rows.tsx in the sidebar.`)
  if (picked < 150) problems.push(`Shift over about 180 rows of a long list selected ${picked}, at ${await scroller.evaluate((one) => Math.round(one.scrollTop))} px of the list. The rows out of sight count too: see select.ts.`)
}

/** Into Settings and back (ui/Turn.tsx): one move that can turn round, and nothing of it stays. */
async function turns(page: Page) {
  const list = page.locator('nav[aria-label="Sessions"] #rail-panel .scroll-y').first()
  await page.evaluate(`location.hash = '/session/cs_l1'`)
  await page.getByRole('log').getByText('Hi.').waitFor()
  await list.evaluate((one) => one.scrollTo(0, 700))
  const look = () =>
    page.evaluate<{ ghosts: number; styled: number; moving: number; shown: string; focus: string }>(`(() => {
      const sides = [...document.querySelectorAll('nav[aria-label="Sessions"] > .relative > *, main > div > *')]
      const view = document.querySelector('main [data-view]:not([inert])')
      return {
        ghosts: sides.filter((one) => 'ghost' in one.dataset).length,
        styled: sides.filter((one) => one.hasAttribute('style')).length,
        moving: sides.flatMap((one) => [one, ...one.children]).flatMap((one) => one.getAnimations()).filter((one) => one.playState === 'running').length,
        shown: view?.dataset.view,
        focus: document.activeElement?.getAttribute('aria-label') ?? '',
      }
    })()`)
  const turn = async (where: 'settings' | 'session') => void (where === 'settings' ? await page.keyboard.press('ControlOrMeta+,') : await page.getByRole('button', { name: 'Back to app' }).evaluate((one: HTMLElement) => one.click()))
  const go = async (where: 'settings' | 'session') => (await turn(where), await page.evaluate('new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))'))
  // In every picture of the turn each half of the window shows the words of one side, in full: never none, never two.
  const watched = async (after: string, press: () => Promise<unknown>) => {
    await page.evaluate(`window.turnSeen = new Promise((done) => {
      const seen = [], from = performance.now()
      const look = () => {
        for (const [half, of] of [['list', 'nav[aria-label="Sessions"] > .relative > *'], ['page', 'main > div > *']]) {
          const boxes = (one) => (one.classList.contains('contents') ? [...one.children] : [one]).filter((box) => box.checkVisibility() && box.innerText.trim().length > 20)
          const sides = [...document.querySelectorAll(of)].map(boxes).filter((all) => all.length)
          const faded = sides.flat().some((box) => Number(getComputedStyle(box).opacity) < 1)
          if (sides.length !== 1 || faded) seen.push(half + ' at ' + Math.round(performance.now() - from) + ' ms: ' + (faded ? 'see-through' : sides.length + ' sides'))
        }
        if (performance.now() - from < 600) requestAnimationFrame(look)
        else done(seen)
      }
      requestAnimationFrame(look)
    }); 0`)
    await press()
    const seen = await page.evaluate<string[]>('window.turnSeen')
    if (seen.length) problems.push(`${after} the window blinks: ${seen.slice(0, 4).join(', ')}. What comes covers what was there at once, see ui/Turn.tsx.`)
  }
  const rests = async (after: string, shown: string) => {
    await page.waitForTimeout(500)
    const now = await look()
    if (now.ghosts || now.styled || now.moving || !now.shown.startsWith(shown)) problems.push(`${after} the window does not rest: ${JSON.stringify(now)}. See ui/Turn.tsx.`)
  }
  // The first time its code still loads.
  await watched('To Settings for the first time', () => turn('settings'))
  await page.getByRole('button', { name: 'Back to app' }).waitFor()
  await rests('After Settings', 'settings')
  await watched('Back from Settings', () => turn('session'))
  await rests('Back from Settings', 'cs_l1')
  await go('settings')
  // The new page takes keys from the first moment.
  await page.keyboard.press('/')
  const first = await look()
  if (first.focus !== 'Search settings') problems.push(`A key at the start of the turn to Settings did not reach it: "${first.focus}" has the focus.`)
  await rests('After Settings', 'settings')
  await go('session')
  await rests('Back from Settings', 'cs_l1')
  const at = await list.evaluate((one) => Math.round(one.scrollTop))
  if (at !== 700) problems.push(`The sidebar was at 700 px before Settings and is at ${at} after.`)
  await watched('To Settings', () => turn('settings'))
  await go('session')
  // Pressed again and again on the way.
  for (const where of ['settings', 'session', 'settings', 'session', 'settings', 'session'] as const) {
    await go(where)
    const { ghosts, styled } = await look()
    if (ghosts + styled > 4) problems.push(`Turns pile up: ${ghosts} and ${styled} parts leave at one time.`)
  }
  await rests('After six quick turns', 'cs_l1')
  // With less motion nothing travels.
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await turn('settings')
  const far = await page.evaluate<number>(`new Promise((done) => requestAnimationFrame(() => done(Math.max(0, ...[...document.querySelectorAll('main [data-view] > *, nav > .relative > *')].map((one) => Math.abs(Number.parseFloat(getComputedStyle(one).translate) || 0))))))`)
  if (far) problems.push(`With reduced motion the turn to Settings moves ${far} px.`)
  await rests('With reduced motion', 'settings')
}

/** What a start, a click on a tab and agents at work cost with a large account. A slow line, so its lists come one after the other. */
async function heavy(page: Page) {
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  await page.goto('about:blank')
  await page.addInitScript(`(() => {
    window.motions = 0
    window.sidebars = 0
    new MutationObserver((all) => all.forEach((one) => one.addedNodes.forEach((node) => node instanceof Element && (window.sidebars += node.matches('nav[aria-label="Sessions"]') ? 1 : node.querySelectorAll('nav[aria-label="Sessions"]').length)))).observe(document, { subtree: true, childList: true })
    const animate = Element.prototype.animate
    Element.prototype.animate = function (...all) {
      if (this.closest('nav')) window.motions++
      return animate.apply(this, all)
    }
  })()`)
  await page.goto(`${fake.origin}/?world=heavy#/`)
  const list = page.getByRole('navigation', { name: 'Sessions' })
  await list.getByRole('region', { name: 'project-1', exact: true }).waitFor({ state: 'attached' })
  await list.getByRole('region', { name: 'service-1', exact: true }).waitFor({ state: 'attached' })
  await page.waitForTimeout(1500)
  const motions = await page.evaluate<number>('window.motions')
  const sidebars = await page.evaluate<number>('window.sidebars')
  if (sidebars !== 1) problems.push(`A start made the sidebar ${sidebars} times. The window that is there stays when the app learns whose it is: see useDrawing in app/App.tsx.`)
  const count = async () => ({ rows: await list.locator('[data-session]').count(), projects: await list.locator('section:has([data-session])').count() })
  const top = await count()
  const asked = await list.getByRole('region').count()
  // To another tab and back. What a click makes is made before the next picture.
  const opens = await page.evaluate<number>(`(async () => {
    const pictures = async (count) => { while (count--) await new Promise(requestAnimationFrame) }
    document.querySelector('#rail-inbox').click()
    await pictures(20)
    let made = 0
    const seen = new MutationObserver((all) => all.forEach((one) => one.addedNodes.forEach((node) => node instanceof Element && (made += 1 + node.getElementsByTagName('*').length))))
    seen.observe(document.querySelector('nav'), { subtree: true, childList: true })
    document.querySelector('#rail-work').click()
    await pictures(20)
    seen.disconnect()
    return made
  })()`)
  await list.locator('.scroll-y').first().evaluate((one) => one.scrollTo(0, one.scrollHeight / 2))
  await page.waitForTimeout(500)
  const middle = await count()
  await list.locator('.scroll-y').first().evaluate((one) => one.scrollTo(0, 0))
  await page.waitForTimeout(1000)
  // New session, in a project whose agent and model are not read yet: the row under the message box is not empty meanwhile.
  // The first one of each server has nothing to show before its answer.
  await page.evaluate(`location.hash = '/?project=pr_l2'`)
  await page.locator('main [data-view="home"]').getByRole('button', { name: 'project-3', exact: true }).waitFor()
  await page.locator('main [data-view="home"]').getByRole('button', { name: /Opus/ }).waitFor()
  // Until this computer answers, the row still shows what the cloud said for the project before.
  await page.locator('main [data-view="home"]').getByRole('button', { name: 'Cloud', exact: true }).waitFor({ state: 'detached' })
  await page.waitForTimeout(300)
  await page.evaluate(`location.hash = '/session/cs_l1'`)
  await page.getByRole('log').getByText('Hi.').waitFor()
  const empty = await page.evaluate<number>(`(async () => {
    let empty = 0
    const waits = (node) => node instanceof Element && (node.matches('.animate-breathe') || node.querySelector('.animate-breathe'))
    const seen = new MutationObserver((all) => all.forEach((one) => one.addedNodes.forEach((node) => waits(node) && empty++)))
    seen.observe(document.querySelector('main'), { subtree: true, childList: true })
    location.hash = '/?project=pr_l1'
    await new Promise((done) => setTimeout(done, 1000))
    seen.disconnect()
    return empty
  })()`)
  await page.locator('main [data-view="home"] textarea').waitFor()
  if (empty) problems.push('New session showed an empty row under the message box before the agent and the model. What stood there last stays until the answer: see useStart in features/home/start.ts.')
  // The next start of the app: what New session showed last is there in each picture, from the first one on that has the box.
  await page.goto('about:blank')
  await page.addInitScript(`(() => {
    window.emptyRows = []
    const look = () => {
      const home = document.documentElement.hasAttribute('data-ready') && document.querySelector('main [data-view="home"]')
      if (home) window.emptyRows.push(!!home.querySelector('.animate-breathe') || !/Opus/.test(home.textContent))
      if (window.emptyRows.length < 60) requestAnimationFrame(look)
    }
    requestAnimationFrame(look)
  })()`)
  await page.goto(`${fake.origin}/?world=heavy#/`)
  await page.waitForFunction('window.emptyRows.length >= 60')
  const pictures = await page.evaluate<boolean[]>('window.emptyRows')
  if (pictures.some(Boolean)) problems.push(`New session had an empty row under the message box in ${pictures.filter(Boolean).length} of the first ${pictures.length} pictures after a start. The last choices are kept: see savedStarts in models/sessions/saved.ts.`)
  await list.getByRole('region', { name: 'project-1', exact: true }).waitFor({ state: 'attached' })
  await page.evaluate(`location.hash = '/session/cs_l1'`)
  await page.getByRole('log').getByText('Hi.').waitFor()
  await page.waitForTimeout(1500)
  const devtools = await page.context().newCDPSession(page)
  await devtools.send('Performance.enable')
  const layouts = async () => (await devtools.send('Performance.getMetrics')).metrics.find(({ name }) => name === 'LayoutCount')!.value
  // A clock that ticks can fall in one round. The marks are in all of them.
  let rest = Infinity
  for (let round = 0; round < 3; round++) {
    const before = await layouts()
    await page.waitForTimeout(2000)
    rest = Math.min(rest, (await layouts()) - before)
  }
  const turning = await page.evaluate<number>(`document.getAnimations().filter((one) => one.effect.getTiming().iterations === Infinity && one.effect.target.closest('nav')).length`)
  if (process.env.DRAWS) console.log(`a large account: ${top.rows} rows of ${top.projects} projects in the page, ${middle.rows} of ${middle.projects} in its middle, ${motions} motions at its start, ${opens} elements at a click on Work, ${rest} layouts in 2 s with ${turning} marks that turn`)
  if (asked < 50) problems.push(`The large account shows ${asked} projects. Did its lists come?`)
  if (turning === 0) problems.push('No mark turns in the large account. Does an agent work there?')
  const drawings = await page.evaluate<number>(`document.getAnimations().filter((one) => one.effect.getTiming().iterations === Infinity && one.effect.target instanceof SVGElement).length`)
  if (drawings) problems.push(`${drawings} drawings turn themselves, and an <svg> that turns wakes the page for each picture of the screen. Turn a box around it: see ui/Turning.tsx.`)
  for (const { rows, projects } of [top, middle]) if (rows > HEAVY.rows || projects > HEAVY.projects || rows === 0) problems.push(`A large account has ${rows} rows of ${projects} projects in the page, and ${HEAVY.rows} of ${HEAVY.projects} is the limit. A project out of sight is an empty box: see Group.tsx in the sidebar.`)
  if (opens > HEAVY.opens) problems.push(`A click on Work made ${opens} elements, and ${HEAVY.opens} is the limit. What is out of sight comes later: see Group.tsx in the sidebar.`)
  if (motions > HEAVY.motions) problems.push(`The sidebar moved ${motions} things while its lists came in, and ${HEAVY.motions} is the limit. A list that arrives is there at once: see \`from\` in ui/AnimatedList.tsx.`)
  if (rest > HEAVY.layouts) problems.push(`The page was laid out ${rest} times in 2 s while agents worked, and ${HEAVY.layouts} is the limit. Turn the whole <svg>, not a part of it: see ui/Turning.tsx.`)
  await page.emulateMedia({ reducedMotion: 'reduce' })
}

/** The scripts the page fetched, by when. */
async function sizes(page: Page) {
  const kb = async (path: string) => {
    await page.goto('about:blank')
    const files = new Set<string>()
    const seen = (url: string) => url.startsWith(`${serves.origin}/assets/`) && url.endsWith('.js') && files.add(new URL(url).pathname)
    const listen = (request: { url(): string }) => seen(request.url())
    page.on('request', listen)
    // Parts are fetched ahead when the app is idle. Those are not the first load.
    await page.addInitScript('window.requestIdleCallback = () => 0')
    // On the fake alone, the page itself runs the code that talks to the agent service. In the app the host does.
    await page.goto(`${serves.origin}/?world=long&nexus-elsewhere#${path}`)
    if (path === '/') await page.locator('html[data-ready]').waitFor()
    else await page.getByRole('log').getByText(/Module 150 uses/).waitFor()
    // A part can come after the text. The count is of all of them, on a slow machine as on a fast one.
    for (let was = -1; was !== files.size; await page.waitForTimeout(1500)) {
      was = files.size
      await page.waitForLoadState('load')
    }
    page.off('request', listen)
    const packed = await Promise.all([...files].map(async (file) => [file, gzipSync(await readFile(join(shipped.folder, file))).length] as const))
    if (process.env.DRAWS) console.log(packed.sort((a, b) => b[1] - a[1]).slice(0, 12).map(([file, size]) => `  ${Math.round(size / 1024)} KB ${file}`).join('\n'))
    return Math.round(packed.reduce((sum, [, size]) => sum + size, 0) / 1024)
  }
  for (const [name, path] of [['first load', '/'], ['with a session open', '/session/cs_long']] as const) {
    const size = await kb(path)
    if (process.env.DRAWS) console.log(`${name}: ${size} KB`)
    if (size > SIZES[name]) problems.push(`The page's ${name} is ${size} KB packed, and ${SIZES[name]} is the limit. Load what is large when it is used: part(() => import(…)).`)
  }
}
