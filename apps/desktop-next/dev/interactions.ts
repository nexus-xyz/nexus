import { mkdir, writeFile } from 'node:fs/promises'
import { loadavg } from 'node:os'
import { startFake } from './fake/server'
import { MANY } from './fake/worlds/busy'
import { launch, needScreen } from './launch'
import { pick, PROBE, sample, type Sample, summary } from './probe'

// `npx tsx dev/interactions.ts [only]` (after `npm run build`): what each main thing that a person does costs, from the
// input to the picture that shows its result, on a heavy account (`?world=day`). `THROTTLE=4` slows the page's thread
// four times. The numbers go to out/interactions-<throttle>.json.

needScreen()
const THROTTLE = Number(process.env.THROTTLE ?? 1)
const only = process.argv[2]
/** One group at a time keeps each turn on a shared computer short: start, open, switch, type, menus, settings, tools, sidebar, scroll. */
const group = (name: string) => !process.env.GROUP || process.env.GROUP === name
const fake = await startFake()
const starts: number[] = []
if (group('start')) {
  for (let i = 0; i < 5; i++) {
    const one = await launch(fake.at('day', `start${i}`))
    starts.push(one.usable)
    await one.close()
  }
}
const { page, close, app } = await launch(fake.at('day'))
await app.context().addInitScript(PROBE)
const cdp = await app.context().newCDPSession(page)
await cdp.send('Performance.enable')
page.setDefaultTimeout(40_000)
const errors: string[] = []
page.on('pageerror', (error) => errors.push(String(error)))
const failed: string[] = []
const rows: (ReturnType<typeof summary> & { load: number })[] = []
const flows: Record<string, unknown>[] = []

const wait = (ms: number) => page.waitForTimeout(ms)
const LOG = `[...document.querySelectorAll('[role=log]')].find((one) => !one.closest('[inert]'))`
const VIEW = (id: string) => `document.querySelector('main [data-view]:not([inert])')?.dataset.view?.includes('${id}')`
const shows = (id: string, words: string) => `${VIEW(id)} && (${LOG})?.textContent.includes(${JSON.stringify(words)})`
const go = (path: string) => page.evaluate((to) => void (location.hash = to), path)
const goNow = (path: string) => page.evaluate((to) => { window.probe.t0 = performance.now(); location.hash = to }, path)
const reload = async () => {
  await page.reload()
  await page.locator('html[data-ready]').waitFor()
  await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: /^Check every part/ }).waitFor()
  await wait(1_500)
}
const home = async () => {
  await go('/')
  await wait(150)
}
const box = () => page.locator('main textarea[data-composer]:not([inert] *)')

async function row(name: string, n: number, test: (i: number) => string, act: (i: number) => Promise<unknown>, { before, after, rest }: { before?: (i: number) => Promise<unknown>; after?: (i: number) => Promise<unknown>; rest?: number } = {}) {
  if (only && !name.includes(only)) return
  const all: Sample[] = []
  try {
    for (let i = 0; i < n; i++) {
      await before?.(i)
      all.push(await sample(page, cdp, test(i), () => act(i), rest))
      await after?.(i)
    }
  } catch (error) {
    failed.push(`${name}: ${String(error).split('\n')[0]}`)
    await mkdir('out', { recursive: true })
    await page.screenshot({ path: `out/interactions-failed-${failed.length}.png` })
    await page.keyboard.press('Escape')
  }
  if (!all.length) return
  rows.push({ ...summary(name, all), load: Math.round(loadavg()[0]! * 10) / 10 })
  console.log(JSON.stringify(rows.at(-1)))
}

