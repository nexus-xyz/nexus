import { strict as assert } from 'node:assert'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import type { Page } from 'playwright-core'
import { openBrowser } from './browser'
import { pause, until as untilIn } from './desktop/lab'
import { startFake } from './fake/server'
import { type Phrase, type Speech, SPEECH_TOKEN, voiceFile } from './fake/speech'
import { launch, needScreen } from './launch'
import { buildPage } from './page'
import { hashOf } from './hash'
import { still } from './still'

// `npx tsx dev/voice.ts [browser|electron] [words of a check's name]`: dictation and voice calls, with a microphone that
// plays a sound file and a speech service that knows its sounds (dev/fake/speech.ts). In a browser, and in the real
// Electron window (`npm run build` first). `VOICE_SHOTS=<folder>` keeps a picture of each state, light and dark.

needScreen()
/** Long, for a computer that has much else to do. A check that passes does not wait for it. */
const PATIENCE = 30_000
const until = <T>(check: () => Promise<T> | T) => untilIn(check, PATIENCE)
const words = process.argv.slice(2)
const kinds = (['browser', 'electron'] as const).filter((kind) => !words.some((word) => ['browser', 'electron'].includes(word)) || words.includes(kind))
const asked = words.filter((word) => !['browser', 'electron'].includes(word))
const shots = process.env.VOICE_SHOTS

interface Lab {
  page: Page
  kind: 'browser' | 'electron'
  /** What the speech service heard and said so far. */
  speech(): Promise<Speech>
  shot(name: string): Promise<void>
  /** How long the agent takes for each thing, from now on. */
  pace(factor: number): Promise<void>
}
interface Check {
  /** What the microphone hears, in seconds from when it opens. A phrase counts once, though the file plays again. */
  says?: readonly { at: number; say: Phrase }[]
  speech?: Partial<Speech>
  path?: string
  /** What this device remembers. */
  saved?: Record<string, unknown>
  only?: Lab['kind']
  denied?: boolean
  run(lab: Lab): Promise<unknown>
}

const button = (page: Page, name: string | RegExp) => page.locator('[data-view]:not([inert])').getByRole('button', { name, exact: typeof name === 'string' })
const box = (page: Page) => page.locator('main textarea:not([inert] *)').last()
const pane = (page: Page) => page.locator('[data-voice-pane]')
const foot = (page: Page, name: string) => page.locator(`[data-voice-foot="${name}"]`)
// The word before fades out beside the new one, after it.
const word = (page: Page, says: string | RegExp, timeout = PATIENCE) => page.locator('[data-voice-word]').getByText(says, { exact: typeof says === 'string' }).first().waitFor({ timeout })
const LOGIN = '/session/cs_login'
const talk = async ({ page }: Lab) => {
  await button(page, 'Talk to Nexus').click()
  await pane(page).waitFor()
}

