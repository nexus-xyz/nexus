import type { Page } from 'playwright-core'
import type { Stage } from './faults'

// `npm run faults typed words`: nothing a person types is lost. Real key events go to a slow page while things arrive
// that touch the message box. Each key is another letter, so one that is missing, twice or out of its order shows. The
// page logs every key it got and every change of a box with who made it: a failure says whether the key never came to
// the page, or what took the letter away.

type Step = { at: number; what: 'key' | 'typed' | 'set' | 'focus' | 'left' | 'kept' | 'page' | 'did'; text?: string; into?: string; by?: string }

/** Runs in the page before the app. */
function watch({ slow }: { slow: boolean }) {
  if (window.origin === 'null') return
  const log: Step[] = ((window as unknown as { typedLog: Step[] }).typedLog = [])
  const name = (node: EventTarget | null) => (node instanceof HTMLTextAreaElement ? `box “${node.getAttribute('aria-label')}”${node.isConnected ? (node.closest('[inert]') ? ' (hidden)' : '') : ' (gone)'}` : node instanceof HTMLElement ? node.tagName.toLowerCase() : 'nothing')
  const say = (step: Omit<Step, 'at'>) => void log.push({ at: Math.round(performance.now()), ...step })
  addEventListener('keydown', (e) => say({ what: 'key', text: e.key, into: name(e.target) }), true)
  addEventListener('input', (e) => say({ what: 'typed', text: (e as InputEvent).data ?? '', into: name(e.target), by: e.isTrusted ? 'the person' : 'the app' }), true)
  const store = Storage.prototype.setItem
  Storage.prototype.setItem = function (key, value) {
    if (key.includes('/draft/')) say({ what: 'kept', text: `${key.split('/').at(-1)}: ${value}` })
    store.call(this, key, value)
  }
  // The view with the box can be away for a moment while a part of it loads: then a letter reaches nothing.
  let seen = ''
  new MutationObserver(() => {
    const now = Array.from(document.querySelectorAll<HTMLElement>('main textarea[data-composer]'), (one) => `${name(one)} ${one.offsetParent ? 'shown' : 'not shown'}: ${JSON.stringify((one as HTMLTextAreaElement).value)}`).join(' | ')
    const shape = now.replace(/: ".*?"/g, '')
    if (shape !== seen) say({ what: 'page', text: now || 'no box' })
    seen = shape
  }).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['style', 'inert'] })
  addEventListener('focusout', (e) => say({ what: 'left', into: name(e.target) }), true)
  addEventListener('focusin', (e) => say({ what: 'focus', into: name(e.target) }), true)
  const own = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!
  Object.defineProperty(HTMLTextAreaElement.prototype, 'value', {
    ...own,
    set(this: HTMLTextAreaElement, next: string) {
      const was = own.get!.call(this) as string
      own.set!.call(this, next)
      if (was !== next) say({ what: 'set', text: `${JSON.stringify(was)} → ${JSON.stringify(next)}`, into: name(this), by: (new Error().stack ?? '').split('\n').slice(2, 9).map((line) => /at (\S+)/.exec(line)?.[1]).join(' < ') })
    },
  })
  // A page with too much to do.
  if (slow) setInterval(() => { for (const end = performance.now() + 60; performance.now() < end; ); }, 110)
}

/** Another letter for each key. None of them opens a list or is a shortcut. */
const LETTERS = [...'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789', ...Array.from({ length: 400 }, (_, n) => String.fromCharCode(0x4e00 + n))]

interface Hands {
  /** Types `count` more letters at the speed of a quick typist, whatever the page does. */
  type(count: number): Promise<void>
  /** Writes in the log what the test does now. */
  did(what: string): Promise<unknown>
  /** Every letter is in one place, once and in order. `sent`: texts that left the page. `own`: words of the test itself. */
  check(sent?: () => string[], own?: string): Promise<void>
}

