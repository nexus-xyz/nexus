import { showHidden } from '@shared/links'
import type { WebAsk, WebSay } from '@shared/contract'
import { log } from '../log'
import { tellOfAsk } from '../notify'
import { webUrl } from '../security'
import type { Browser, Tab } from './browser'
import { onPage } from './page'
import { jpegOf } from './picture'
import { purchaseOf, sameControl, secretOf, siteOf, yesSite, type Control } from './rules'

// The agent in the Browser. It starts with no permission. The person gives it one site, in one tab or in all
// of the session's (`yesSite` says what a site is), and takes it back at any time. Passwords, cards and IDs are theirs to type, and a purchase asks each time.

const DECLINED = 'The person declined browser access. Do not use desktop capture as a substitute.'
const UNANSWERED = 'Browser access was not answered within ten minutes. Ask again when the person returns.'
const TOOK_OVER = 'The person took over the browser.'
const MOVED = 'The page is on another site now. Use the browser again to ask the person for that one.'
const OVER = 'The request is over.'
const NO_TAB = "Use browser_open with the website's address first."
const ANSWER_IN = 10 * 60_000
const LOADS_IN = 8_000
/** The engine takes no larger answer. */
const LARGEST = 1_000_000

const DOING: Record<string, string> = {
  browser_open: 'Opening a page',
  browser_new_tab: 'Opening a tab',
  browser_read: 'Reading the page',
  browser_click: 'Clicking',
  browser_type: 'Typing',
  browser_screenshot: 'Taking a screenshot',
  browser_console: 'Reading the console',
  browser_back: 'Going back',
  browser_forward: 'Going forward',
  browser_reload: 'Reloading',
  browser_tabs: 'Looking at the tabs',
}

interface Args {
  url?: unknown
  tab?: unknown
  selector?: unknown
  text?: unknown
}
const text = (value: unknown, most: number, missing: string) => {
  if (typeof value !== 'string' || value.length > most) throw new Error(missing)
  return value
}
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

const STEPS: Record<string, number> = { browser_back: -1, browser_forward: 1 }
/** What the button says, for the card. The page writes it, so what hides in it is shown. */
const buttonOf = ({ text, label, title }: Control) => showHidden(text || label || title).replace(/\s+/g, ' ').replace(/^(.{80}).+$/u, '$1…')

export class Agent {
  /** Goes up when the person takes the Browser back: work from before then stops. */
  #epoch = 0
  #answer: ((say: WebSay | null) => void) | undefined
  #resume = new Set<() => void>()
  /** One call after the other: parallel ones would click on each other's pages. */
  #last: Promise<unknown> = Promise.resolve()
  #tab: Tab | null = null
  #quiet: NodeJS.Timeout | undefined

  constructor(
    private readonly browser: Browser,
    /** Shows the Browser beside the session. */
    private readonly show: () => void,
    private readonly stopSession: () => void,
  ) {}

  /** What a tool gives back. `over`: the agent does not wait any more. */
  async run(tool: string, args: Args, over: AbortSignal): Promise<unknown> {
    const turn = this.#last.then(() => this.#run(tool, args, over))
    this.#last = turn.catch(() => {})
    return turn
  }