const checks: Record<string, Check> = {
  'dictation: words appear as they are spoken, at the caret, and nothing is sent': {
    path: LOGIN,
    says: [
      { at: 0.6, say: 'Fix the login redirect' },
      { at: 2.6, say: 'Then run all the tests' },
    ],
    run: async ({ page, speech, shot }) => {
      await box(page).fill('Please: . Thanks')
      await box(page).evaluate((field: HTMLTextAreaElement) => field.setSelectionRange(7, 7))
      // The first use loads it: the view must stay on the screen meanwhile.
      await page.evaluate(() => {
        const seen = window as { hid?: number }
        seen.hid = 0
        new MutationObserver((all) => all.forEach(({ target }) => (target as HTMLElement).style.display === 'none' && seen.hid!++)).observe(document.body, { subtree: true, attributes: true, attributeFilter: ['style'] })
      })
      await button(page, /^Dictate/).click()
      await page.locator('[data-listening]').waitFor()
      assert.equal(await page.evaluate(() => (window as { hid?: number }).hid), 0, 'the view hid while dictation loaded')
      // The first words, before the turn has ended.
      await until(async () => assert.match(await box(page).inputValue(), /^Please: fix the login/))
      await shot('dictation-listening')
      await until(async () => assert.equal(await box(page).inputValue(), 'Please: Fix the login redirect Then run all the tests . Thanks'))
      await page.keyboard.press('Escape')
      await page.locator('[data-listening]').waitFor({ state: 'detached' })
      await until(async () => assert.equal((await speech()).open, 0))
      assert.deepEqual((await speech()).heard, ['Fix the login redirect', 'Then run all the tests'])
      assert.equal(await page.getByRole('log').getByText('Then run all the tests').count(), 0)
    },
  },
  'dictation: the box says when to speak': {
    path: LOGIN,
    says: [{ at: 3, say: 'Fix the login redirect' }],
    run: async ({ page, shot }) => {
      await page.evaluate(() => {
        const seen = window as { said?: string[] }
        const said: string[] = (seen.said = [])
        const field = Array.from(document.querySelectorAll('main textarea')).at(-1)!
        new MutationObserver(() => said.push(field.getAttribute('placeholder')!)).observe(field, { attributes: true, attributeFilter: ['placeholder'] })
      })
      await button(page, /^Dictate/).click()
      await page.locator('[data-listening=ready]').waitFor()
      assert.equal(await box(page).getAttribute('placeholder'), 'Speak now')
      assert.deepEqual((await page.evaluate(() => (window as { said?: string[] }).said))?.slice(0, 2), ['Starting…', 'Speak now'])
      await shot('dictation-speak-now')
      await button(page, 'Stop dictating').hover()
      const hint = await page.getByRole('tooltip').innerText()
      await shot('dictation-stop')
      assert.match(hint, /Stop dictating/)
      await until(async () => assert.match(await box(page).inputValue(), /^fix the/i))
      await shot('dictation-voice')
      await button(page, 'Stop dictating').click()
      await box(page).fill('')
      // It listens a moment longer, for the last words.
      await until(async () => assert.notEqual(await box(page).getAttribute('placeholder'), 'Speak now'))
    },
  },
  'dictation: the shortcut starts and stops it, and the last words still come': {
    path: LOGIN,
    says: [{ at: 0.6, say: 'Fix the login redirect' }],
    run: async ({ page, speech }) => {
      await box(page).focus()
      await page.keyboard.press('ControlOrMeta+Shift+Y')
      await until(async () => assert.match(await box(page).inputValue(), /^fix the/))
      await page.keyboard.press('ControlOrMeta+Shift+Y')
      await until(async () => assert.match(await box(page).inputValue(), /^Fix the login/))
      await until(async () => assert.equal((await speech()).open, 0))
    },
  },
  'dictation: a silent microphone says so, and the list has every one': {
    path: LOGIN,
    says: [],
    run: async ({ page, shot }) => {
      await button(page, /^Dictate/).click()
      await page.locator('[data-dictation-note]').getByText('No sound from this microphone').waitFor()
      await shot('dictation-silent')
      await page.locator('[data-dictation-note]').getByRole('button', { name: 'Choose a microphone' }).click()
      await page.getByRole('menuitemcheckbox', { name: /^System default/ }).waitFor()
      await until(async () => assert.ok((await page.getByRole('menuitemcheckbox').count()) >= 2))
      await shot('dictation-microphones')
      await page.getByRole('menuitemcheckbox').nth(1).click()
      assert.ok(await page.evaluate(() => JSON.parse(localStorage.getItem('nexus.microphone')!).name))
    },
  },
  'dictation: a chosen microphone that is gone falls back': {
    path: LOGIN,
    says: [{ at: 0.6, say: 'Fix the login redirect' }],
    saved: { microphone: { id: 'gone', name: 'Studio Mic' } },
    run: async ({ page, shot }) => {
      await button(page, /^Dictate/).click()
      await until(async () => assert.match(await box(page).inputValue(), /^Fix the login redirect/))
      assert.equal(await page.locator('[data-dictation-note]').count(), 0)
      await shot('dictation-fell-back')
    },
  },
  'a refusal says why, and the button is well again by itself': {
    speech: { spent: true },
    run: async ({ page }) => {
      await button(page, /^Dictate/).click()
      await page.locator('[data-dictation-note]').getByText('Dictation needs a short break. Try again in a few minutes.').waitFor()
      await page.locator('[data-dictation-note]').waitFor({ state: 'detached' })
      await button(page, /^Dictate/).waitFor()
    },
  },
  'dictation: no speech service is said over the box': {
    path: LOGIN,
    says: [],
    speech: { none: true },
    run: async ({ page, shot }) => {
      await button(page, /^Dictate/).click()
      await page.locator('[data-dictation-note]').getByText("Dictation isn't available here").waitFor()
      await shot('dictation-unavailable')
    },
  },
  'dictation: one at a time, and a side chat has its own': {
    path: LOGIN,
    says: [
      { at: 0.6, say: 'Fix the login redirect' },
      { at: 2.6, say: 'Then run all the tests' },
    ],
    run: async ({ page, speech, shot }) => {
      await box(page).fill('/side')
      await box(page).press('Enter')
      const pane = page.locator('[data-drop-zone]')
      const aside = pane.locator('textarea')
      await aside.waitFor()
      await button(page, /^Dictate/).first().click()
      await until(async () => assert.match(await box(page).inputValue(), /^Fix the login/i))
      // The other box takes over: the first keeps what it has, and hears nothing more.
      await pane.getByRole('button', { name: /^Dictate/ }).click()
      await until(async () => assert.match(await aside.inputValue(), /the/i))
      const kept = await box(page).inputValue()
      assert.equal(await page.locator('[data-listening]').count(), 1)
      assert.equal((await speech()).open, 1)
      await shot('dictation-side-chat')
      await page.keyboard.press('Escape')
      await until(async () => assert.equal((await speech()).open, 0))
      assert.equal(await box(page).inputValue(), kept)
      assert.equal(await page.getByRole('log').getByText('Fix the login redirect', { exact: true }).count(), 0, 'it was sent')
    },
  },
  'dictation: a selected passage is answered by voice': {
    path: LOGIN,
    says: [{ at: 0.6, say: 'Say more' }],
    run: async ({ page, shot }) => {
      await page.getByText('All 48 tests pass.').selectText()
      await page.getByRole('toolbar', { name: 'Selected text' }).getByRole('button', { name: 'Reply by voice' }).click()
      const reply = page.getByRole('textbox', { name: 'Reply to the selected text' })
      await until(async () => assert.match(await reply.inputValue(), /^Say more/))
      await shot('dictation-reply')
      await page.keyboard.press('Enter')
      await reply.waitFor({ state: 'detached' })
      await page.locator('main').getByText('Say more').first().waitFor()
    },
  },
  'dictation: the microphone is refused': {
    path: LOGIN,
    only: 'browser',
    denied: true,
    run: async ({ page, shot }) => {
      await button(page, /^Dictate/).click()
      await page.locator('[data-dictation-note]').getByText("Nexus can't use the microphone").waitFor()
      assert.equal(await page.locator('[data-dictation-note] button').count(), 0, 'a web page cannot open the system settings')
      await shot('dictation-refused')
      await page.setViewportSize({ width: 390, height: 844 })
      await shot('dictation-refused-phone')
      const note = page.locator('[data-dictation-note]')
      assert.match(await note.innerText(), /browser's site settings/)
      assert.ok(await note.evaluate((el) => el.scrollWidth <= el.clientWidth))
    },
  },
  'voice: a spoken turn goes to the session, and the answer is said as it comes': {
    path: LOGIN,
    says: [{ at: 1, say: 'Fix the login redirect' }],
    run: async (lab) => {
      const { page, speech, shot, pace } = lab
      await pace(shots ? 12 : 4)
      await talk(lab)
      await word(page, 'Listening')
      await pane(page).getByText(/Mic is on/).waitFor()
      await shot('voice-listening')
      await page.locator('[data-voice-heard]').getByText('Fix the login redirect').waitFor()
      await page.getByRole('log').getByText('Fix the login redirect', { exact: true }).last().waitFor()
      await word(page, 'Thinking')
      await shot('voice-thinking')
      await pace(PACE)
      await word(page, 'Speaking')
      await until(async () => assert.match(await page.locator('[data-voice-said]').innerText(), /I looked at the code and made/))
      await shot('voice-speaking')
      // Back to the person once all of it was said.
      await word(page, 'Listening')
      const { said, heard } = await speech()
      assert.deepEqual(heard, ['Fix the login redirect'])
      assert.equal(said[0], 'I looked at the code and made a small change.')
      assert.ok(said.some((line) => line.includes('The code is in the session')), said.join('|'))
      await foot(page, 'Mute').click()
      await word(page, 'Muted')
      await until(async () => assert.equal((await speech()).open, 0))
      await shot('voice-muted')
      await foot(page, 'Type').click()
      await page.getByRole('textbox', { name: 'Type to Nexus' }).waitFor()
      await shot('voice-type')
      await page.keyboard.press('Escape')
      await page.keyboard.press('Escape')
      await pane(page).waitFor({ state: 'detached' })
      const card = page.getByRole('region', { name: 'Voice call' })
      await card.getByText('Asked: Fix the login redirect').waitFor()
      await shot('voice-card')
      await card.getByRole('button', { name: /^Transcript/ }).click()
      await card.getByText(/^I looked at the code and made a small change\./).waitFor()
      await shot('voice-card-open')
    },
  },
  'voice: talking over Nexus stops it at once': {
    path: LOGIN,
    says: [],
    run: async (lab) => {
      const { page } = lab
      await talk(lab)
      // "Interrupted" is there for a moment only: a busy computer may look too late.
      await page.evaluate(() => {
        const seen = window as { words?: string[] }
        seen.words = []
        new MutationObserver(() => seen.words!.push(document.querySelector('[data-voice-word]')?.textContent ?? '')).observe(document.querySelector('[data-voice-pane]')!, { subtree: true, childList: true, characterData: true })
      })
      await foot(page, 'Type').click()
      await page.getByRole('textbox', { name: 'Type to Nexus' }).fill('Fix it')
      await page.keyboard.press('Enter')
      await page.keyboard.press('Escape')
      await foot(page, 'Mute').click()
      await foot(page, 'Unmute').click()
      await word(page, 'Speaking')
      await page.keyboard.press('Space')
      assert.equal(await foot(page, 'Unmute').count(), 0, 'Space muted the call instead of interrupting')
      // Then it listens. This microphone gives no sound at all, and the call says so after a while.
      await word(page, /^(Listening|Can't hear you)$/)
      assert.ok(await page.evaluate(() => (window as { words?: string[] }).words!.some((all) => all.includes('Interrupted'))), 'it was not interrupted')
    },
  },
  'voice: a call in New session starts the session, goes on elsewhere, and ends': {
    path: '/',
    says: [{ at: 1, say: 'Fix the login redirect' }],
    run: async (lab) => {
      const { page, shot, kind, pace, speech } = lab
      // The answer must still be coming when the person goes elsewhere.
      await pace(3)
      await box(page).fill('half a thought')
      await talk(lab)
      await shot('voice-new-session')
      await until(async () => assert.match(await hashOf(page), /^#\/session\//))
      const at = await hashOf(page)
      await page.evaluate(() => void (location.hash = '/session/cs_login'))
      await page.locator('[data-voice-away]').getByText(/^Voice call in/).waitFor()
      await pace(PACE)
      // The answer is said here too.
      await until(async () => assert.ok((await speech()).said.length > 0))
      await shot('voice-away')
      // Notices come at the right, 24 from the edge. End must stay in reach.
      const room = await page.locator('[data-voice-away]').getByRole('button', { name: 'End' }).evaluate((end) => window.innerWidth - end.getBoundingClientRect().right)
      assert.ok(room > 24 + NOTICE, `a notice would cover End: ${room}`)
      await page.locator('[data-voice-away]').getByRole('button', { name: 'Open' }).click()
      await until(async () => assert.equal(await hashOf(page), at))
      await pane(page).waitFor()
      if (kind === 'browser') {
        // No room beside the session: the call covers it.
        await page.setViewportSize({ width: 700, height: 760 })
        await shot('voice-narrow')
      }
      await foot(page, 'End').click()
      await pane(page).waitFor({ state: 'detached' })
    },
  },
  'voice: a card is only announced while "Answer requests by voice" is off': {
    path: LOGIN,
    says: [
      { at: 0.8, say: 'Ask permission for the install' },
      { at: 9, say: 'Approve' },
    ],
    run: async (lab) => {
      const { page, speech, shot } = lab
      await talk(lab)
      await word(page, 'Needs input')
      await shot('voice-needs-you')
      assert.ok((await speech()).said.some((line) => line.startsWith('The agent needs your input in the session')))
      await until(async () => assert.ok((await speech()).heard.includes('Approve')))
      // It went to the agent as words, and the card still waits.
      await page.getByRole('group', { name: 'Claude Code wants to run a command' }).waitFor()
    },
  },
  'voice: with it on, a risky command is read back whole and "approve" alone never runs it': {
    path: LOGIN,
    saved: { voice: { notes: false, cards: true } },
    says: [
      { at: 0.8, say: 'Ask permission for the install' },
      { at: 9, say: 'Approve' },
    ],
    run: async (lab) => {
      const { page, speech } = lab
      await talk(lab)
      await until(async () => assert.ok((await speech()).said.some((line) => line.includes('npm install && npm test'))))
      await until(async () => assert.ok((await speech()).said.includes("I'll leave it on the screen.")))
      await page.getByRole('group', { name: 'Claude Code wants to run a command' }).waitFor()
    },
  },
  'voice: with it on, "deny" is taken, and a question takes free words': {
    path: LOGIN,
    saved: { voice: { notes: false, cards: true } },
    says: [
      { at: 0.8, say: 'Ask the old path question' },
      { at: 9, say: 'Then run all the tests' },
    ],
    run: async (lab) => {
      const { page, speech, shot } = lab
      await talk(lab)
      await word(page, 'Needs input')
      assert.ok((await speech()).said.some((line) => line.includes('Should the old path keep working?')))
      await shot('voice-question')
      await until(async () => assert.ok((await speech()).said.includes('Sent.')))
      await page.getByRole('group', { name: /old path/i }).waitFor({ state: 'detached' })
      await page.getByRole('log').getByText('Then run all the tests').first().waitFor()
    },
  },
  'voice: no voice service, and a connection that breaks, do not end the call': {
    path: LOGIN,
    says: [{ at: 1, say: 'Fix the login redirect' }],
    speech: { mute: true },
    run: async (lab) => {
      const { page, speech } = lab
      await talk(lab)
      await until(async () => assert.match(await page.locator('[data-voice-said]').innerText(), /I looked at the code/))
      await word(page, 'Listening')
      assert.deepEqual((await speech()).said, [])
    },
  },
  'voice: a poor connection says so and offers text': {
    path: LOGIN,
    says: [],
    speech: { drops: 0.3 },
    run: async (lab) => {
      const { page, shot } = lab
      await talk(lab)
      await word(page, 'Poor connection')
      await shot('voice-poor')
      assert.equal(await pane(page).getByText(/Mic is on/).count(), 0)
      for (const button of [page.locator('[data-voice-mode]'), foot(page, 'Mute'), foot(page, 'Type'), foot(page, 'End')]) {
        const fill = () => button.evaluate((el) => {
          const style = getComputedStyle(el.hasAttribute('data-voice-mode') ? el : el.firstElementChild!)
          return [style.backgroundColor, style.opacity]
        })
        await button.hover()
        await still(button)
        const hover = await fill()
        await page.mouse.down()
        await still(button)
        assert.notDeepEqual(await fill(), hover, 'Press should look different from hover')
        await page.mouse.move(0, 0)
        await page.mouse.up()
      }
      await page.getByRole('button', { name: /Leave voice/ }).waitFor()
      await page.getByRole('button', { name: 'End call and type' }).click()
      await pane(page).waitFor({ state: 'detached' })
      await until(async () => assert.ok(await box(page).evaluate((field) => field === document.activeElement)))
    },
  },
  'voice: its two settings are off until the person turns them on, and stay': {
    path: '/',
    run: async ({ page, shot }) => {
      await page.evaluate(() => void (location.hash = '/settings?section=voice'))
      const cards = page.getByRole('switch', { name: 'Answer requests by voice' })
      await cards.scrollIntoViewIfNeeded()
      for (const one of [cards, page.getByRole('switch', { name: 'Spoken progress updates' })]) assert.equal(await one.getAttribute('aria-checked'), 'false')
      await shot('voice-settings')
      await cards.click()
      await until(async () => assert.deepEqual(await page.evaluate(() => JSON.parse(localStorage.getItem('nexus.voice') ?? 'null')), { notes: false, cards: true }))
    },
  },
  'voice: the microphone is refused': {
    path: LOGIN,
    only: 'browser',
    denied: true,
    run: async (lab) => {
      const { page, shot } = lab
      await talk(lab)
      await word(page, "Can't hear you")
      await shot('voice-refused')
      assert.ok(await page.getByRole('button', { name: 'End call and type' }).isVisible())
      assert.equal(await pane(page).getByText(/Mic is on/).count(), 0)
    },
  },
}

// `VOICE_PAGE`: a page that is built already, to try the same one again.
const built = process.env.VOICE_PAGE
const PACE = 0.4
/** How wide a notice is (ui/Toast.tsx). */
const NOTICE = 356
const page = !kinds.includes('browser') ? undefined : built ? { folder: built, remove: async () => {} } : await buildPage()
const fake = await startFake({ page: page?.folder, pace: PACE })
const files = await mkdtemp(join(tmpdir(), 'nexus-voice-'))
let count = 0
let failed = 0

async function one(kind: Lab['kind'], name: string, check: Check) {
  const as = `voice${++count}`
  const file = join(files, `${as}.wav`)
  await writeFile(file, voiceFile(check.says ?? [], Math.max(3, ...(check.says ?? []).map(({ at }) => at + 4)), 16_000))
  const flags = ['--use-fake-device-for-media-stream', `--use-file-for-fake-audio-capture=${file}`, '--autoplay-policy=no-user-gesture-required']
  const base = fake.at('default', as)
  const rest = async (method: string, body?: object) => (await fetch(`${base}/test/speech`, { method, body: body && JSON.stringify(body) })).json() as Promise<Speech>
  await rest('POST', { ...check.speech, says: (check.says ?? []).map(({ say }) => say) })
  const remember = (saved: Record<string, unknown>) => {
    for (const [key, value] of Object.entries(saved)) if (localStorage.getItem(`nexus.${key}`) === null) localStorage.setItem(`nexus.${key}`, JSON.stringify(value))
  }
  const errors: string[] = []
  const seen: string[] = []
  let at: Page | undefined
  let close = async () => {}
  let home = ''
  try {
    if (kind === 'browser') {
      const browser = await openBrowser(flags)
      close = () => browser.close()
      const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, permissions: check.denied ? [] : ['microphone'] })
      at = await context.newPage()
      // tsx puts this helper in functions, and the page does not have it.
      await at.addInitScript('globalThis.__name = (value) => value')
      await at.addInitScript((tab) => sessionStorage.setItem('nexus.tab', tab), as)
      await at.addInitScript(remember, check.saved ?? {})
      await at.goto(`${fake.origin}/?world=default#${check.path ?? '/'}`)
    } else {
      const lab = await launch(base, '/', undefined, flags)
      close = lab.close
      home = lab.home
      at = lab.page
      await at.evaluate(remember, check.saved ?? {})
      await at.reload()
      await at.locator('html[data-ready]').waitFor()
      await at.evaluate((to) => void (location.hash = to), check.path ?? '/')
    }
    at.setDefaultTimeout(PATIENCE)
    at.on('pageerror', (error) => errors.push(String(error)))
    at.on('console', (message) => (seen.push(message.text()), message.type() === 'error' && !/50[23]|402|429/.test(message.text()) && !message.location().url.endsWith('/favicon.ico') && errors.push(message.text())))
    const tab = at
    await tab.locator('html[data-ready]').waitFor()
    if (check.path === LOGIN) await tab.getByText('All 48 tests pass.').waitFor()
    await check.run({
      page: tab,
      kind,
      speech: () => rest('GET'),
      pace: async (factor) => void ((await fake.agent(base)).pace = factor),
      shot: async (shot) => {
        if (!shots) return
        await mkdir(shots, { recursive: true })
        for (const colorScheme of ['light', 'dark'] as const) {
          await tab.emulateMedia({ colorScheme })
          // Colours take a moment to change.
          await pause(400)
          await tab.screenshot({ path: join(shots, `${kind}-${shot}.${colorScheme}.png`) })
        }
      },
    })
    assert.deepEqual(errors, [])
    if (kind === 'electron') {
      // The address and its token stay in the host process.
      const kept = await tab.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, performance.getEntriesByType('resource').map(({ name }) => name), document.documentElement.outerHTML]))
      const log = await readFile(join(home, 'electron', 'logs', 'desktop.log'), 'utf8').catch(() => '')
      for (const text of [kept, log, ...seen]) assert.ok(!text.includes(SPEECH_TOKEN) && !text.includes('/speech?'), 'the token left the host')
    }
    console.log(`✓ ${kind}: ${name}`)
  } catch (error) {
    failed++
    await mkdir('out/voice', { recursive: true })
    const picture = `out/voice/${kind}-${name.replace(/\W+/g, '-').slice(0, 60)}.png`
    await at?.screenshot({ path: picture }).catch(() => {})
    console.error(`✗ ${kind}: ${name}\n${String((error as Error).stack ?? error).split('\n').filter((line) => line.trim() && !line.includes('node_modules')).slice(0, 10).join('\n')}\n${errors.join('\n')}\n${JSON.stringify(await rest('GET'))}\nSee ${picture}`)
  } finally {
    await close().catch(() => {})
  }
}

const queue = kinds.flatMap((kind) =>
  Object.entries(checks)
    .filter(([name, { only }]) => (!only || only === kind) && (asked.length === 0 || asked.some((word) => name.includes(word))))
    .map(([name, check]) => () => one(kind, name, check)),
)
const worker = async () => {
  for (let next = queue.shift(); next; next = queue.shift()) await next()
}
// More at once makes a slow computer hear late.
await Promise.all([worker(), worker()])
await Promise.all([fake.close(), page?.remove(), rm(files, { recursive: true, force: true })])
process.exit(failed ? 1 : 0)