async function handsOn(page: Page): Promise<Hands> {
  const keys = await page.context().newCDPSession(page)
  await keys.send('Emulation.setCPUThrottlingRate', { rate: 3 })
  let next = 0
  return {
    async type(count) {
      const gone: Promise<unknown>[] = []
      for (let n = 0; n < count; n++) {
        const key = LETTERS[next++]!
        // Not waited for: a person does not wait for the page either.
        gone.push(keys.send('Input.dispatchKeyEvent', { type: 'keyDown', key, text: key, unmodifiedText: key }), keys.send('Input.dispatchKeyEvent', { type: 'keyUp', key }))
        await new Promise((go) => setTimeout(go, 45))
      }
      await Promise.all(gone)
    },
    did: (what) => page.evaluate((text) => (window as unknown as { typedLog: Step[] }).typedLog.push({ at: Math.round(performance.now()), what: 'did', text }), what),
    async check(sent = () => [], own = '') {
      // The words are written to the storage a moment after the last key.
      await page.waitForTimeout(1500)
      const typed = LETTERS.slice(0, next)
      const { kept, shown, log } = await page.evaluate(() => ({
        kept: Object.entries({ ...localStorage }).flatMap(([key, value]) => (/\/draft\//.test(key) ? [[key.split('/').slice(-2).join('/'), String(value)] as const] : [])),
        shown: document.querySelector<HTMLTextAreaElement>('main textarea[data-composer]:not([inert] *)')?.value,
        log: (window as unknown as { typedLog: Step[] }).typedLog,
      }))
      if (!log.some(({ what }) => what === 'key')) throw new Error('The page logged no key: the check itself is broken.')
      const drafts = kept.map(([key, value]) => [key, JSON.parse(value) as string] as const)
      const places = [...drafts.map(([, text]) => text), ...sent()]
      const wrong: string[] = []
      const lost = typed.filter((one) => !places.some((text) => text.includes(one)))
      const twice = typed.filter((one) => !own.includes(one)).filter((one) => places.reduce((sum, text) => sum + text.split(one).length - 1, 0) > 1)
      const mixed = places.filter((text) => { const mine = [...text.replace(own, '')].filter((one) => typed.includes(one)).map((one) => typed.indexOf(one)); return mine.some((one, at) => at > 0 && one < mine[at - 1]!) })
      if (lost.length) wrong.push(`lost: ${lost.join('')} (the page never got: ${lost.filter((one) => !log.some((step) => step.what === 'key' && step.text === one)).join('') || 'none of them'}; got outside a box: ${lost.filter((one) => log.some((step) => step.what === 'key' && step.text === one && !step.into?.startsWith('box'))).join('') || 'none'})`)
      if (twice.length) wrong.push(`twice: ${twice.join('')}`)
      if (mixed.length) wrong.push(`out of order: ${JSON.stringify(mixed)}`)
      if (shown !== undefined && shown && !drafts.some(([, text]) => text === shown)) wrong.push(`the box shows ${JSON.stringify(shown)}, and that is not kept`)
      if (!wrong.length) return
      const lines = log.map((step) => `${step.at} ${step.what} ${step.text ?? ''} ${step.into ? `in ${step.into}` : ''} ${step.by ? `by ${step.by}` : ''}`)
      const { writeFile, mkdir } = await import('node:fs/promises')
      await mkdir('out/faults', { recursive: true })
      const file = `out/faults/typed-${Math.random().toString(36).slice(2, 7)}.log`
      await writeFile(file, [...wrong, JSON.stringify(drafts, null, 1), ...lines].join('\n'))
      throw new Error(`${wrong.join('\n')}\nwhat happened: ${file}`)
    },
  }
}

export const typedTests = ({ box, go }: { box(page: Page): ReturnType<Page['locator']>; go(page: Page, path: string): Promise<void> }) => {
  const early = async (stage: Stage, path?: string) => {
    const page = await stage.open(path, { early: true, script: watch, given: { slow: true } })
    return { page, hands: await handsOn(page) }
  }
  const opened = async (stage: Stage, path?: string) => {
    const page = await stage.open(path, { script: watch, given: { slow: true } })
    await page.waitForFunction(() => document.activeElement?.matches('textarea[data-composer]'))
    return { page, hands: await handsOn(page) }
  }
  const pause = (ms: number) => new Promise((go) => setTimeout(go, ms))
  /** The page's box is there. What is typed for a page that is left before that goes with it: no other box may get it. */
  const arrives = async (page: Page) => {
    await page.waitForTimeout(100)
    await page.waitForFunction(() => document.activeElement?.matches('main textarea[data-composer]:not([inert] *)') && (document.activeElement as HTMLElement).checkVisibility())
  }
  /** Presses Enter until a call of `name` left. One before the page shows who pays asks that first. */
  const send = async (page: Page, { wire }: Stage, name: string) => {
    const asks = page.getByRole('button', { name: 'Start', exact: true }).first()
    for (let n = 0; n < 60 && !wire.sent(name).length; n++) {
      if (await asks.isVisible()) await asks.click()
      else await page.keyboard.press('Enter')
      await pause(400)
    }
  }
  const tests: Record<string, (stage: Stage) => Promise<void>> = {
    async 'typed words: before the app knows who the person is'(stage) {
      stage.wire.personAfter = 2500
      const { page, hands } = await early(stage, '/')
      await hands.type(90)
      await page.locator('html[data-ready]').waitFor()
      await hands.type(20)
      await hands.check()
    },
    async 'typed words: in a session before the app knows who the person is'(stage) {
      stage.wire.personAfter = 2500
      const { page, hands } = await early(stage, '/session/cs_images')
      await hands.type(90)
      await page.locator('html[data-ready]').waitFor()
      await hands.type(20)
      await hands.check()
    },
    async 'typed words: while projects, agents and choices arrive late'(stage) {
      stage.wire.all = 1200
      const { hands } = await opened(stage, '/')
      await hands.type(120)
      await hands.check()
    },
    async 'typed words: put in at once, as the other tests do, stay'(stage) {
      const page = await stage.open('/?project=pr_docs', { script: watch, given: { slow: true } })
      for (const text of ['Bake the bread', 'Bake the rolls', 'Bake the cake']) {
        await box(page).fill(text)
        await pause(700)
        const now = await box(page).inputValue()
        if (now !== text) throw new Error(`The box holds ${JSON.stringify(now)}, not ${JSON.stringify(text)}`)
      }
    },
    async 'typed words: right after a menu closed'(stage) {
      const page = await stage.open('/?project=pr_website')
      // A menu gives its button the cursor a moment after it is gone. The page itself goes to the box right then: that
      // moment is too short to meet from here.
      for (const name of ['website', 'Worktree']) {
        await page.locator('main').getByRole('button', { name, exact: true }).click()
        await page.locator('[role=menu], [role=dialog], [role=listbox]').first().waitFor()
        await page.evaluate(() => {
          const gone = new MutationObserver(() => {
            if (document.querySelector('[role=menu], [role=dialog], [role=listbox]')) return
            gone.disconnect()
            const field = document.querySelector<HTMLElement>('main textarea[data-composer]')!
            field.focus()
            field.addEventListener('blur', () => setTimeout(() => (field.dataset.left = document.activeElement!.outerHTML.slice(0, 80))), { once: true, signal: AbortSignal.timeout(400) })
          })
          gone.observe(document.body, { childList: true, subtree: true })
        })
        await page.keyboard.press('Escape')
        await pause(450)
        // A letter finds its way back to the box by itself. What is pasted or dictated in that moment does not.
        const left = await box(page).getAttribute('data-left')
        if (left) throw new Error(`After the menu "${name}" the cursor was taken from the box, to ${left}`)
        await page.keyboard.insertText('pasted')
        const now = await box(page).inputValue()
        if (now !== 'pasted') throw new Error(`After the menu "${name}" the box holds ${JSON.stringify(now)}`)
        await box(page).fill('')
      }
    },
    async 'typed words: after Escape, when a notice came up over the open menu'(stage) {
      // The start fails while the person is in another session with a menu open.
      stage.wire.refuse('createSession', 1, 5000)
      const page = await stage.open('/?project=pr_website')
      await box(page).fill('Fix the login')
      await send(page, stage, 'createSession')
      await go(page, '/session/cs_images')
      await arrives(page)
      await page.locator('main').getByRole('button', { name: /^(Ask first|Permissions|Edit files|Auto-approve)/ }).last().click()
      const menu = page.locator('[role=menu], [role=dialog], [role=listbox]')
      await menu.first().waitFor()
      await page.getByText("Couldn't start the session").first().waitFor()
      await page.keyboard.press('Escape')
      await pause(400)
      if (await menu.count()) throw new Error('Escape went to the notice: the menu is still open, and has the next words')
      await box(page).focus()
      await page.keyboard.insertText('pasted')
      const now = await box(page).inputValue()
      if (now !== 'pasted') throw new Error(`The box holds ${JSON.stringify(now)}`)
    },
    async 'typed words: after the ones of yesterday, before the app knows who the person is'(stage) {
      const first = await stage.open('/')
      await box(first).fill('¿¡ …')
      await pause(900)
      await first.close()
      stage.wire.personAfter = 2500
      const { page, hands } = await early(stage, '/')
      await hands.type(100)
      await page.locator('html[data-ready]').waitFor()
      await hands.check()
      const now = await box(page).inputValue()
      if (!/^¿¡ …(\n\n)?a/.test(now)) throw new Error(`The words of yesterday are not first: ${JSON.stringify(now)}`)
    },
    async 'typed words: while the project changes'(stage) {
      const { page, hands } = await opened(stage, '/?project=pr_docs')
      const typing = hands.type(110)
      for (const project of ['pr_website', 'pr_docs', 'pr_api', 'pr_docs']) {
        await pause(900)
        await hands.did(`project ${project}`)
        await go(page, `/?project=${project}`)
      }
      await typing
      await hands.check()
    },
    async 'typed words: while a start fails and gives its words back'(stage) {
      stage.wire.refuse('createSession', 1, 2000)
      const { page, hands } = await opened(stage, '/?project=pr_website')
      await hands.type(20)
      await send(page, stage, 'createSession')
      await hands.type(110)
      await page.getByRole('button', { name: 'Edit message' }).click()
      await hands.check()
    },
    async 'typed words: while a start opens its session'(stage) {
      stage.wire.delay('createSession', 2000)
      const { page, hands } = await opened(stage, '/?project=pr_website')
      await hands.type(20)
      await send(page, stage, 'createSession')
      await hands.type(130)
      // On a slow page the session can come after the last key. What was typed meanwhile goes into its box then.
      await page.waitForURL(/#\/session\//)
      await arrives(page)
      await hands.check(() => [String(stage.wire.sent('createSession')[0]!.args?.text)])
    },
    async 'typed words: in a session while its agent works and the connection drops'(stage) {
      const { page, hands } = await opened(stage, '/session/cs_images')
      await hands.type(15)
      await send(page, stage, 'sendSessionMessage')
      const typing = hands.type(140)
      await pause(1500)
      await stage.wire.drop()
      await pause(2000)
      await stage.wire.drop()
      await typing
      await hands.check(() => [String(stage.wire.sent('sendSessionMessage')[0]!.args?.text)])
    },
    async 'typed words: while sessions change, and hidden ones are drawn again'(stage) {
      const { page, hands } = await opened(stage, '/session/cs_images')
      const typing = hands.type(200)
      for (const session of ['cs_seo', 'cs_images', 'cs_docs', 'cs_deps', 'cs_seo', 'cs_images']) {
        await pause(1100)
        await hands.did(`session ${session}`)
        await go(page, `/session/${session}`)
        await arrives(page)
      }
      await typing
      await hands.check()
    },
    async 'typed words: while another window writes in the same box'(stage) {
      const { page, hands } = await opened(stage, '/session/cs_images')
      const other = await stage.open('/session/cs_images')
      await page.bringToFront()
      const typing = hands.type(120)
      for (let n = 0; n < 3; n++) {
        await pause(900)
        // It read the box a moment ago.
        await other.evaluate(() => { const key = Object.keys(localStorage).find((one) => one.endsWith('/draft/cs_images')); if (key) { const was = localStorage.getItem(key)!; setTimeout(() => localStorage.setItem(key, was), 350) } })
      }
      await typing
      await hands.check()
    },
    async 'typed words in a slow start: while a Stop gives words back'(stage) {
      const { page, hands } = await opened(stage, '/?project=pr_docs')
      // It stays on its way. Without the letters that are counted.
      await box(page).fill('sticks')
      await send(page, stage, 'createSession')
      await page.getByRole('button', { name: /^Stop/ }).first().waitFor()
      await box(page).click()
      const typing = hands.type(130)
      await pause(700)
      await hands.did('Stop')
      await page.getByRole('button', { name: /^Stop/ }).first().evaluate((button: HTMLElement) => button.click())
      await typing
      await hands.check(undefined, 'sticks')
    },
    async 'typed words: to a bot, while its message is refused and its runs are read'(stage) {
      const { page, hands } = await opened(stage, '/bot/bot_shepherd')
      let refused = 0
      await page.route(/\/v1\/(bots|chats|sessions)\b.*(messages|runs|turns)/, async (route) => {
        if (route.request().method() !== 'POST' || refused++) return route.fallback()
        await pause(1800)
        await route.fulfill({ status: 503, json: { error: { type: 'api_error', code: 'not_now', message: 'Not now.' } } })
      })
      await hands.type(20)
      await page.keyboard.press('Enter')
      await hands.type(110)
      await hands.check()
    },
    async 'typed words: to a bot, while the bot changes'(stage) {
      const { page, hands } = await opened(stage, '/bot/bot_shepherd')
      const typing = hands.type(130)
      for (const path of ['/bot/bot_release', '/bot/bot_shepherd', '/', '/bot/bot_shepherd']) {
        await pause(1200)
        await hands.did(path)
        await go(page, path)
        await arrives(page)
      }
      await typing
      await hands.check()
    },
  }
  return tests
}