/** Frames, long tasks and commits while something goes on for a while. */
async function flow(name: string, act: () => Promise<unknown>) {
  if (only && !name.includes(only)) return
  try {
    const metric = async () => Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map((one) => [one.name, one.value]))
    const from = await page.evaluate(() => {
      const { probe } = window
      probe.keys = []
      probe.key ??= (event: KeyboardEvent) => requestAnimationFrame(() => setTimeout(() => probe.keys.push(performance.now() - event.timeStamp)))
      addEventListener('keydown', probe.key!, true)
      return { at: performance.now(), commits: probe.commits }
    })
    const before = await metric()
    await act()
    const after = await metric()
    const seen = await page.evaluate(({ at, commits }) => {
      const { probe } = window
      removeEventListener('keydown', probe.key!, true)
      const frames = probe.frames.filter((one) => one >= at)
      return { frames: frames.slice(1).map((one, i) => one - frames[i]!), ms: performance.now() - at, commits: probe.commits - commits, keys: probe.keys, long: probe.long.filter(([start]) => start >= at).map(([, ms]) => ms) }
    }, from)
    const round = (value: number) => Math.round(value * 10) / 10
    const spent = (key: string) => (after[key]! - before[key]!) * 1000
    flows.push({
      name,
      seconds: round(seen.ms / 1000),
      frame: { p50: round(pick(seen.frames, 0.5)), p95: round(pick(seen.frames, 0.95)), worst: round(pick(seen.frames, 1)) },
      dropped: seen.frames.reduce((sum, one) => sum + Math.max(0, Math.round(one / (1000 / 60)) - 1), 0),
      longTasks: seen.long.length,
      longest: Math.round(Math.max(0, ...seen.long)),
      commitsPerS: round(seen.commits / (seen.ms / 1000)),
      busyPct: Math.round((spent('TaskDuration') / seen.ms) * 100),
      scriptPct: Math.round((spent('ScriptDuration') / seen.ms) * 100),
      layoutPct: Math.round(((spent('LayoutDuration') + spent('RecalcStyleDuration')) / seen.ms) * 100),
      ...(seen.keys.length && { keyMs: { n: seen.keys.length, p50: round(pick(seen.keys, 0.5)), p95: round(pick(seen.keys, 0.95)), worst: round(pick(seen.keys, 1)) } }),
      load: round(loadavg()[0]!),
    })
    console.log(JSON.stringify(flows.at(-1)))
  } catch (error) {
    failed.push(`${name}: ${String(error).split('\n')[0]}`)
    await page.screenshot({ path: `out/interactions-failed-${failed.length}.png` })
  }
}

const wheel = async (times: number, by: (i: number) => number, every = 30) => {
  await page.getByRole('log').locator('visible=true').first().hover()
  for (let i = 0; i < times; i++) {
    await page.mouse.wheel(0, by(i))
    await wait(every)
  }
}

await reload()
await cdp.send('Emulation.setCPUThrottlingRate', { rate: THROTTLE })
if (group('start')) {
  const again: number[] = []
  for (let i = 0; i < 6; i++) {
    await page.reload()
    await page.locator('html[data-ready]').waitFor()
    again.push(Math.round(await page.evaluate(() => performance.getEntriesByName('usable')[0]!.startTime)))
  }
  flows.push({ name: 'start', processToUsableMs: starts.map(Math.round), reloadToUsableMs: again, load: loadavg()[0] })
  console.log(JSON.stringify(flows.at(-1)))
  await reload()
}

const nav = () => page.getByRole('navigation', { name: 'Sessions' })
// Opening sessions.
if (group('open')) {
  await reload()
  await row('open: short session, first time', 15, (i) => shows(`cs_more_${i}`, 'Hi.'), (i) => goNow(`/session/cs_more_${i}`), { before: home })
  await reload()
  await row('open: 60 turns (420 rows), first time', 12, (i) => shows(MANY[i]!, `Step 60 of work ${i + 1} is done.`), (i) => goNow(`/session/${MANY[i]}`), { before: home })
  await row('open: 1,200 rows, first time', 8, () => shows('cs_long', 'Module 150 uses'), () => goNow('/session/cs_long'), { before: async () => { await reload(); await home() } })
  await row('open: 10,000 rows, first time', 8, () => shows('cs_huge', 'Part 1450 is checked'), () => goNow('/session/cs_huge'), { before: async () => { await reload(); await home() } })
}

// Switching.
if (group('switch')) {
  await reload()
  await go('/session/cs_long')
  await wait(1500)
  await go(`/session/${MANY[0]}`)
  await wait(1500)
  await row('switch: between two kept sessions', 20, (i) => (i % 2 ? shows(MANY[0]!, 'of work 1 is done') : shows('cs_long', 'Module 150 uses')), (i) => goNow(i % 2 ? `/session/${MANY[0]}` : '/session/cs_long'))
  await row('switch: to a session that is no longer kept', 18, (i) => shows(MANY[i % 6]!, `of work ${(i % 6) + 1} is done`), (i) => goNow(`/session/${MANY[i % 6]}`))
  await row('switch: click in the sidebar', 20, (i) => VIEW(MANY[i % 2]!), (i) => nav().getByRole('button', { name: new RegExp(`^Piece of work ${(i % 2) + 1}(?!\\d)`) }).first().click())
}

