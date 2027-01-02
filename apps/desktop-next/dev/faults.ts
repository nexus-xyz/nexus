import type { BrowserContext, Page, WebSocketRoute } from 'playwright-core'
import { openBrowser } from './browser'
import { startFake } from './fake/server'
import { buildPage } from './page'
import { hashOf, inSession } from './hash'
import { typedTests } from './typed'
import { canvasTests } from './canvas-editing'
import { editingTests } from './editing'
import { sheetTests } from './sheet-editing'
import { whiteboardTests } from './whiteboard-editing'

// `npm run faults`: what must hold when something breaks. The real page on the fake, with one named call delayed, lost
// or refused, the connection dropped, two windows on one storage, another person, or one server away.
// `npm run faults windows` runs those with the word in their name.

type Frame = { id?: number; call?: string; args?: Record<string, unknown>; ok?: unknown; error?: unknown; event?: string }

type Act = (frame: Frame, page: WebSocketRoute) => 'swallow' | 'lose' | number

/** What stands between a page and its servers. Every page of a test goes through one. */
class Wire {
  /** Each call that left a page, in order. */
  readonly calls: Frame[] = []
  readonly #rules: { name: string; act: Act }[] = []
  readonly #open = new Set<{ page: WebSocketRoute; server: 'local' | 'cloud' }>()
  readonly #away = new Set<'local' | 'cloud'>()
  /** Who signs in: the id Gateway names. */
  person = 'u_sam'
  /** The page learns who it is only after so long. */
  personAfter = 0
  /** Every answer comes so much later. */
  all = 0
  /** All that a server sends comes so much later, in its order: a client drops news of a watch whose answer it has not. */
  line = 0
  /** Who pays for each agent is only answered after this. */
  billing = Promise.resolve()