  async #run(tool: string, args: Args, over: AbortSignal): Promise<unknown> {
    const epoch = this.#epoch
    const check = () => {
      if (over.aborted) throw new Error(OVER)
      if (epoch !== this.#epoch) throw new Error(TOOK_OVER)
    }
    const still = async () => {
      check()
      while (this.browser.agent.paused && !over.aborted)
        await new Promise<void>((resolve) => {
          this.#resume.add(resolve)
          over.addEventListener('abort', () => resolve(), { once: true })
        })
      check()
    }
    if (!Object.hasOwn(DOING, tool)) throw new Error('Unknown browser tool.')
    await still()
    const { browser } = this
    if (tool === 'browser_tabs') return this.#tabs()

    const url = args.url === undefined ? null : webUrl(args.url)
    const opens = tool === 'browser_open' || tool === 'browser_new_tab'
    if (opens && !url) throw new Error('The browser opens http and https addresses only.')
    let tab = args.tab === undefined ? this.#target() : (browser.find(args.tab) ?? null)
    if (args.tab !== undefined && !tab) throw new Error('There is no such tab. Use browser_tabs.')
    if (!opens && !tab) throw new Error(NO_TAB)

    // A page of the person is not taken away by an address the agent opens: that gets a tab of its own.
    const fresh = opens && (tool === 'browser_new_tab' || !tab || (args.tab === undefined && (tab.yes.size === 0 || !(browser.covers(tab) || !tab.url))))
    if (fresh) {
      // What it may do in the tab it has goes along. What it may do in the new one does not come back.
      const from = new Set(this.#tab && browser.tabs.includes(this.#tab) ? this.#tab.yes : [])
      await this.#need(url!, from, still, over, true)
      tab = browser.newTab(null)
      if (!tab) throw new Error('Twenty tabs are open. Close one, or use browser_open in a tab you have.')
      for (const site of from) tab.yes.add(site)
    } else if (opens) await this.#need(url!, tab!.yes, still, over)
    // A step back leaves the page: what counts is the site it goes to, once the agent has the tab.
    else if (STEPS[tool] && tab!.yes.size > 0) {
      const { navigationHistory } = tab!.contents
      const to = navigationHistory.getEntryAtIndex(navigationHistory.getActiveIndex() + STEPS[tool])
      if (to) await this.#need(to.url, tab!.yes, still, over)
    } else await this.#site(tab!, still, over)
    if (!tab || tab.contents.isDestroyed()) throw new Error('The tab closed.')
    this.#tab = tab
    if (browser.active !== tab) browser.select(tab)
    this.show()
    // A page that sleeps loads first: the agent reads what is there.
    if (browser.wake(tab)) await this.#loaded(tab)

    clearTimeout(this.#quiet)
    this.browser.agent.doing = DOING[tool]!
    // A page that nobody sees draws nothing, and then has no picture to give.
    tab.contents.setBackgroundThrottling(false)
    browser.changed()
    try {
      const answer = await this.#act(tool, tab, args, url, still, over)
      check()
      const all = { ...(typeof answer === 'object' ? answer : { result: answer }), tab: tab.id }
      if (JSON.stringify(all).length > LARGEST) throw new Error('The answer is too large.')
      return all
    } finally {
      if (!tab.contents.isDestroyed()) tab.contents.setBackgroundThrottling(true)
      // The next call follows in a moment: what it does stays readable until then.
      this.#quiet = setTimeout(() => {
        browser.agent.doing = null
        browser.changed()
      }, 2_500)
    }
  }