// Typing and sending.
if (group('type')) {
  await reload()
  const typing = (name: string, session: string, words: string) =>
    row(name, 25, (i) => `document.activeElement?.value?.length === ${i + 1}`, () => page.keyboard.press('a'), {
      before: async (i) => {
        if (i) return
        await go(`/session/${session}`)
        await page.getByText(words).locator('visible=true').first().waitFor()
        await box().fill('')
        await box().click()
      },
      after: async (i) => void (i === 24 && (await box().fill(''))),
      rest: 80,
    })
  await typing('type: composer, short session', 'cs_more_0', 'Hi.')
  await typing('type: composer, 1,200-row session', 'cs_long', 'Module 150 uses')
  await typing('type: composer, 10,000-row session', 'cs_huge', 'Part 1450 is checked')
  await row('send a message', 8, (i) => `(${LOG})?.textContent.includes('note ${i}.') && document.activeElement?.value === ''`, () => page.keyboard.press('Enter'), {
    before: async (i) => {
      await go('/session/cs_more_1')
      await page.getByRole('log').locator('visible=true').first().waitFor()
      await box().fill(`note ${i}.`)
      await box().click()
    },
    after: () => wait(5_000),
  })
}

// Menus, the model picker, search.
if (group('menus')) {
  await reload()
  await go('/session/cs_long')
  await wait(1500)
  const escape = async () => {
    await page.keyboard.press('Escape')
    await wait(250)
  }
  await row('menu: session options', 20, () => `!!document.querySelector('[role=menu]')`, () => page.getByRole('button', { name: 'Session options' }).locator('visible=true').first().click(), { after: escape })
  await row('menu: right-click a session', 20, () => `!!document.querySelector('[role=menu]')`, () => nav().getByRole('button', { name: /^Piece of work 1(?!\d)/ }).first().click({ button: 'right' }), { after: escape })
  await row('model picker: open', 20, () => `!!document.querySelector('[role=listbox][aria-label=Models] [role=option]')`, () => page.keyboard.press('Control+/'), { before: () => box().click(), after: escape })
  const field = () => page.getByRole('combobox', { name: 'Search or jump to' })
  await row('search palette: open', 20, () => `!!document.querySelector('[role=listbox][aria-label=Results] [role=option]')`, () => page.keyboard.press('Control+k'), { after: escape })
  await row('search palette: a key, 500 sessions', 20, (i) => `document.activeElement?.value?.length === ${(i % 10) + 1}`, (i) => page.keyboard.press('Earlier wo'[i % 10] === ' ' ? 'Space' : 'Earlier wo'[i % 10]!), {
    before: async (i) => {
      if (i % 10) return
      await escape()
      await page.keyboard.press('Control+k')
      await field().waitFor()
    },
    rest: 120,
  })
  await escape()
  await row('find in session: open', 15, () => `document.activeElement?.tagName === 'INPUT'`, () => page.keyboard.press('Control+f'), { after: escape })
}

// Settings.
if (group('settings')) {
  await reload()
  await row('settings: open', 15, () => `${VIEW('settings')} && !!document.querySelector('nav [aria-current], nav input')`, () => page.keyboard.press('Control+,'), { after: async () => { await go('/session/cs_long'); await wait(600) } })
  await row('settings: back to the session', 15, () => VIEW('cs_long'), () => page.keyboard.press('Escape'), { before: async () => { await page.keyboard.press('Control+,'); await wait(700) } })
}