  sent = (name: string) => this.calls.filter(({ call }) => call === name)
  keys = (name: string) => new Set(this.sent(name).map(({ args }) => args?.idempotencyKey)).size
  /** The next `times` calls of `name` get this error after `ms`, and the server never hears of them. */
  refuse = (name: string, times = 1, ms = 0, code = 'not_now') => this.#next(name, times, ({ id }, page) => (setTimeout(() => page.send(JSON.stringify({ id, error: { type: 'invalid_request_error', code, message: 'Not now.' } })), ms), 'swallow'))
  /** The next call of `name` never reaches the server. */
  swallow = (name: string) => this.#next(name, 1, () => 'swallow')
  /** The server does the next `times` calls of `name`, and the answers get lost. */
  lose = (name: string, times = 1) => this.#next(name, times, () => 'lose')
  /** The answer of the next call of `name` comes after `ms`. */
  delay = (name: string, ms: number) => this.#next(name, 1, () => ms)
  #next(name: string, times: number, act: Act) {
    for (let at = 0; at < times; at++) this.#rules.push({ name, act })
  }
  /** Ends the connections, as a network that goes. The client comes back by itself. */
  async drop(server?: 'local' | 'cloud') {
    await Promise.all([...this.#open].filter((one) => !server || one.server === server).map(({ page }) => page.close({ code: 1012 })))
  }
  /** A server that restarts: it takes nobody until `back`. */
  async leave(server: 'local' | 'cloud') {
    this.#away.add(server)
    await this.drop(server)
  }
  back = (server: 'local' | 'cloud') => void this.#away.delete(server)

  async between(context: BrowserContext) {
    await context.route(/\/v1\/tenants\/me$/, async (route) => {
      // The test can be over, and its window gone, before this is.
      const response = await route.fetch().catch(() => undefined)
      const me = (await response?.json().catch(() => undefined)) as { user: { id: string } } | undefined
      if (!me) return
      me.user.id = this.person
      if (this.personAfter) await new Promise((go) => setTimeout(go, this.personAfter))
      await route.fulfill({ response, json: me }).catch(() => {})
    })
    await context.route(/\/v1\/agents\/access$/, async (route) => {
      await this.billing
      await route.fallback().catch(() => {})
    })
    await context.routeWebSocket(/\/(v1\/core|engine)$/, (page) => {
      const server = page.url().endsWith('/engine') ? 'local' : 'cloud'
      if (this.#away.has(server)) return void page.close({ code: 1012 })
      const one = { page, server } as const
      this.#open.add(one)
      const far = page.connectToServer()
      const late = new Map<number, number | 'lose'>()
      page.onMessage((message) => {
        const frame = JSON.parse(String(message)) as Frame
        if (frame.call) this.calls.push(frame)
        const at = this.#rules.findIndex(({ name }) => name === frame.call)
        const act = at < 0 ? undefined : this.#rules.splice(at, 1)[0]!.act(frame, page)
        if (act === 'swallow') return
        if (act !== undefined) late.set(frame.id!, act)
        far.send(message)
      })
      far.onMessage((message) => {
        const { id } = JSON.parse(String(message)) as Frame
        const wait = id === undefined ? undefined : (late.get(id) ?? (this.all || undefined))
        if (wait === 'lose') return
        if (wait || this.line) return void setTimeout(() => page.send(message), wait ?? this.line)
        page.send(message)
      })
      page.onClose((code, reason) => {
        this.#open.delete(one)
        void far.close({ code: code === 1000 ? 1000 : undefined, reason })
      })
    })
  }
}

export interface Stage {
  wire: Wire
  /** Opens a window. All windows of a test share one storage and one world. */
  open(path?: string, more?: Opening): Promise<Page>
}

interface Opening {
  /** As soon as there is a box, before the app is ready. */
  early?: boolean
  /** Runs in the page before the app, with `given`. */
  script?(given: { slow: boolean }): void
  given?: { slow: boolean }
  /** Files of the app that come 3 s after they are asked for. */
  late?: RegExp
}

/** Their world: `default` for a test that is not here. */
const worlds: Record<string, string> = { 'typed words: to a bot': 'bots', 'typed words in a slow start': 'slow-start', 'slow cloud start on a plan': 'slow-start-plan', 'slow cloud start that keeps what waited': 'slow-start-keeps', 'slow cloud start that can be ended': 'slow-start-ends', 'slow cloud start': 'slow-start', 'older cloud machine': 'older-machine', 'canvas editing': 'canvases' }
const worldOf = (name: string) => Object.entries(worlds).find(([start]) => name.startsWith(start))?.[1] ?? 'default'

const box = (page: Page) => page.locator('main textarea[data-composer]:not([inert] *)')
const go = (page: Page, path: string) => page.evaluate((to) => void (location.hash = to), path)
const holds = async (page: Page, text: string) => {
  await page.waitForFunction((want) => document.querySelector<HTMLTextAreaElement>('main textarea[data-composer]:not([inert] *)')?.value === want, text)
}
const say = async (page: Page, text: string) => {
  await box(page).fill(text)
  await box(page).press('Enter')
}
/** The starts on a plan that leave `page`. */
function plansOf(page: Page) {
  const starts: Record<string, unknown>[] = []
  page.on('request', (request) => request.method() === 'POST' && request.url().endsWith('/v1/sessions') && starts.push(request.postDataJSON() as Record<string, unknown>))
  return starts
}
/** Presses Enter until it does something. */
async function press(page: Page, done: () => boolean) {
  // Pressed before the page showed who pays, it asks that first.
  const asks = page.getByRole('button', { name: 'Start', exact: true }).first()
  for (let at = 0; at < 100 && !done(); at++) {
    if (await asks.isVisible()) await asks.click()
    else await box(page).press('Enter')
    await page.waitForTimeout(300)
  }
}
/** Closes a window as a person does: the page hears of it, and `Page.close` alone does not tell it. */
const quit = async (page: Page) => (await page.goto('about:blank'), await page.close())
/** The session has the message, one time, and nothing about it is open. */
async function once(page: Page, text: string) {
  const said = page.getByRole('log').getByText(text, { exact: true })
  await said.first().waitFor()
  // An answer comes after it, so the server took it.
  await page.getByText('I looked at the code and made a small change.').first().waitFor()
  is(`times that “${text}” shows`, await said.count(), 1)
  is('warnings under it', await page.getByText(/^(Not sent|No reply)/).count(), 0)
}
async function until(done: () => boolean) {
  for (let left = 400; left > 0; left--) {
    if (done()) return
    await new Promise((go) => setTimeout(go, 100))
  }
  throw new Error(`Never happened: ${String(done)}`)
}
function is(what: string, got: unknown, want: unknown) {
  if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: ${JSON.stringify(got)}, not ${JSON.stringify(want)}`)
}

/** The line under the first message, on the page that is on screen: the pages before it stay, hidden. */
const begins = (page: Page) => page.locator('[data-view]:not([inert]) [data-begins]')
const chipOf = (page: Page, name: string) => page.getByRole('list', { name: 'Attached files' }).getByText(name)
async function attach(page: Page, name: string) {
  await page.locator('main [data-view]:not([inert]) input[type=file]').first().setInputFiles({ name, mimeType: 'text/csv', buffer: Buffer.from('a,b') })
  await chipOf(page, name).waitFor()
}
const tests: Record<string, (stage: Stage) => Promise<void>> = {
  async 'older cloud machine: a side chat is said plainly, the words stay, and another session has one'({ wire, open }) {
    const page = await open('/session/cs_old')
    await say(page, '/side why this way?')
    await page.getByText("This cloud machine can't do that yet.", { exact: true }).waitFor()
    await holds(page, '/side why this way?')
    is('forks offered after the refusal', await page.getByRole('button', { name: 'Fork from here' }).count(), 0)
    await box(page).press('Enter')
    await holds(page, '/side why this way?')
    is('calls for it', wire.sent('startFromSession').length, 1)
    is('words of ours', await page.getByText(/startFromSession|Couldn't start/).count(), 0)
    const other = await open('/session/cs_new')
    await other.getByRole('button', { name: 'Fork from here' }).waitFor({ state: 'attached' })
    await say(other, '/side why this way?')
    await other.getByRole('button', { name: 'Back to all agents' }).waitFor()
  },
  async 'older cloud machine: /compact stays in its box'({ open }) {
    const page = await open('/session/cs_old')
    await say(page, '/compact keep the decisions')
    await page.getByText("This cloud machine can't do that yet.", { exact: true }).first().waitFor()
    await holds(page, '/compact keep the decisions')
  },
  async 'two windows: neither erases what the other keeps'({ open }) {
    const [one, two] = await Promise.all([open('/session/cs_images'), open('/session/cs_seo')])
    await box(one).fill('Half an hour of typing')
    await box(two).fill('x')
    await quit(one)
    const three = await open('/session/cs_images')
    await holds(three, 'Half an hour of typing')
    await go(three, '/session/cs_seo')
    await holds(three, 'x')
    // One draft of one session is the same in both.
    await box(three).fill('x, and more')
    await holds(two, 'x, and more')
  },
  async 'words for a session that no server knows now stay, and go when the person deletes theirs'({ wire, open }) {
    const page = await open('/session/cs_images')
    await box(page).fill('for this one')
    await page.waitForTimeout(800)
    const drafts = (on: Page) => on.evaluate(() => Object.entries(localStorage).flatMap(([key, value]) => (/^nexus\.kept\/.*\/draft\//.test(key) ? [`${key.split('/').at(-1)}: ${JSON.parse(value) as string}`] : [])).sort())
    // As one that the server does not show: of another organization, or while it does not know who asks.
    await page.evaluate(() => {
      const key = Object.keys(localStorage).find((one) => one.endsWith('/draft/cs_images'))!
      localStorage.setItem(key.replace(/cs_images$/, 'cs_elsewhere'), JSON.stringify('not lost'))
    })
    await quit(page)
    const next = await open('/session/cs_images')
    await holds(next, 'for this one')
    // The lists are there, and what a start asks about has had its answer.
    await next.getByRole('navigation', { name: 'Sessions' }).getByText('Make the images smaller').first().waitFor()
    await next.waitForTimeout(4000)
    is('the words after a new start', await drafts(next), ['cs_elsewhere: not lost', 'cs_images: for this one'])
    await next.getByRole('navigation', { name: 'Sessions' }).getByText('Make the images smaller').first().click({ button: 'right' })
    await next.getByRole('menuitem', { name: 'Delete…' }).click()
    await next.getByRole('dialog').getByRole('button', { name: /^Delete/ }).click()
    await until(() => wire.sent('deleteSession').length === 1)
    await next.waitForTimeout(500)
    is('the words after the person deleted the session', await drafts(next), ['cs_elsewhere: not lost'])
  },
  async 'a message whose session is not there comes back to its box with its files, for its person only'({ wire, open }) {
    const page = await open('/session/cs_images')
    await attach(page, 'costs.csv')
    wire.refuse('sendSessionMessage', 1, 1500, 'session_not_found')
    await say(page, 'Read the costs')
    await until(() => wire.sent('sendSessionMessage').length === 1)
    // Typed meanwhile: it stays above what comes back.
    await box(page).fill('And then')
    await holds(page, 'And then\n\nRead the costs')
    await chipOf(page, 'costs.csv').waitFor()
    await page.getByText("This message wasn't sent.").waitFor()
    await page.waitForTimeout(800)
    await quit(page)
    wire.person = 'u_bob'
    const bob = await open('/session/cs_images')
    await bob.getByText('It is 180 KB now.').waitFor()
    await bob.waitForTimeout(1500)
    is('the box of the second person', await box(bob).inputValue(), '')
    is('of the message on their page', await bob.getByText(/costs|wasn't sent|no longer available/).count(), 0)
    await quit(bob)
    wire.person = 'u_sam'
    const next = await open('/session/cs_images')
    await holds(next, 'And then\n\nRead the costs')
    await chipOf(next, 'costs.csv').waitFor()
    await next.getByText("This message wasn't sent.").waitFor()
    await box(next).press('Enter')
    await until(() => wire.sent('sendSessionMessage').length === 2)
    is('files in the message', (wire.sent('sendSessionMessage')[1]!.args?.attachments as string[]).length, 1)
    await next.getByText("This message wasn't sent.").waitFor({ state: 'detached' })
    is('the box after it went', await box(next).inputValue(), '')
  },
  async 'another person of the same organization sees nothing of the first'({ wire, open }) {
    const ana = await open('/session/cs_images')
    await box(ana).fill('private salary numbers')
    await quit(ana)
    wire.person = 'u_bob'
    const bob = await open('/session/cs_images')
    await bob.getByText('It is 180 KB now.').waitFor()
    is('the box of the second person', await box(bob).inputValue(), '')
    await quit(bob)
    wire.person = 'u_sam'
    await holds(await open('/session/cs_images'), 'private salary numbers')
  },
  async 'attached files are there after a restart, for their person only, and go once'({ wire, open }) {
    const page = await open('/session/cs_images')
    await page.locator('main input[type=file]').setInputFiles({ name: 'salaries.csv', mimeType: 'text/csv', buffer: Buffer.from('name,pay\nana,1') })
    await box(page).fill('Read the numbers')
    const chip = (on: Page) => on.getByRole('list', { name: 'Attached files' }).getByText('salaries.csv')
    await chip(page).waitFor()
    await page.waitForTimeout(800)
    await quit(page)
    wire.person = 'u_bob'
    const bob = await open('/session/cs_images')
    await bob.getByText('It is 180 KB now.').waitFor()
    is('files of the second person', await chip(bob).count(), 0)
    await quit(bob)
    wire.person = 'u_sam'
    const next = await open('/session/cs_images')
    await holds(next, 'Read the numbers')
    await chip(next).waitFor()
    await box(next).press('Enter')
    await until(() => wire.sent('sendSessionMessage').length === 1)
    is('files in the message', (wire.sent('sendSessionMessage')[0]!.args?.attachments as string[]).length, 1)
    const sent = wire.sent('uploadAttachment').map(({ args }) => Buffer.from(String(args?.data), 'base64').toString()).join('')
    is('the bytes', sent, 'name,pay\nana,1')
    await chip(next).waitFor({ state: 'detached' })
    await next.reload()
    await next.getByText('It is 180 KB now.').waitFor()
    is('files after it was sent', await chip(next).count(), 0)
  },
  async 'a refused message is still there after five other sessions and a reload, and goes once'({ wire, open }) {
    const page = await open('/session/cs_images')
    wire.refuse('sendSessionMessage')
    await say(page, 'Do the footer too')
    await page.getByText('Not sent. Not now.').waitFor()
    for (const other of ['cs_seo', 'cs_rate', 'cs_docs', 'cs_deploy', 'cs_deps', 'cs_dates']) {
      await go(page, `/session/${other}`)
      await page.waitForTimeout(400)
    }
    await go(page, '/session/cs_images')
    await page.getByText('Not sent. Not now.').waitFor()
    await page.reload()
    await page.getByRole('button', { name: 'Try again' }).click()
    await once(page, 'Do the footer too')
    is('sends', wire.sent('sendSessionMessage').length, 2)
  },
  async 'a message that got no answer says so, and trying again sends it once'({ wire, open }) {
    const page = await open('/session/cs_images')
    wire.swallow('sendSessionMessage')
    await say(page, 'Do the footer too')
    await page.getByText('No reply from Nexus yet').waitFor({ timeout: 45_000 })
    await page.getByRole('button', { name: 'Try again' }).click()
    await once(page, 'Do the footer too')
    is('keys', wire.keys('sendSessionMessage'), 1)
  },
  async 'a message whose answer is lost with the window goes once'({ wire, open }) {
    const page = await open('/session/cs_images')
    wire.swallow('sendSessionMessage')
    await say(page, 'Do the footer too')
    await until(() => wire.sent('sendSessionMessage').length === 1)
    await quit(page)
    // It goes by itself, also with another session on screen.
    const next = await open('/session/cs_seo')
    await until(() => wire.sent('sendSessionMessage').length === 2)
    await go(next, '/session/cs_images')
    await once(next, 'Do the footer too')
    is('keys', wire.keys('sendSessionMessage'), 1)
  },
  async 'a message goes once through a connection that drops'({ wire, open }) {
    const page = await open('/session/cs_images')
    wire.lose('sendSessionMessage')
    await say(page, 'Do the footer too')
    await until(() => wire.sent('sendSessionMessage').length === 1)
    await wire.drop()
    await until(() => wire.sent('sendSessionMessage').length === 2)
    await once(page, 'Do the footer too')
    is('keys', wire.keys('sendSessionMessage'), 1)
  },
  async 'a changed message is not lost when the window goes after the cut'({ wire, open }) {
    const page = await open('/session/cs_images')
    wire.lose('rewindSession')
    await page.getByText('The hero image is 4 MB').hover()
    await page.getByRole('button', { name: 'Edit this message' }).click()
    const field = page.getByRole('textbox', { name: 'Edit this message' })
    await field.fill('The hero image is 6 MB')
    await field.press('Enter')
    await until(() => wire.sent('rewindSession').length === 1)
    await quit(page)
    const next = await open('/session/cs_images')
    await once(next, 'The hero image is 6 MB')
    is('cuts', wire.keys('rewindSession'), 1)
    is('sends', wire.keys('sendSessionMessage'), 1)
  },
  async 'a changed message that a later try refuses keeps its words'({ wire, open }) {
    const page = await open('/session/cs_images')
    wire.swallow('rewindSession')
    await page.getByText('The hero image is 4 MB').hover()
    await page.getByRole('button', { name: 'Edit this message' }).click()
    const field = page.getByRole('textbox', { name: 'Edit this message' })
    await field.fill('The hero image is 6 MB')
    await field.press('Enter')
    await page.getByText('No reply from Nexus yet').waitFor({ timeout: 45_000 })
    wire.refuse('rewindSession')
    await page.getByRole('button', { name: 'Try again' }).click()
    await page.getByText('Not sent. Not now.').waitFor()
    await page.getByRole('button', { name: 'Edit', exact: true }).click()
    await holds(page, 'The hero image is 6 MB')
  },
  async 'a file of a message on its way has its name, also after a reload'({ wire, open }) {
    const page = await open('/session/cs_images')
    await attach(page, 'notes.txt')
    // Neither the first try nor the one after the reload gets there.
    wire.swallow('sendSessionMessage')
    wire.swallow('sendSessionMessage')
    await say(page, 'Read the notes')
    const sent = page.getByRole('log')
    const named = async () => {
      await sent.getByText('Read the notes').waitFor()
      await sent.getByText('notes.txt').waitFor()
      is('called a picture, or said to be gone', await sent.getByText(/^(Picture \d+|Unavailable)$/).count(), 0)
    }
    await named()
    await until(() => wire.sent('sendSessionMessage').length === 1)
    await page.reload()
    await named()
  },
  async 'a large file goes in pieces the server takes, and a refused one says why and keeps the message'({ wire, open }) {
    const page = await open('/session/cs_images')
    await page.locator('main [data-view]:not([inert]) input[type=file]').first().setInputFiles({ name: 'prices.csv', mimeType: 'text/csv', buffer: Buffer.alloc(1_300_000, 'a,b\n') })
    await chipOf(page, 'prices.csv').waitFor()
    wire.refuse('uploadAttachment')
    await say(page, 'Read the prices')
    await page.getByText("Your message wasn't sent").waitFor()
    await page.getByText('Not now.').waitFor()
    await holds(page, 'Read the prices')
    await chipOf(page, 'prices.csv').waitFor()
    await box(page).press('Enter')
    await until(() => wire.sent('sendSessionMessage').length === 1)
    await chipOf(page, 'prices.csv').waitFor({ state: 'detached' })
    // The refused first piece, then all three.
    is('pieces', wire.sent('uploadAttachment').map(({ args }) => Buffer.from(String(args?.data), 'base64').length), [524_288, 524_288, 524_288, 251_424])
  },
  async 'a message whose file goes up slowly goes once, also when the person comes back and presses Send'({ wire, open }) {
    const page = await open('/session/cs_images')
    wire.delay('uploadAttachment', 5000)
    await attach(page, 'pay.csv')
    await say(page, 'Read the numbers')
    await until(() => wire.sent('uploadAttachment').length === 1)
    await go(page, '/session/cs_seo')
    await holds(page, '')
    await go(page, '/session/cs_images')
    await holds(page, 'Read the numbers')
    await box(page).press('Enter')
    await until(() => wire.sent('sendSessionMessage').length > 0)
    // The box that is on screen now empties, and Enter there sends nothing.
    await holds(page, '')
    await chipOf(page, 'pay.csv').waitFor({ state: 'detached' })
    await box(page).press('Enter')
    await page.waitForTimeout(1500)
    is('sends', wire.sent('sendSessionMessage').map(({ args }) => args?.text), ['Read the numbers'])
    is('uploads', wire.sent('uploadAttachment').length, 1)
  },
  async 'a refused message gives its file back with Edit'({ wire, open }) {
    const page = await open('/session/cs_images')
    wire.refuse('sendSessionMessage')
    await attach(page, 'pay.csv')
    await say(page, 'Read the numbers')
    await page.getByText('Not sent. Not now.').waitFor()
    await chipOf(page, 'pay.csv').waitFor({ state: 'detached' })
    await page.getByRole('button', { name: 'Edit', exact: true }).click()
    await holds(page, 'Read the numbers')
    await chipOf(page, 'pay.csv').waitFor()
    await box(page).press('Enter')
    await until(() => wire.sent('sendSessionMessage').length === 2)
    const [one, two] = wire.sent('sendSessionMessage').map(({ args }) => args?.attachments)
    is('files', two, one)
  },
  async 'what is written while a session starts goes along into it'({ wire, open }) {
    const page = await open('/')
    wire.delay('createSession', 5000)
    await say(page, 'Bake the bread')
    await until(() => wire.sent('createSession').length === 1)
    // Its page is there with the words that went, and the box is free for more.
    await begins(page).getByText('Starting Claude Code').waitFor()
    is('first message', await shows(page, 'Bake the bread'), 1)
    await holds(page, '')
    await box(page).fill('And the rolls')
    await attach(page, 'late.csv')
    await inSession(page)
    await holds(page, 'And the rolls')
    await chipOf(page, 'late.csv').waitFor()
    is('messages', wire.sent('sendSessionMessage').length, 0)
    await box(page).press('Enter')
    await until(() => wire.sent('sendSessionMessage').length === 1)
    is('its files', (wire.sent('sendSessionMessage')[0]!.args!.attachments as string[]).length, 1)
    await go(page, '/')
    await holds(page, '')
  },
  async 'a start before the projects are in waits for those of this computer, also when its engine takes long'({ wire, open }) {
    // On a device that kept nothing yet. After 4 s New session goes on with the cloud's list alone.
    await wire.leave('local')
    const page = await open('/')
    await say(page, 'Bake the bread')
    await page.waitForTimeout(6_000)
    is('starts', wire.sent('createSession').length, 0)
    await holds(page, 'Bake the bread')
    wire.back('local')
    await until(() => wire.sent('createSession').length === 1)
    is('its project', wire.sent('createSession')[0]!.args!.project, 'pr_app')
  },
  async 'a start that fails says why on its page, keeps every word, and goes again'({ wire, open }) {
    const page = await open('/')
    // The refusal itself comes late: the page's own reads use up a delay of anything before it.
    wire.refuse('createSession', 2, 3000)
    await say(page, 'Bake the bread')
    await holds(page, '')
    await box(page).fill('And the rolls')
    await begins(page).getByText('Not now.').waitFor()
    is('first message', await shows(page, 'Bake the bread'), 1)
    await holds(page, 'And the rolls')
    await page.reload()
    await begins(page).getByText('Not now.').waitFor()
    is('first message after a reload', await shows(page, 'Bake the bread'), 1)
    await page.getByRole('button', { name: 'Try again' }).click()
    await until(() => wire.sent('createSession').length === 2)
    await begins(page).getByText('Not now.').waitFor()
    await page.getByRole('button', { name: 'Edit message' }).click()
    await holds(page, 'Bake the bread\n\nAnd the rolls')
    is('rows of it', await page.locator('aside').getByText('Bake the bread').count(), 0)
  },
  async 'a start that fails is still on its page after a reload, also when the app learns late who the person is'({ wire, open }) {
    const page = await open('/')
    wire.refuse('createSession')
    await say(page, 'Bake the bread')
    await begins(page).getByText('Not now.').waitFor()
    await box(page).fill('And the rolls')
    wire.personAfter = 4000
    await page.reload()
    await begins(page).getByText('Not now.').waitFor()
    is('first message', await shows(page, 'Bake the bread'), 1)
    await holds(page, 'And the rolls')
  },
  async 'several starts at once: each has its row and its page from the first moment'({ wire, open }) {
    const page = await open('/')
    wire.delay('createSession', 6000)
    wire.refuse('createSession', 1, 4000)
    await say(page, 'Bake the bread')
    await begins(page).getByText('Starting Claude Code').waitFor()
    await box(page).fill('Then slice it')
    await go(page, '/')
    await holds(page, '')
    await page.getByRole('button', { name: /Opus/ }).first().waitFor()
    await say(page, 'Wash the car')
    await page.getByRole('log').getByText('Wash the car').waitFor()
    for (const words of ['Bake the bread', 'Wash the car']) await row(page, words).waitFor()
    // Back and forward go between them.
    await row(page, 'Bake the bread').click()
    await holds(page, 'Then slice it')
    is('its message', [await shows(page, 'Bake the bread'), await shows(page, 'Wash the car')], [1, 0])
    // By the key: in a browser the page has no such buttons.
    await page.keyboard.press('ControlOrMeta+[')
    await page.getByRole('log').getByText('Wash the car').waitFor()
    await begins(page).getByText('Not now.').waitFor()
    await page.keyboard.press('ControlOrMeta+]')
    await inSession(page)
    await holds(page, 'Then slice it')
    is('starts', wire.keys('createSession'), 2)
    is('rows', [await row(page, 'Bake the bread').count(), await row(page, 'Wash the car').count()], [1, 1])
  },
  async 'straight to the session: Enter on a next message while it starts sends it once the session is there'({ wire, open }) {
    const page = await open('/')
    wire.delay('createSession', 5000)
    await say(page, 'Bake the bread')
    await begins(page).getByText('Starting Claude Code').waitFor()
    await attach(page, 'pans.csv')
    await say(page, 'Then slice it')
    await page.getByText('Your message goes as soon as the session has started.').waitFor()
    await holds(page, 'Then slice it')
    is('sent too early', wire.sent('sendSessionMessage').length, 0)
    await inSession(page)
    await until(() => wire.sent('sendSessionMessage').length === 1)
    is('its files', (wire.sent('sendSessionMessage')[0]!.args!.attachments as string[]).length, 1)
    await holds(page, '')
    // Changed after the press, it is the person's to send.
    await go(page, '/')
    await holds(page, '')
    wire.delay('createSession', 5000)
    await say(page, 'Wash the car')
    await page.getByRole('log').getByText('Wash the car', { exact: true }).waitFor()
    await say(page, 'Then dry it')
    await box(page).fill('Then dry it and')
    await inSession(page)
    await page.waitForTimeout(1500)
    await holds(page, 'Then dry it and')
    is('messages', wire.keys('sendSessionMessage'), 1)
  },
  async 'Escape stops the agent, also while the card of a session is open under the pointer'({ wire, open }) {
    const page = await open('/session/cs_images')
    await box(page).waitFor()
    // The list still moves down while its other parts come.
    await page.getByText("Ana Souza's session").first().waitFor()
    const at = row(page, 'Add a dark theme').first()
    for (let last = '', same = 0; same < 4; await page.waitForTimeout(100)) {
      const now = JSON.stringify(await at.boundingBox())
      same = now === last ? same + 1 : 0
      last = now
    }
    await at.hover()
    await page.locator('[data-radix-popper-content-wrapper]').waitFor()
    await say(page, 'Bake the bread')
    await page.getByText('Esc to stop').waitFor()
    await page.keyboard.press('Escape')
    await until(() => wire.sent('interruptSession').length === 1)
    await page.locator('[data-radix-popper-content-wrapper]').waitFor({ state: 'detached' })
  },
  async 'straight to the session: the page is there with the next frame, and the prompt once in every frame'({ wire, open }) {
    const page = await open('/')
    wire.delay('createSession', 2500)
    await watchFrames(page, 'Bake the bread')
    await box(page).fill('Bake the bread')
    await press(page, () => wire.sent('createSession').length > 0)
    await inSession(page)
    await once(page, 'Bake the bread')
    await page.waitForTimeout(3000)
    await framesAre(page)
    is('calls that name the start', wire.calls.filter(({ args }) => JSON.stringify(args ?? {}).includes('new_')).map(({ call }) => call), [])
    is('starts', wire.keys('createSession'), 1)
  },
  async 'straight to the session: no empty page when its code comes late'({ wire, open }) {
    const page = await open('/', {
      // As a paste and Enter at once: the code of the session's page is still on its way.
      late: /\/SessionView-[^/]*\.js/,
    })
    await watchFrames(page, 'Bake the bread')
    await box(page).fill('Bake the bread')
    await press(page, () => wire.sent('createSession').length > 0)
    await inSession(page)
    await framesAre(page)
    is('starts', wire.keys('createSession'), 1)
  },
  async 'straight to the session: also when the start fails'({ wire, open }) {
    const page = await open('/')
    wire.refuse('createSession', 1, 1500)
    await watchFrames(page, 'Bake the bread')
    await box(page).fill('Bake the bread')
    await press(page, () => wire.sent('createSession').length > 0)
    await begins(page).getByText('Not now.').waitFor()
    await page.waitForTimeout(500)
    await framesAre(page)
  },
  async 'straight to the session: also when no answer comes, and Try again is the same start'({ wire, open }) {
    const page = await open('/')
    wire.lose('createSession')
    await watchFrames(page, 'Bake the bread')
    await box(page).fill('Bake the bread')
    await press(page, () => wire.sent('createSession').length > 0)
    await page.waitForTimeout(3000)
    await begins(page).getByText('Starting Claude Code').waitFor()
    await wire.drop()
    await page.getByRole('button', { name: 'Try again' }).or(page.getByRole('status').getByText(/Thinking|Writing/)).or(page.getByText('And that is done.')).first().waitFor({ timeout: 90_000 })
    if (await page.getByRole('button', { name: 'Try again' }).count()) await page.getByRole('button', { name: 'Try again' }).click()
    await inSession(page)
    await once(page, 'Bake the bread')
    await framesAre(page)
    is('keys', wire.keys('createSession'), 1)
  },
  async 'a start with a file whose answer is lost with the window is one session'({ wire, open }) {
    const page = await open('/')
    wire.lose('createSession')
    await attach(page, 'a.csv')
    await say(page, 'Bake the bread')
    await until(() => wire.sent('createSession').length === 1)
    await page.waitForTimeout(800)
    await quit(page)
    // Its row says it, and nothing starts by itself.
    const next = await open('/')
    await row(next, 'Bake the bread').first().click()
    await next.getByText(/Nexus was closed while this session started/).waitFor()
    await next.getByRole('log').getByText('a.csv').waitFor()
    is('starts by itself', wire.sent('createSession').length, 1)
    await next.getByRole('button', { name: 'Try again' }).click()
    await inSession(next)
    is('keys', wire.keys('createSession'), 1)
  },
  async 'a start whose answer is lost with the window is one session, also when it is written again'({ wire, open }) {
    // Only this computer's projects are in, so the first of them is where it starts.
    await wire.leave('cloud')
    const page = await open('/')
    wire.lose('createSession')
    await box(page).fill('Bake the bread')
    // While the lists are read, the message box says so and Enter does nothing.
    await press(page, () => wire.sent('createSession').length === 1)
    await quit(page)
    wire.back('cloud')
    const next = await open('/')
    // Now another one is the first.
    await next.getByText('Rewrite the quick start').first().waitFor()
    await row(next, 'Bake the bread').first().click()
    await next.getByRole('button', { name: 'Edit message' }).click()
    await holds(next, 'Bake the bread')
    await press(next, () => wire.sent('createSession').length === 2)
    await inSession(next)
    is('projects', new Set(wire.sent('createSession').map(({ args }) => args?.project)).size, 1)
    is('keys', wire.keys('createSession'), 1)
  },
  async 'one server restarts: its list and the other stay, and it takes the message once it is back'({ wire, open }) {
    const page = await open('/session/cs_images')
    // Its projects too: without them the list folds, and the row below is behind "Show more".
    await page.getByText('Write descriptions for each page').first().waitFor()
    await wire.leave('local')
    await say(page, 'Do the footer too')
    await page.getByText('Your message is sent once Nexus is connected.').waitFor()
    for (const title of ['Write descriptions for each page', 'Rewrite the quick start']) await page.getByText(title).first().waitFor()
    wire.back('local')
    await once(page, 'Do the footer too')
    is('keys', wire.keys('sendSessionMessage'), 1)
  },
}

/** Starts a cloud session with `text`, and answers its address once its page is there. */
async function startCloud(page: Page, text: string) {
  await box(page).fill(text)
  // An Enter before the tray says who pays starts nothing yet.
  let there = false
  void page.waitForFunction(() => /session\/(?!new_)/.test(location.hash)).then(() => (there = true), () => {})
  await press(page, () => there)
  await begins(page).getByText(/machine|Downloading|Connecting/i).first().waitFor()
  return (hashOf(page).then((hash) => hash.slice(1)))
}
/** Sends `text`, and presses Stop while the server has not answered. */
async function stopAtOnce(page: Page, wire: Wire, text: string) {
  await box(page).fill(text)
  await press(page, () => wire.sent('createSession').length > 0)
  await begins(page).getByRole('button', { name: 'Stop' }).click()
}
/** Its row in the sidebar. */
const row = (page: Page, text: string) => page.locator('[data-session], [data-needs], .group\\/session').getByRole('button', { name: new RegExp(`^${text}`) })
/** From the press of Enter on, looks at every frame: which page is there, and how often the prompt is on it. */
// As a text: tsx gives a function inside an evaluated one a name that the page does not know.
const watchFrames = (page: Page, words: string) =>
  page.evaluate(`(() => {
    const words = ${JSON.stringify(words)}
    const seen = (window.seen = [])
    const times = (window.times = [])
    let pressed = 0
    function see() {
      const view = document.querySelector('[data-view]:not([inert])')
      const box = view?.querySelector('textarea[data-composer]')
      const said = Array.from(view?.querySelectorAll('[data-said]') ?? []).filter((one) => one.textContent === words).length
      seen.push((view?.querySelector('[role=log]') ? 'session' : 'start') + ': ' + said + ' said, ' + (box ? (box.value === words ? 'box has it' : 'box free') : 'no box'))
      times.push(performance.now() - pressed)
      requestAnimationFrame(see)
    }
    addEventListener('keydown', ({ key }) => {
      if (key !== 'Enter' || seen.length) return
      pressed = performance.now()
      requestAnimationFrame(see)
    }, true)
  })()`)
async function framesAre(page: Page) {
  const frames = await page.evaluate(() => (window as unknown as { seen: string[] }).seen)
  // An Enter before the page could send leaves all as it was.
  const at = frames.findIndex((one) => one !== 'start: 0 said, box has it')
  console.log(`  the page of the session is there ${Math.round((await page.evaluate(() => (window as unknown as { times: number[] }).times))[at]!)} ms after Enter`)
  is('what the frames after Send show', [...new Set(frames.slice(at))], ['session: 1 said, box free'])
}
const shows = (page: Page, text: string) => page.getByRole('log').getByText(text, { exact: true }).count()

Object.assign(tests, {
  async 'slow cloud start: the first message shows while the machine comes up, also after a reload, and once when it is up'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    const at = await startCloud(page, 'Bake the bread')
    await page.getByRole('log').getByText('Bake the bread').waitFor({ timeout: 2_000 })
    is('first message at once', await shows(page, 'Bake the bread'), 1)
    await page.reload()
    // On a slow computer the machine can be up by now.
    await page.getByRole('log').getByText('Bake the bread').first().waitFor()
    await page.waitForTimeout(500)
    is('first message after a reload', await shows(page, 'Bake the bread'), 1)
    await once(page, 'Bake the bread')
    is('starts', wire.keys('createSession'), 1)
    await go(page, '/session/cs_docs')
    await go(page, at)
    await once(page, 'Bake the bread')
  },
  async 'a later message waits for the answer of the one before it, also after a reload'({ wire, open }) {
    const page = await open('/session/cs_docs')
    const list = page.getByRole('list', { name: 'Queued messages' })
    const row = (text: string) => list.getByRole('listitem').filter({ hasText: text })
    wire.swallow('sendSessionMessage')
    await say(page, 'Bake the bread')
    await until(() => wire.sent('sendSessionMessage').length === 1)
    for (const text of ['And the rolls', 'And the cake', 'Never mind this']) {
      await say(page, text)
      await row(text).getByText('Waits for the message before it').waitFor()
    }
    await row('Never mind this').hover()
    await row('Never mind this').getByRole('button', { name: 'Remove' }).click()
    await row('Never mind this').waitFor({ state: 'detached' })
    is('sends before the answer', wire.sent('sendSessionMessage').length, 1)
    await page.reload()
    await list.waitFor({ state: 'detached', timeout: 60_000 })
    await until(() => wire.keys('sendSessionMessage') === 3)
    await page.waitForFunction(() => ["Bake the bread", "And the rolls", "And the cake"].every((text) => document.querySelector("[role=log]")?.textContent?.includes(text)))
    is("the person's messages", await page.getByRole('log').getByText(/^(Bake the bread|And the rolls|And the cake|Never mind this)$/).allInnerTexts(), ['Bake the bread', 'And the rolls', 'And the cake'])
    is('keys', wire.keys('sendSessionMessage'), 3)
  },
  async 'a later message stays when the one before it is refused, and the person says'({ wire, open }) {
    const page = await open('/session/cs_docs')
    const list = page.getByRole('list', { name: 'Queued messages' })
    wire.refuse('sendSessionMessage', 1, 3_000)
    await say(page, 'Bake the bread')
    await say(page, 'And the rolls')
    await list.getByText("The message before it wasn't sent").waitFor()
    await page.waitForTimeout(500)
    is('sends', wire.sent('sendSessionMessage').length, 1)
    await page.getByRole('alert').getByRole('button', { name: 'Discard' }).click()
    await list.waitFor({ state: 'detached', timeout: 60_000 })
    await once(page, 'And the rolls')
    is('the refused one', await shows(page, 'Bake the bread'), 0)
    is('sends', wire.sent('sendSessionMessage').length, 2)
  },
  async 'slow cloud start: what is sent meanwhile waits, can change, and goes once each in its order'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread')
    for (const text of ['And the rolls', 'And the cake', 'Never mind this']) {
      await say(page, text)
      await page.getByRole('list', { name: 'Queued messages' }).getByText(text).waitFor()
    }
    await page.reload()
    const list = page.getByRole('list', { name: 'Queued messages' })
    await list.getByText('Never mind this').hover()
    await list.getByRole('listitem').filter({ hasText: 'Never mind this' }).getByRole('button', { name: 'Remove' }).click()
    await list.getByText('Never mind this').waitFor({ state: 'detached' })
    for (const text of ['Bake the bread', 'And the rolls', 'And the cake']) await page.getByRole('log').getByText(text, { exact: true }).waitFor({ timeout: 60_000 })
    await list.waitFor({ state: 'detached' })
    is('the person\'s messages', await page.getByRole('log').getByText(/^(Bake the bread|And the rolls|And the cake|Never mind this)$/).allInnerTexts(), ['Bake the bread', 'And the rolls', 'And the cake'])
    is('sends', wire.keys('sendSessionMessage'), 3)
  },
  async 'slow cloud start: a message whose answer is lost goes once'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread')
    wire.lose('sendSessionMessage')
    await say(page, 'And the rolls')
    await until(() => wire.sent('sendSessionMessage').length === 1)
    await wire.drop('cloud')
    await page.getByRole('log').getByText('And the rolls', { exact: true }).waitFor({ timeout: 60_000 })
    await page.getByRole('list', { name: 'Queued messages' }).waitFor({ state: 'detached' })
    is('times it shows', await shows(page, 'And the rolls'), 1)
    is('keys', wire.keys('sendSessionMessage'), 1)
  },
  async 'slow cloud start: one that fails keeps every word, also after a reload'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, too slow')
    await say(page, 'And the rolls')
    await page.getByRole('list', { name: 'Queued messages' }).getByText('And the rolls').waitFor()
    await box(page).fill('Not sent yet')
    // It goes from the queue to the page's messages. Each picture on the way has it in one of them.
    await page.evaluate(`(() => {
      window.without = 0
      const drawn = new MessageChannel()
      drawn.port1.onmessage = () => { if (!document.querySelector('[data-view]:not([inert])').innerText.includes('And the rolls')) window.without++ }
      const next = () => { drawn.port2.postMessage(0); requestAnimationFrame(next) }
      requestAnimationFrame(next)
    })()`)
    await begins(page).getByText(/didn't start within 30 minutes/).waitFor()
    is('pictures without the message that waited', await page.evaluate<number>('window.without'), 0)
    for (const when of ['then', 'after a reload']) {
      is(`first message ${when}`, await shows(page, 'Bake the bread, too slow'), 1)
      is(`message that waited ${when}`, await shows(page, 'And the rolls'), 1)
      is(`draft ${when}`, await box(page).inputValue(), 'Not sent yet')
      await page.reload()
      await begins(page).getByText(/didn't start within 30 minutes/).waitFor()
      await page.waitForTimeout(500)
    }
    is('starts', wire.keys('createSession'), 1)
  },
  async 'slow cloud start: a session that runs and then loses its machine gives back what waited, also after a restart, and only that'({ wire, open }) {
    let page = await open('/?project=pr_docs')
    // It stays at work: it asks for a permission that nobody gives.
    const at = await startCloud(page, 'Bake the bread with a permission')
    // Sent while it starts, so it was kept with the start, which the session's log ends.
    await say(page, 'And the rolls')
    await page.getByRole('button', { name: /^Allow/ }).first().waitFor({ timeout: 60_000 })
    await attach(page, 'salaries.csv')
    // Enter goes into the turn under way, and with the other key it waits for the end of the turn.
    const later = async (text: string) => {
      await box(page).fill(text)
      await box(page).press('Control+Enter')
    }
    await later('And the cake')
    const queue = page.getByRole('list', { name: 'Queued messages' })
    await queue.getByText('And the cake').waitFor()
    await later('Then the machine dies')
    // Of the window that is open then.
    const never = () => page.getByRole('list', { name: 'Messages not sent' })
    const all = ['And the rolls', 'And the cake', 'Then the machine dies']
    for (const when of ['then', 'after a reload', 'after a restart']) {
      for (const text of all) await never().getByText(text, { exact: true }).waitFor({ timeout: 30_000 })
      is(`what was not sent ${when}`, await never().getByRole('listitem').count(), 3)
      // Nobody hears an answer to the question it was at, and there is nothing to stop.
      await page.getByRole('log').getByText('This session ended before the agent finished').waitFor()
      is(`what still asks or runs ${when}`, (await page.getByRole('button', { name: /^(Allow|Deny|Stop|Continue)/ }).count()) + (await page.getByText('Waiting for you', { exact: true }).count()), 0)
      await page.getByRole('log').getByText('Bake the bread with a permission').first().waitFor()
      is(`the message that ran ${when}`, await shows(page, 'Bake the bread with a permission'), 1)
      await never().getByText('salaries.csv').waitFor()
      if (when === 'then') await page.reload()
      if (when === 'after a reload') {
        await quit(page)
        page = await open(at)
      }
    }
    await page.getByRole('button', { name: 'Move to a new session' }).click()
    await holds(page, all.join('\n\n'))
    await page.getByText('Attach these files again').first().waitFor()
    is('sends', wire.keys('sendSessionMessage'), 3)
    await go(page, at)
    await page.getByRole('log').getByText('Bake the bread with a permission').waitFor()
    await page.waitForTimeout(500)
    is('what is left there', await never().count(), 0)
  },
  async 'slow cloud start: what is typed when the session ends goes along to the new one, with its file'({ open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread with a permission')
    await page.getByRole('button', { name: /^Allow/ }).first().waitFor({ timeout: 60_000 })
    await box(page).fill('Then the machine dies')
    await box(page).press('Control+Enter')
    await attach(page, 'salaries.csv')
    await box(page).fill('Half a thought')
    await page.getByText('What you wrote here comes along.').waitFor({ timeout: 60_000 })
    is('message boxes', await box(page).count(), 0)
    await page.getByRole('button', { name: 'Move to a new session' }).click()
    await holds(page, 'Then the machine dies\n\nHalf a thought')
    await chipOf(page, 'salaries.csv').waitFor()
  },
  async 'slow cloud start: no button to a new session works before it is known what the ended one did not get'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread with a permission')
    await page.getByRole('button', { name: /^Allow/ }).first().waitFor({ timeout: 60_000 })
    const later = async (text: string) => {
      await box(page).fill(text)
      await box(page).press('Control+Enter')
    }
    await later('Then the machine dies')
    await until(() => wire.sent('sendSessionMessage').length === 1)
    // One is on its way when the session ends, and its answer takes long. What became of the other takes a while too.
    wire.refuse('sendSessionMessage', 1, 6_000, 'session_ended')
    wire.delay('getTurn', 3_000)
    await later('And the rolls')
    await box(page).fill('Half a thought')
    await page.getByText('This session ended.', { exact: false }).last().waitFor({ timeout: 60_000 })
    const ways = page.locator('main [data-bottom-bar]:not([inert] *)').getByRole('button', { name: /new session/i })
    for (const end = Date.now() + 15_000; await ways.first().isDisabled(); await page.waitForTimeout(20)) if (Date.now() > end) throw new Error('No button works, though all is known')
    is('buttons', await ways.count(), 1)
    await ways.click()
    await holds(page, 'Then the machine dies\n\nAnd the rolls\n\nHalf a thought')
  },
  async 'slow cloud start: a PDF is refused at the box and the words stay, and on this computer it goes'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await box(page).fill('Read the recipe')
    await page.locator('main [data-view]:not([inert]) input[type=file]').first().setInputFiles({ name: 'recipe.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4') })
    const no = page.getByText("PDFs don't work in cloud sessions yet")
    await no.waitFor()
    await box(page).press('Enter')
    await page.waitForTimeout(500)
    is('starts', wire.sent('createSession').length, 0)
    is('files sent', wire.sent('uploadAttachment').length, 0)
    await holds(page, 'Read the recipe')
    // The same message, for a project on this computer.
    await go(page, '/?project=pr_website')
    await no.waitFor({ state: 'detached' })
    await chipOf(page, 'recipe.pdf').waitFor()
    await holds(page, 'Read the recipe')
    await page.getByRole('button', { name: 'Remove recipe.pdf' }).click()
    await go(page, '/?project=pr_docs')
    await startCloud(page, 'Read the recipe')
  },
  async 'slow cloud start: a file of a message that waited is named when the start fails'({ open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, too slow')
    await attach(page, 'salaries.csv')
    await say(page, 'And the rolls')
    await page.getByRole('list', { name: 'Queued messages' }).getByText('And the rolls').waitFor()
    await page.reload()
    await page.getByRole('button', { name: 'Edit message' }).click({ timeout: 60_000 })
    await holds(page, 'Bake the bread, too slow\n\nAnd the rolls')
    await page.getByText('salaries.csv').first().waitFor()
  },
  async 'slow cloud start that keeps what waited: a failed session offers no Resume, and its messages go on in a new one'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    const at = await startCloud(page, 'Bake the bread with a permission')
    await page.getByRole('button', { name: /^Allow/ }).first().waitFor({ timeout: 30_000 })
    for (const text of ['And the rolls', 'Then the machine dies']) {
      await box(page).fill(text)
      await box(page).press('Control+Enter')
      await page.getByRole('list', { name: 'Queued messages' }).getByText(text).waitFor()
    }
    const never = page.getByRole('list', { name: 'Messages not sent' })
    for (const when of ['then', 'on a device that never had the words']) {
      await never.getByText('Then the machine dies').waitFor({ timeout: 30_000 })
      is(`rows ${when}`, await never.getByRole('listitem').count(), 2)
      is(`ways to send them there ${when}`, await page.getByRole('button', { name: /^(Resume|Send now|Pause)$/ }).count(), 0)
      is(`message boxes ${when}`, await box(page).count(), 0)
      await page.getByRole('status').getByText('This session ended.').waitFor()
      if (when !== 'then') break
      await page.evaluate(() => localStorage.clear())
      await page.reload()
    }
    is('buttons to a new session', await page.locator('main [data-bottom-bar]:not([inert] *)').getByRole('button', { name: /new session/i }).count(), 1)
    await page.getByRole('button', { name: 'Move to a new session' }).click()
    await holds(page, 'And the rolls\n\nThen the machine dies')
    await go(page, at)
    await page.getByRole('log').getByText('Bake the bread with a permission').waitFor()
    await page.waitForTimeout(500)
    is('what is left there', await never.count(), 0)
    is('sends', wire.keys('sendSessionMessage'), 2)
    is('changes in the queue', wire.sent('changeQueuedMessage').length, 0)
  },
  async 'slow cloud start that can be ended: Stop ends it, and an answer that is lost does not end it twice'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, sticks')
    await box(page).fill('Not sent yet')
    wire.swallow('cancelSessionStart')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await until(() => wire.sent('cancelSessionStart').length === 1)
    is('said to be gone before the server says so', await page.getByText(/Its cloud machine was deleted/).count(), 0)
    await page.reload()
    await page.getByText(/Its cloud machine was deleted/).first().waitFor({ timeout: 60_000 })
    await go(page, '/')
    await holds(page, 'Bake the bread, sticks\n\nNot sent yet')
    is('times it is asked for, as one', [wire.sent('cancelSessionStart').length > 1, wire.keys('cancelSessionStart')], [true, 1])
    is('deletes', wire.sent('deleteSession').length, 0)
  },
  async 'slow cloud start that can be ended: an agent that began in the same moment goes on, and nothing is deleted'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    const at = await startCloud(page, 'Bake the bread')
    // The press leaves the page while it starts, and reaches the server after that.
    wire.refuse('cancelSessionStart', 1, 2_000, 'session_started')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    // First of all: with a plain delete the session is lost here, with the agent at work in it.
    await until(() => wire.calls.some(({ call }) => call === 'cancelSessionStart' || call === 'deleteSession'))
    is('sessions deleted under an agent that has begun', wire.sent('deleteSession').length, 0)
    await page.getByText('The agent has already started').first().waitFor()
    is('still on the session', (await hashOf(page)).slice(1), at)
    await once(page, 'Bake the bread')
    is('deletes', wire.sent('deleteSession').length, 0)
    await go(page, '/?project=pr_docs')
    await holds(page, '')
  },
  async 'slow cloud start that can be ended: one that no list has yet is ended with the same call, not deleted'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, sticks')
    wire.swallow('cancelSessionStart')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await until(() => wire.sent('cancelSessionStart').length === 1)
    // As after a quit, with a list that is behind: it does not say whether the agent has begun.
    await page.evaluate(() => {
      const key = Object.keys(localStorage).find((one) => /\/leaving\/[^/]+$/.test(one))!
      localStorage.setItem(key.replace(/[^/]+$/, 'cs_unlisted'), localStorage.getItem(key)!)
      localStorage.removeItem(key)
    })
    await quit(page)
    await open('/')
    const about = () => wire.calls.filter(({ args }) => args?.session === 'cs_unlisted').map(({ call }) => call).filter((call) => call === 'cancelSessionStart' || call === 'deleteSession')
    await until(() => about().length > 0)
    is('how it was ended', [...new Set(about())], ['cancelSessionStart'])
  },
  async 'slow cloud start that can be ended: Start again ends the one that failed first'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, too slow')
    await page.getByRole('button', { name: 'Start again' }).click({ timeout: 40_000 })
    await until(() => wire.sent('createSession').length === 2)
    is('order', wire.calls.map(({ call }) => call).filter((call) => /^(create|delete|cancel)Session/.test(call ?? '')), ['createSession', 'cancelSessionStart', 'createSession'])
  },
  async 'slow cloud start: Stop deletes the machine and gives every word back'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, sticks')
    await say(page, 'And the rolls')
    await page.getByRole('list', { name: 'Queued messages' }).getByText('And the rolls').waitFor()
    await box(page).fill('Not sent yet')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText('Deleting the machine first').waitFor()
    is('said to be gone before the server says so', await page.getByText('Its cloud machine was deleted.', { exact: true }).count(), 0)
    await page.getByText('Its cloud machine was deleted.', { exact: true }).waitFor()
    await holds(page, 'Bake the bread, sticks\n\nAnd the rolls\n\nNot sent yet')
    is('starts', wire.keys('createSession'), 1)
    is('deletes', wire.keys('deleteSession'), 1)
    await page.reload()
    await holds(page, 'Bake the bread, sticks\n\nAnd the rolls\n\nNot sent yet')
  },
  async 'slow cloud start: a stop with no answer is not called done, and can be asked again'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, sticks')
    // Not the first time, and not when the app asks by itself after the reload.
    wire.swallow('deleteSession')
    wire.swallow('deleteSession')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText('Deleting the machine first').waitFor()
    // The words come before the call leaves the page. A reload in between would leave one more to swallow: "Try again".
    await until(() => wire.sent('deleteSession').length === 1)
    await page.reload()
    // Said at once after a reload. Then the app asks by itself, and says it again when that gets no answer either.
    await until(() => wire.sent('deleteSession').length === 2)
    await page.getByText(/hasn't confirmed that the machine is gone/).waitFor({ timeout: 60_000 })
    is('first message', await shows(page, 'Bake the bread, sticks'), 1)
    await begins(page).getByRole('button', { name: 'Try again' }).click()
    await page.getByText('Its cloud machine was deleted.', { exact: true }).waitFor()
    await holds(page, 'Bake the bread, sticks')
    is('starts', wire.keys('createSession'), 1)
  },
  async 'slow cloud start: an Enter on the choices of the last run waits for the answers of this one, and asks who pays if it was not shown'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    const tray = (page: Page) => page.locator('main [data-view="home"]').getByRole('button', { name: /Opus/ })
    await tray(page).first().waitFor()
    // The list of this run is kept for the next one, a moment after it came.
    await page.waitForFunction(() => Object.keys(localStorage).some((key) => key.includes('/last-start/cloud')) && Object.entries(localStorage).some(([key, value]) => key.includes('/list/cloud') && value.includes('pr_docs')))
    await quit(page)
    wire.line = 4_000
    let known = () => {}
    wire.billing = new Promise((go) => (known = go))
    const next = await open('/?project=pr_docs')
    await tray(next).first().waitFor()
    await box(next).fill('Bake the bread, early')
    is('the lists', await box(next).getAttribute('aria-description'), 'Your projects are still loading.')
    await box(next).press('Enter')
    // The tray learns who pays after that Enter, so nobody saw it: that is asked before anything starts.
    known()
    await next.getByText("This session will use your organization's key.").first().waitFor()
    is('starts before the answers', wire.sent('createSession').length, 0)
    await next.getByRole('button', { name: 'Start', exact: true }).click()
    await until(() => wire.sent('createSession').length > 0)
    is('words', wire.sent('createSession').map(({ args }) => args?.text), ['Bake the bread, early'])
  },
  async 'slow cloud start: a stop whose answer is lost still gives the words back once the session is gone'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, sticks')
    wire.lose('deleteSession')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText(/Its cloud machine was deleted/).first().waitFor({ timeout: 60_000 })
    await page.waitForTimeout(1_000)
    is('words', await go(page, '/').then(() => box(page).inputValue()), 'Bake the bread, sticks')
    is('starts', wire.keys('createSession'), 1)
  },
  async 'slow cloud start: Start again makes one new session with every word, after the old machine is gone'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, too slow')
    await say(page, 'And the rolls')
    await page.getByRole('list', { name: 'Queued messages' }).getByText('And the rolls').waitFor()
    await box(page).fill('Not sent yet')
    const was = await hashOf(page)
    await page.getByRole('button', { name: 'Start again' }).dblclick({ timeout: 40_000 })
    await page.waitForFunction((old) => /session\/(?!new_)/.test(location.hash) && location.hash !== old, was)
    await page.getByRole('log').getByText('And the rolls').waitFor()
    is('starts', wire.keys('createSession'), 2)
    is('deletes', wire.keys('deleteSession'), 1)
    const order = wire.calls.map(({ call }) => call).filter((call) => call === 'createSession' || call === 'deleteSession')
    is('order', order, ['createSession', 'deleteSession', 'createSession'])
    const [first, second] = wire.sent('createSession').map(({ args }): Record<string, unknown> => ({ ...args, idempotencyKey: undefined }))
    is('the same start', second, first)
    is('its key comes from the old session', wire.sent('createSession')[1]!.args!.idempotencyKey, `again:${was.split('/').at(-1)}`)
    is('the second message', wire.sent('sendSessionMessage').at(-1)!.args!.text, 'And the rolls')
    is('it goes to the new session', wire.sent('sendSessionMessage').at(-1)!.args!.session !== was.split('/').at(-1), true)
    await holds(page, 'Not sent yet')
  },
  async 'slow cloud start: Start again that is refused keeps the words on the page'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, no room')
    await page.getByRole('button', { name: 'Start again' }).waitFor({ timeout: 40_000 })
    wire.refuse('createSession')
    await page.getByRole('button', { name: 'Start again' }).click()
    await begins(page).getByText('Not now.').waitFor()
    is('first message', await shows(page, 'Bake the bread, no room'), 1)
    await page.reload()
    await begins(page).getByText('Not now.').waitFor()
    await page.getByRole('button', { name: 'Edit message' }).click()
    await holds(page, 'Bake the bread, no room')
    is('starts asked for', wire.sent('createSession').length, 2)
  },
  async 'slow cloud start: Start again takes the files along'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await attach(page, 'salaries.csv')
    await startCloud(page, 'Bake the bread, too slow')
    await page.getByRole('button', { name: 'Start again' }).waitFor({ timeout: 40_000 })
    // After a restart too: the file is read from this device then.
    await page.reload()
    await page.getByRole('button', { name: 'Start again' }).click()
    await until(() => wire.sent('createSession').length === 2)
    const [first, second] = wire.sent('createSession').map(({ args }) => args!.attachments as string[])
    is('files of the first start', first!.length, 1)
    is('files of the second start', second!.length, 1)
    is('the same file twice', second![0] === first![0], false)
    is('uploads', wire.sent('uploadAttachment').map(({ args }) => args!.name), ['salaries.csv', 'salaries.csv'])
  },
  async 'slow cloud start: Start again with a file that cannot be uploaded keeps the file and the words'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await attach(page, 'salaries.csv')
    await startCloud(page, 'Bake the bread, too slow')
    await page.getByRole('button', { name: 'Start again' }).waitFor({ timeout: 40_000 })
    wire.refuse('uploadAttachment')
    await page.getByRole('button', { name: 'Start again' }).click()
    await begins(page).getByText('Not now.').waitFor()
    await page.getByRole('log').getByText('salaries.csv').waitFor()
    await page.getByRole('button', { name: 'Edit message' }).click()
    await holds(page, 'Bake the bread, too slow')
    await chipOf(page, 'salaries.csv').waitFor()
    is('starts', wire.sent('createSession').length, 1)
  },
  async 'slow cloud start: Start again with no answer is one session when it is sent again, also after a restart'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, too slow')
    await say(page, 'And the rolls')
    await page.getByRole('list', { name: 'Queued messages' }).getByText('And the rolls').waitFor()
    await page.getByRole('button', { name: 'Start again' }).waitFor({ timeout: 40_000 })
    wire.lose('createSession')
    await page.getByRole('button', { name: 'Start again' }).click()
    await until(() => wire.sent('createSession').length === 2)
    await quit(page)
    wire.delay('resolveSessionStart', 2_500)
    const next = await open('/?project=pr_docs')
    await row(next, 'Bake the bread, too slow').first().click()
    await next.getByRole('button', { name: 'Edit message' }).click()
    await holds(next, 'Bake the bread, too slow\n\nAnd the rolls')
    // An Enter that sends nothing, because the page does not say yet who pays, does not make it another start.
    await press(next, () => wire.sent('createSession').length === 3)
    await next.waitForFunction(() => /session\/(?!new_)/.test(location.hash))
    const [, second, third] = wire.sent('createSession')
    is('the same start', third!.args, second!.args)
    await until(() => wire.sent('sendSessionMessage').length === 2)
    is('the message after it', wire.sent('sendSessionMessage')[1]!.args!.text, 'And the rolls')
  },
  async 'slow cloud start: other words under the same key are not dropped'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, too slow')
    await page.getByRole('button', { name: 'Start again' }).waitFor({ timeout: 40_000 })
    // As another device that was first, with words that it had changed.
    wire.refuse('createSession', 1, 0, 'idempotency_key_reused')
    await page.getByRole('button', { name: 'Start again' }).click()
    await page.getByText(/already started again with a different message/).first().waitFor()
    await page.getByRole('button', { name: 'Edit message' }).click()
    await holds(page, 'Bake the bread, too slow')
    await press(page, () => wire.sent('createSession').length === 3)
    is('a start of its own', String(wire.sent('createSession')[2]!.args!.idempotencyKey).startsWith('again:'), false)
  },
  async 'slow cloud start: a quit in the middle of a Stop ends it at the next start, and the words are back'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, sticks')
    await say(page, 'And the rolls')
    await page.getByRole('list', { name: 'Queued messages' }).getByText('And the rolls').waitFor()
    // The app goes before the server hears of it.
    wire.swallow('deleteSession')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText('Deleting the machine first').waitFor()
    await until(() => wire.sent('deleteSession').length === 1)
    await quit(page)
    const next = await open('/?project=pr_docs')
    await next.getByText(/Its cloud machine was deleted/).first().waitFor({ timeout: 40_000 })
    await holds(next, 'Bake the bread, sticks\n\nAnd the rolls')
    is('deletes', wire.sent('deleteSession').length, 2)
    is('starts', wire.sent('createSession').length, 1)
  },
  async 'slow cloud start: a quit in the middle of a Stop that the server cannot confirm says that it may cost money'({ wire, open }) {
    const page = await open("/?project=pr_docs")
    const at = await startCloud(page, "Bake the bread, sticks, won't go")
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText('Deleting the machine first').waitFor()
    await until(() => wire.sent('deleteSession').length === 1)
    await quit(page)
    const next = await open('/?project=pr_docs')
    await until(() => wire.sent('deleteSession').length === 2)
    is('said to be gone', await next.getByText(/was deleted/).count(), 0)
    await next.getByText(/It may still cost money/).first().waitFor({ timeout: 60_000 })
    await go(next, at)
    await next.getByText(/hasn't confirmed that the machine is gone/).waitFor()
    is('first message', await shows(next, "Bake the bread, sticks, won't go"), 1)
  },
  async 'slow cloud start: Stop gives the files back too, and they go with the next send'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await attach(page, 'salaries.csv')
    await startCloud(page, 'Bake the bread, sticks')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText('Its cloud machine was deleted.', { exact: true }).waitFor()
    await holds(page, 'Bake the bread, sticks')
    await chipOf(page, 'salaries.csv').waitFor()
    await press(page, () => wire.sent('createSession').length === 2)
    is('uploads', wire.sent('uploadAttachment').map(({ args }) => args!.name), ['salaries.csv', 'salaries.csv'])
    is('files of the second start', (wire.sent('createSession')[1]!.args!.attachments as string[]).length, 1)
  },
  async 'slow cloud start: a quit in the middle of a Stop gives the files back too, also when the server was done'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await attach(page, 'salaries.csv')
    await startCloud(page, 'Bake the bread, sticks')
    // The server deletes it, and the app goes before it hears of that.
    wire.lose('deleteSession')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText('Deleting the machine first').waitFor()
    await page.waitForTimeout(600)
    await quit(page)
    await new Promise((go) => setTimeout(go, 4_000))
    const next = await open('/?project=pr_docs')
    await holds(next, 'Bake the bread, sticks')
    await chipOf(next, 'salaries.csv').waitFor()
    // Its bytes are read from this device by now, or it says that they are gone.
    await next.waitForTimeout(6_000)
    is('files that are gone', await next.getByText('No longer available').count(), 0)
    await press(next, () => wire.sent('createSession').length === 2)
    is('files of the second start', (wire.sent('createSession')[1]!.args!.attachments as string[]).length, 1)
  },
  async 'slow cloud start: a file that cannot come back after a quit is named, and nothing goes without it'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await attach(page, 'salaries.csv')
    await attach(page, 'names.csv')
    await startCloud(page, 'Bake the bread, sticks')
    wire.swallow('deleteSession')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText('Deleting the machine first').waitFor()
    await page.waitForTimeout(600)
    // One of the two is gone from the disk.
    await page.evaluate(() => new Promise<void>((done, fail) => {
      const open = indexedDB.open('nexus-drafts', 1)
      open.onerror = () => fail(open.error)
      open.onsuccess = () => {
        const work = open.result.transaction('files', 'readwrite')
        const all = work.objectStore('files').getAllKeys()
        const name = Object.entries({ ...localStorage }).filter(([key]) => key.includes('/files/')).flatMap(([, value]) => JSON.parse(String(value)) as { id: string; name: string }[]).find((one) => one.name === 'salaries.csv')!.id
        all.onsuccess = () => all.result.filter((key) => (key as string[])[1] === name).forEach((key) => work.objectStore('files').delete(key))
        work.oncomplete = () => (open.result.close(), done())
      }
    }))
    await quit(page)
    const next = await open('/?project=pr_docs')
    await holds(next, 'Bake the bread, sticks')
    const gone = next.getByRole('list', { name: 'Attached files' }).getByRole('listitem').filter({ hasText: 'No longer available' })
    await gone.first().waitFor()
    is('files that are gone', await gone.allInnerTexts().then((all) => all.map((one) => one.split('\n')[0])), ['salaries.csv'])
    await chipOf(next, 'names.csv').waitFor()
    for (let n = 0; n < 4; n++) await box(next).press('Enter')
    await next.getByText(/salaries\.csv: This file is no longer available/).first().waitFor()
    is('starts', wire.sent('createSession').length, 1)
    await holds(next, 'Bake the bread, sticks')
  },
  async 'slow cloud start: Stop before the server has answered waits for its answer, then deletes that session'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await attach(page, 'salaries.csv')
    wire.delay('createSession', 4_000)
    await stopAtOnce(page, wire, 'Bake the bread, sticks')
    await page.waitForTimeout(1_000)
    is('called stopped too soon', await page.getByText('Start stopped').count(), 0)
    is('deletes before the answer', wire.sent('deleteSession').length, 0)
    await page.getByText('Start stopped').first().waitFor()
    await holds(page, 'Bake the bread, sticks')
    await chipOf(page, 'salaries.csv').waitFor()
    is('starts', wire.keys('createSession'), 1)
    is('deletes', wire.sent('deleteSession').length, 1)
    // The same words after it are a start of their own.
    await press(page, () => wire.sent('createSession').length === 2)
    is('keys', wire.keys('createSession'), 2)
  },
  async 'slow cloud start: Stop before an answer that never comes asks for the same start until it knows'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    wire.lose('createSession', 2)
    await stopAtOnce(page, wire, 'Bake the bread, sticks')
    await page.getByText("Nexus hasn't confirmed that the start is stopped").first().waitFor({ timeout: 60_000 })
    is('called stopped', await page.getByText('Start stopped').count(), 0)
    await holds(page, 'Bake the bread, sticks')
    await page.getByText('Start stopped').first().waitFor({ timeout: 90_000 })
    const sent = wire.sent('createSession').map(({ args }) => JSON.stringify(args))
    is('all are the same start', new Set(sent).size, 1)
    is('deletes', wire.sent('deleteSession').length, 1)
    await holds(page, 'Bake the bread, sticks')
  },
  async 'slow cloud start: a quit right after such a Stop ends it at the next start'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await attach(page, 'salaries.csv')
    wire.lose('createSession')
    await stopAtOnce(page, wire, 'Bake the bread, sticks')
    await page.getByText('Waiting for the cloud to say which machine to delete').waitFor()
    await quit(page)
    const next = await open('/?project=pr_docs')
    await next.getByText('Start stopped').first().waitFor({ timeout: 40_000 })
    const sent = wire.sent('createSession').map(({ args }) => JSON.stringify(args))
    is('starts sent', sent.length, 2)
    is('all are the same start', new Set(sent).size, 1)
    is('deletes', wire.sent('deleteSession').length, 1)
    await holds(next, 'Bake the bread, sticks')
    await chipOf(next, 'salaries.csv').waitFor()
    await next.reload()
    await holds(next, 'Bake the bread, sticks')
    await next.waitForTimeout(2_000)
    is('starts after one more restart', wire.sent('createSession').length, 2)
  },
  async 'slow cloud start: Stop before a refusal has nothing to delete'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    wire.refuse('createSession', 1, 2_500)
    await stopAtOnce(page, wire, 'Bake the bread, sticks')
    await page.getByText('No cloud machine was started.').first().waitFor()
    is('starts', wire.sent('createSession').length, 1)
    is('deletes', wire.sent('deleteSession').length, 0)
    await holds(page, 'Bake the bread, sticks')
  },
  async 'slow cloud start: a delete that the server refuses says that the session is still there, and goes again'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, sticks')
    wire.refuse('deleteSession')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText(/It is still there and may cost money/).waitFor()
    is('called stopped', await page.getByText('Start stopped').count(), 0)
    await page.getByRole('button', { name: 'Try again' }).click()
    await page.getByText('Its cloud machine was deleted.', { exact: true }).waitFor()
    await holds(page, 'Bake the bread, sticks')
    is('deletes', wire.sent('deleteSession').length, 2)
  },
  async 'slow cloud start: Stop and Start again never throw away work of an agent that has started'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    const at = await startCloud(page, 'Bake the bread, sticks')
    wire.refuse('deleteSession', 1, 0, 'confirmation_required')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText('The agent has already started').first().waitFor()
    is('still on the session', await (hashOf(page).then((hash) => hash.slice(1))), at)
    await go(page, '/?project=pr_docs')
    await holds(page, '')
    await startCloud(page, 'Bake the rolls, too slow')
    await page.getByRole('button', { name: 'Start again' }).waitFor({ timeout: 40_000 })
    wire.refuse('deleteSession', 1, 0, 'confirmation_required')
    await page.getByRole('button', { name: 'Start again' }).click()
    await until(() => wire.sent('deleteSession').length === 2)
    await page.waitForTimeout(1_500)
    is('starts', wire.sent('createSession').length, 2)
    is('deletes that give work up', wire.sent('deleteSession').filter(({ args }) => args?.discardUncommitted).length, 0)
  },
  async 'slow cloud start: the words and the files are on this device before the server is told to delete'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await attach(page, 'salaries.csv')
    await startCloud(page, 'Bake the bread, sticks')
    wire.swallow('deleteSession')
    await box(page).fill('Typed just now')
    // In one go, so that nothing is written by the clock in between.
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await until(() => wire.sent('deleteSession').length === 1)
    const all = await page.evaluate(() => Object.entries({ ...localStorage }).filter(([key]) => /\/(starting|files|draft)\//.test(key)).map(([, value]) => String(value)).join(' '))
    for (const one of ['Bake the bread, sticks', 'salaries.csv', 'Typed just now']) is(`kept: ${one}`, all.includes(one), true)
  },
  async 'slow cloud start: two windows after a quit end a Stop once'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    await startCloud(page, 'Bake the bread, sticks')
    wire.swallow('deleteSession')
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await page.getByText('Deleting the machine first').waitFor()
    await until(() => wire.sent('deleteSession').length === 1)
    await quit(page)
    const [one, two] = await Promise.all([open('/?project=pr_docs'), open('/?project=pr_docs')])
    for (const each of [one, two]) await holds(each, 'Bake the bread, sticks')
    await one.waitForTimeout(1_500)
    for (const each of [one, two]) await holds(each, 'Bake the bread, sticks')
    is('deletes', wire.sent('deleteSession').length, 2)
  },
  async 'slow cloud start: two at once each go on by themselves, and a row goes back to its start'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    const first = await startCloud(page, 'Bake the bread, too slow')
    await say(page, 'And the rolls')
    await page.getByRole('list', { name: 'Queued messages' }).getByText('And the rolls').waitFor()
    await go(page, '/?project=pr_docs')
    await holds(page, '')
    const second = await startCloud(page, 'Mow the lawn')
    is('two sessions', first === second, false)
    await once(page, 'Mow the lawn')
    // The first one failed meanwhile, out of sight. Its row has all of it.
    await page.getByRole('navigation').getByText('Bake the bread, too slow').first().click()
    await page.getByRole('button', { name: 'Start again' }).waitFor({ timeout: 40_000 })
    is('first message', await shows(page, 'Bake the bread, too slow'), 1)
    is('message that waited', await shows(page, 'And the rolls'), 1)
    is('starts', wire.keys('createSession'), 2)
  },
  async 'slow cloud start on a plan: Start again names the same account'({ open }) {
    const page = await open('/?project=pr_docs')
    const starts = plansOf(page)
    // The server hears that this app gives the login. Which one is kept here.
    const kept = () => page.evaluate(() => Object.entries({ ...localStorage }).filter(([key]) => key.includes('/starting/')).map(([key, value]) => ({ key, account: /"login":"([^"]+)"/.exec(String(value))?.[1] })))
    await startCloud(page, 'Bake the bread, too slow')
    await page.getByRole('button', { name: 'Start again' }).waitFor({ timeout: 40_000 })
    const [old, ...more] = await kept()
    is('its account', [old?.account, more.length], ['c_pln_1', 0])
    await page.getByRole('button', { name: 'Start again' }).click()
    await until(() => starts.length === 2)
    const [first, second] = starts
    is('who pays', [first!.payer, first!.planAccount], ['plan', 'device'])
    const now = async () => (await kept()).filter(({ key }) => key !== old!.key)
    for (let left = 100; left > 0 && !(await now()).length; left--) await page.waitForTimeout(100)
    is('the same account', (await now()).map(({ account }) => account), ['c_pln_1'])
    is('the same start', { ...second, idempotencyKey: '' }, { ...first, idempotencyKey: '' })
    is('its key comes from the old session', String(second!.idempotencyKey).startsWith('again:'), true)
  },
  async 'slow cloud start on a plan: Stop before the server has answered deletes the session that it names'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    const starts = plansOf(page)
    let lost = false
    let stopped = () => {}
    const stop = new Promise<void>((go) => (stopped = go))
    // The server makes it, and its first answer never comes.
    await page.route(/\/v1\/sessions$/, async (route) => {
      if (route.request().method() !== 'POST' || lost) return route.fallback()
      lost = true
      await route.fetch()
      await stop
      await route.abort()
    })
    await box(page).fill('Bake the bread, sticks')
    await press(page, () => starts.length > 0)
    await begins(page).getByRole('button', { name: 'Stop' }).click()
    await holds(page, 'Bake the bread, sticks')
    stopped()
    await page.getByText('Start stopped').first().waitFor({ timeout: 40_000 })
    is('keys', new Set(starts.map(({ idempotencyKey }) => idempotencyKey)).size, 1)
    is('the same payer', new Set(starts.map(({ planAccount }) => planAccount)).size, 1)
    is('deletes', wire.sent('deleteSession').length, 1)
    await holds(page, 'Bake the bread, sticks')
  },
  async 'slow cloud start on a plan: Start again without the account deletes and starts nothing'({ wire, open }) {
    const page = await open('/?project=pr_docs')
    const starts = plansOf(page)
    await startCloud(page, 'Bake the bread, too slow')
    await page.getByRole('button', { name: 'Start again' }).waitFor({ timeout: 40_000 })
    // It was disconnected in another window. The other Claude account of the person is still there.
    await page.context().route(/\/v1\/plan-logins$/, async (route) => {
      const response = await route.fetch()
      const all = (await response.json()) as { logins: { id: string }[] }
      await route.fulfill({ response, json: { ...all, logins: all.logins.filter(({ id }) => id !== 'pln_1') } })
    })
    await page.getByRole('button', { name: 'Start again' }).click()
    await page.getByText(/no longer connected/).first().waitFor()
    is('starts', starts.length, 1)
    is('deletes', wire.sent('deleteSession').length, 0)
    is('first message', await shows(page, 'Bake the bread, too slow'), 1)
  },
} satisfies typeof tests)

Object.assign(tests, typedTests({ box, go }), editingTests({ go }), canvasTests({ go }), whiteboardTests({ go }), sheetTests({ go }))

const asked = process.argv.slice(2).join(' ')
const jobs = Object.entries(tests).filter(([name]) => name.includes(asked))
if (jobs.length === 0) throw new Error(`No test with "${asked}" in its name. There are:\n${Object.keys(tests).join('\n')}`)
const built = await buildPage({ names: asked.startsWith('typed') })
const fake = await startFake({ page: built.folder })
const browser = await openBrowser()
let failed = 0

async function run([name, test]: (typeof jobs)[number]) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, reducedMotion: 'reduce' })
  context.setDefaultTimeout(worldOf(name) === 'default' ? 40_000 : 15_000)
  // A tab has a world of its own by this. The windows of one test share theirs.
  const tab = Math.random().toString(36).slice(2, 8)
  await context.addInitScript((id) => window.origin !== 'null' && sessionStorage.setItem('nexus.tab', id), tab)
  const wire = new Wire()
  await wire.between(context)
  const open = async (path = '/', { early, script, given, late }: Opening = {}) => {
    const page = await context.newPage()
    if (late) await page.route(late, async (route) => (await new Promise((go) => setTimeout(go, 3_000)), route.continue().catch(() => {})))
    // tsx wraps functions in a helper that the page does not have.
    if (script) await page.addInitScript(`{ const __name = (it) => it; (${String(script)})(${JSON.stringify(given)}) }`)
    await page.goto(`${fake.origin}/?world=${worldOf(name)}#${path}`, { timeout: 60_000 })
    if (!early) await page.locator('html[data-ready]').waitFor({ timeout: 60_000 })
    // A session that ended has a line in place of its box.
    await box(page).or(page.getByText('This session ended.', { exact: false }).last()).first().waitFor()
    return page
  }
  const start = performance.now()
  try {
    await test({ wire, open })
    console.log(`✓ ${name} (${((performance.now() - start) / 1000).toFixed(1)} s)`)
  } catch (error) {
    failed++
    console.error(`✗ ${name}\n  ${String(error).split('\n').slice(0, 6).join('\n  ')}`)
    // What the windows showed then. The words too: a picture may not come in time on a busy machine.
    console.error(`  calls: ${wire.calls.map(({ call }) => call).slice(-12).join(', ')}`)
    console.error(`  starts: ${JSON.stringify(wire.sent('createSession').map(({ args }) => [args?.text, args?.attachments, args?.idempotencyKey]))}`)
    for (const [at, page] of context.pages().entries()) {
      console.error(`  window ${at}: ${await page.locator('main').innerText({ timeout: 10_000 }).then((text) => text.replace(/\s+/g, ' ').slice(-600), () => 'does not answer')}`)
      console.error(`  its box: ${JSON.stringify(await box(page).first().inputValue({ timeout: 5_000 }).catch(() => 'no box'))}`)
      await page.screenshot({ path: `out/faults/${name.replace(/\W+/g, '-')}.${at}.png`, timeout: 10_000 }).catch(() => {})
    }
  }
  await context.close()
}

// A few at a time: this may run next to other work.
// `TIMES=9 npm run faults …`: for one that fails now and then.
const queue = Array.from({ length: Number(process.env.TIMES ?? 1) }, () => jobs).flat()
const worker = async () => {
  for (let job = queue.shift(); job; job = queue.shift()) await run(job)
}
await Promise.all([worker(), worker(), worker()])
await Promise.all([browser.close(), fake.close(), built.remove()])
process.exit(failed ? 1 : 0)