  /** Asks for the site of `url`, unless `yes` or the whole session has it. */
  async #need(url: string, yes: Set<string>, still: () => Promise<void>, over: AbortSignal, fresh = false) {
    const site = yesSite(url)
    if (!site) throw new Error(NO_TAB)
    if (this.browser.yes.has(site) || yes.has(site)) return void yes.add(site)
    const say = await this.#ask({ kind: 'control', site, price: null, fresh }, over)
    await still()
    if (say === 'allow-session') this.browser.yes.add(site)
    yes.add(site)
  }
  /** Asks until the agent has a yes for the page that the tab shows: it can go to another site while the person thinks. */
  async #site(tab: Tab, still: () => Promise<void>, over: AbortSignal) {
    do {
      await this.#need(tab.url, tab.yes, still, over)
      if (tab.contents.isDestroyed()) throw new Error('The tab closed.')
    } while (!this.browser.covers(tab))
  }
  /** Runs in the page, if that is still one the agent has a yes for. */
  #page(tab: Tab, ...call: Parameters<typeof onPage> extends [Tab, ...infer Rest] ? Rest : never) {
    if (!this.browser.covers(tab)) throw new Error(MOVED)
    return onPage(tab, ...call)
  }

  #target(): Tab | null {
    const { tabs, active } = this.browser
    if (this.#tab && tabs.includes(this.#tab) && this.#tab.yes.size > 0) return this.#tab
    return active
  }

  /** The addresses of tabs the agent may not use stay the person's. */
  #tabs() {
    const { tabs, active } = this.browser
    return {
      active: active?.id ?? null,
      tabs: tabs.map((tab) => {
        const allowed = this.browser.covers(tab)
        return { tab: tab.id, ...(allowed && { url: tab.url, title: tab.asleep?.title ?? tab.contents.getTitle() }), active: tab === active, loading: tab.contents.isLoadingMainFrame(), agentAllowed: allowed }
      }),
    }
  }

  async #act(tool: string, tab: Tab, args: Args, url: string | null, still: () => Promise<void>, over: AbortSignal): Promise<unknown> {
    const { contents } = tab
    if (url && (tool === 'browser_open' || tool === 'browser_new_tab')) {
      this.browser.go(tab, url)
      await this.#loaded(tab)
      await this.#site(tab, still, over)
      return { url: tab.url, title: contents.getTitle() }
    }
    if (tool === 'browser_back' || tool === 'browser_forward' || tool === 'browser_reload') {
      const { navigationHistory } = contents
      if (tool === 'browser_back' && !navigationHistory.canGoBack()) throw new Error('There is no page to go back to.')
      if (tool === 'browser_forward' && !navigationHistory.canGoForward()) throw new Error('There is no page to go forward to.')
      this.browser.move(tab, tool === 'browser_back' ? 'back' : tool === 'browser_forward' ? 'forward' : 'reload')
      await this.#loaded(tab)
      await this.#site(tab, still, over)
      return { url: tab.url, title: contents.getTitle() }
    }
    if (tool === 'browser_console') {
      if (!this.browser.covers(tab)) throw new Error(MOVED)
      return { logs: tab.logs }
    }
    await this.#loaded(tab)
    await still()
    // It was still loading, and a redirect took it elsewhere.
    await this.#site(tab, still, over)
    if (tool === 'browser_screenshot') return this.#screenshot(tab)
    if (tool === 'browser_read') return { ...withoutSecrets(await this.#page(tab, 'read')) }

    const at = text(args.selector, 2_000, 'A selector is required.')
    if (tool === 'browser_type') {
      const words = text(args.text, 16_000, 'Text is required.')
      const field = await this.#page(tab, 'describe', at)
      const secret = secretOf(field)
      if (secret) {
        this.browser.agent.handOver = secret
        this.browser.changed()
        this.show()
        tellOfAsk(this.browser.session, `Type ${secret} on ${siteOf(tab.url)}. The agent cannot.`)
        throw new Error(`This field asks for ${secret}. Only the person can type it, and they were told. Wait for them, then read the page again.`)
      }
      await still()
      return { result: await this.#page(tab, 'type', at, words, JSON.stringify(field)) }
    }

    let control = await this.#page(tab, 'control', at)
    const purchase = purchaseOf(control)
    if (purchase) {
      const say = await this.#ask({ kind: 'purchase', site: siteOf(tab.url), price: purchase.price, ...(!purchase.sure && { button: buttonOf(control as Control) }) }, over)
      if (say !== 'buy') throw new Error('The person did not allow this purchase.')
      const now = await this.#page(tab, 'control', at)
      if (!sameControl(control, now)) throw new Error('The page changed after the person said yes, so nothing was bought. Read it again.')
      control = now
    }
    await still()
    const { text: said, label, title, outer, page } = control as Control
    const result = await this.#page(tab, 'click', at, JSON.stringify([said, label, title, outer, page.url]))
    // A click often opens the next page. The next read should see that one.
    await wait(150)
    await this.#loaded(tab)
    // Where it went is another site's business until the person says yes to that one.
    return this.browser.covers(tab) ? { result, url: tab.url } : { result, note: MOVED }
  }

  async #screenshot(tab: Tab) {
    if (!this.browser.covers(tab)) throw new Error(MOVED)
    const picture = await this.browser.picture(tab)
    if (!this.browser.covers(tab)) throw new Error(MOVED)
    if (picture.isEmpty()) throw new Error('The page has no picture yet. Try again.')
    return { mediaType: 'image/jpeg', data: await jpegOf(picture, LARGEST - 1_000), name: 'browser.jpg' }
  }

  /** A page that goes on loading for longer is used as it is. */
  async #loaded(tab: Tab) {
    const until = Date.now() + LOADS_IN
    while (!tab.contents.isDestroyed() && tab.contents.isLoadingMainFrame() && Date.now() < until) await wait(50)
    if (tab.contents.isDestroyed()) throw new Error('The tab closed.')
    if (tab.error) throw new Error(tab.error)
  }

  async #ask(ask: Omit<WebAsk, 'id'>, over: AbortSignal): Promise<WebSay> {
    const { agent, session } = this.browser
    agent.ask = { id: crypto.randomUUID(), ...ask }
    this.browser.changed()
    if (ask.kind === 'purchase') this.show()
    tellOfAsk(session, ask.kind === 'control' ? `The agent wants to use the browser on ${ask.site}.` : ask.button !== undefined ? `The agent wants to click a button on ${ask.site}. It may buy something.` : `The agent wants to buy something on ${ask.site}${ask.price ? ` for ${ask.price}` : ''}.`)
    let timer: NodeJS.Timeout | undefined
    let stop = () => {}
    const say = await new Promise<WebSay | null | 'late' | 'over'>((resolve) => {
      this.#answer = resolve
      timer = setTimeout(() => resolve('late'), ANSWER_IN)
      stop = () => resolve('over')
      over.addEventListener('abort', stop)
    })
    clearTimeout(timer)
    over.removeEventListener('abort', stop)
    this.#answer = undefined
    agent.ask = null
    this.browser.changed()
    if (say === 'late') throw new Error(UNANSWERED)
    if (say === 'over') throw new Error(OVER)
    if (say === null) throw new Error(TOOK_OVER)
    if (say === 'deny') throw new Error(ask.kind === 'control' ? DECLINED : 'The person did not allow this purchase.')
    return say
  }

  /** The person speaks. An answer counts only for the question it saw. */
  say(say: WebSay, ask?: string) {
    const { agent } = this.browser
    if (say === 'allow-tab' || say === 'allow-session' || say === 'buy' || say === 'deny') {
      if (!agent.ask || agent.ask.id !== ask || (say === 'buy') !== (agent.ask.kind === 'purchase' && say !== 'deny')) return
      return this.#answer?.(say)
    }
    if (say === 'pause') agent.paused = true
    else if (say === 'resume') {
      agent.paused = false
      agent.handOver = null
    } else {
      this.revoke()
      if (say === 'stop') {
        log('info', 'the person stopped the agent from the Browser')
        this.stopSession()
      }
    }
    if (!agent.paused) this.#go()
    this.browser.changed()
  }
  #go() {
    for (const resolve of this.#resume) resolve()
    this.#resume.clear()
  }
  /** The agent has nothing any more, and asks again next time. */
  revoke() {
    this.#epoch++
    this.browser.yes.clear()
    this.browser.agent = { allowed: false, paused: false, doing: null, ask: null, handOver: null }
    for (const tab of this.browser.tabs) {
      tab.yes.clear()
      if (!tab.contents.isDestroyed() && tab.contents.isLoadingMainFrame()) tab.contents.stop()
    }
    this.#answer?.(null)
    this.#go()
  }
  /** Whether a call runs, or ran a moment ago. */
  get busy() {
    const { doing, ask, paused } = this.browser.agent
    return doing !== null || ask !== null || paused
  }
}

/** The page's own words about itself, without what is in a password, card or ID field. */
export function withoutSecrets(page: unknown): Record<string, unknown> {
  if (typeof page !== 'object' || page === null || !Array.isArray((page as { elements?: unknown }).elements)) throw new Error('The website gave an answer that cannot be read.')
  const { elements, ...rest } = page as { elements: Record<string, unknown>[] }
  return {
    ...rest,
    elements: elements.map(({ field, ...element }) => {
      const secret = field === undefined ? null : secretOf(field)
      return secret ? { ...element, value: '', secret } : element
    }),
  }
}