// Terminal, changes (diff), splits.
if (group('tools')) {
  await reload()
  await go('/session/cs_bench')
  await wait(2500)
  const panel = `[...document.querySelectorAll('[role=tabpanel][aria-label="Terminal 1"]')].find((one) => one.checkVisibility() && !one.closest('[inert]'))`
  await page.keyboard.press('Control+Backquote')
  await page.getByRole('tabpanel', { name: 'Terminal 1' }).getByText('git status').first().waitFor().catch(() => failed.push('terminal did not open'))
  await page.keyboard.press('Control+Backquote')
  await wait(800)
  await row('terminal: show', 15, () => `!!(${panel})?.textContent.includes('git status')`, () => page.keyboard.press('Control+Backquote'), { after: async () => { await page.keyboard.press('Control+Backquote'); await wait(600) } })
  await row('terminal: a key to its echo', 25, (i) => `(${panel})?.textContent.includes('${'q'.repeat(i + 1)}')`, () => page.keyboard.press('q'), {
    before: async (i) => {
      if (i) return
      await page.keyboard.press('Control+Backquote')
      await wait(800)
      await page.getByRole('tabpanel', { name: 'Terminal 1' }).click()
    },
    rest: 80,
  })
  const diff = `[...document.querySelectorAll('aside, [role=tabpanel], main')].some((one) => one.checkVisibility() && !one.closest('[inert]') && one.textContent.includes('safeNext(url'))`
  await row('changes (diff): open', 15, () => diff, () => page.keyboard.press('Control+Shift+D'), {
    before: async (i) => {
      if (i) return
      await go('/session/cs_bench')
      await wait(800)
      // A shortcut in the terminal goes to the shell.
      if (await page.getByRole('tabpanel', { name: 'Terminal 1' }).isVisible()) await page.keyboard.press('Control+Backquote')
      await box().click()
    },
    after: async () => { await page.keyboard.press('Control+Shift+D'); await wait(600) },
  })
  await row('changes: split / unified', 12, (i) => `!![...document.querySelectorAll('[aria-label="${i % 2 ? 'Split view' : 'Unified view'}"]')].find((one) => one.checkVisibility())`, (i) => page.getByRole('button', { name: i % 2 ? 'Unified view' : 'Split view' }).click(), {
    before: async (i) => {
      if (i) return
      await page.keyboard.press('Control+Shift+D')
      await wait(1200)
    },
    rest: 300,
  })
  await go('/session/cs_bench')
}

// The sidebar with 500 sessions.
if (group('sidebar')) {
  await reload()
  await row('sidebar: show all of 500 sessions', 8, () => `!![...document.querySelectorAll('nav button')].find((one) => one.textContent === 'Show less')`, () => nav().getByRole('button', { name: /^Show \d{3} more$/ }).click(), {
    after: async (i) => {
      if (i === 7) return
      await nav().getByRole('button', { name: 'Show less' }).click()
      await wait(600)
    },
  })
  await flow('scroll: sidebar with 500 sessions', async () => {
    await nav().locator('.scroll-y').first().hover()
    for (let i = 0; i < 100; i++) {
      await page.mouse.wheel(0, i < 60 ? 600 : -900)
      await wait(30)
    }
  })
}

// Scrolling and streaming.
if (group('scroll')) {
  await reload()
  await go('/session/cs_long')
  await wait(2500)
  await flow('rest: 1,200 rows, nothing happens', () => wait(3_000))
  await flow('scroll: 1,200-row session', () => wheel(100, (i) => (i < 60 ? -700 : 1050)))
  await box().fill('stream')
  await box().press('Enter')
  await page.getByRole('heading', { name: 'Part 1', exact: true }).waitFor()
  await flow('stream: long answer, watched', () => wait(5_000))
  await flow('stream: typing meanwhile', () => box().pressSequentially('The person types while the agent writes. ', { delay: 100 }))
  await flow('stream: scrolling meanwhile', () => wheel(80, (i) => (i < 40 ? -400 : 600)))
  await box().fill('')
  await wait(20_000)

  // A very long history, all of it read.
  await go('/session/cs_huge')
  await wait(2500)
  await flow('scroll: 10,000 rows, up to the first (loads all)', async () => {
    await page.getByRole('log').locator('visible=true').first().hover()
    const end = Date.now() + 90_000
    while (Date.now() < end && !(await page.evaluate(`(${LOG}).scrollTop === 0 && (${LOG}).textContent.includes('Step 1:')`))) {
      for (let i = 0; i < 10; i++) await page.mouse.wheel(0, -8_000)
      await wait(30)
    }
  })
  await flow('scroll: 10,000 rows, all loaded', () => wheel(100, (i) => (i < 60 ? 700 : -1050)))
  await row('type: composer, 10,000 rows all loaded', 25, (i) => `document.activeElement?.value?.length === ${i + 1}`, () => page.keyboard.press('a'), {
    before: async (i) => {
      if (i) return
      await box().fill('')
      await box().click()
    },
    rest: 80,
  })
}

await close()
await fake.close()
const result = { at: new Date().toISOString(), throttle: THROTTLE, errors: [...new Set(errors)], failed, rows, flows }
await mkdir('out', { recursive: true })
await writeFile(`out/interactions-${THROTTLE}x-${process.env.GROUP ?? 'all'}${only ? `-${only.replace(/\W+/g, '')}` : ''}.json`, JSON.stringify(result, null, 1))
console.table(rows)
console.log(failed.join('\n') || 'all ran')
process.exit(0)
