import type { WebSay } from '@shared/contract'
import { log } from '../log'
import { tellOfAsk } from '../notify'
import { webUrl } from '../security'
import type { Browser, Tab } from './browser'
import { onPage } from './page'
import { jpegOf } from './picture'
import { allows, CHANGED, hostOf, looksLikePurchase, needsPurchase, needsSite, REPLY_FIELD, secretOf, siteOf, UNCHECKED, UNSAID, wordOf, type Word } from './rules'

// The agent in the Browser. Nexus's gate in the engine decides which sites it may use, and each purchase, as the
// session's mode says, and asks the person as an approval of the session that any app answers
// (nexus-workbench/src/browser_routing/gate.rs). Each call brings the gate's word (`Word`). The Browser keeps it: it
// answers `needsSite` instead of reading or driving a page whose host has no yes, also when a page moved there. Passwords,
// cards and IDs are the person's to type.

const TOOK_OVER = 'The person took over the browser. Wait until they give it back, then read the page again.'
const MOVED = 'The page went to another site while the agent worked. Call again: Nexus asks the person for that site first.'
const OVER = 'The request is over.'
const NO_TAB = "Use browser_open with the website's address first."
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
interface Control {
  text: string
  label: string
  title: string
  outer: string
  page: { url: string }
}
const text = (value: unknown, most: number, missing: string) => {
  if (typeof value !== 'string' || value.length > most) throw new Error(missing)
  return value
}
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))
/** An answer that asks Nexus's gate for a yes, instead of a result. */
const asksGate = (answer: unknown) => typeof answer === 'object' && answer !== null && REPLY_FIELD in answer

const STEPS: Record<string, number> = { browser_back: -1, browser_forward: 1 }

export class Agent {
  /** Goes up when the person takes the Browser back: work from before then stops. */
  #epoch = 0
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
      while (this.browser.agent.paused && !over.aborted && epoch === this.#epoch)
        await new Promise<void>((resolve) => {
          this.#resume.add(resolve)
          over.addEventListener('abort', () => resolve(), { once: true })
        })
      check()
    }
    if (!Object.hasOwn(DOING, tool)) throw new Error('Unknown browser tool.')
    const word = wordOf(args)
    if (!word) throw new Error(UNCHECKED)
    await still()
    const { browser } = this
    if (tool === 'browser_tabs') return this.#tabs(word)

    const url = args.url === undefined ? null : webUrl(args.url)
    const opens = tool === 'browser_open' || tool === 'browser_new_tab'
    if (opens && !url) throw new Error('The browser opens http and https addresses only.')
    let tab = args.tab === undefined ? this.#target() : this.#find(args.tab)
    if (args.tab !== undefined && !tab) throw new Error('There is no such tab. Use browser_tabs.')
    if (!opens && !tab) throw new Error(NO_TAB)

    if (opens) {
      if (!allows(word, url!)) return needsSite(url!)
      // A page of the person is not taken away by an address the agent opens: that gets a tab of its own.
      if (tool === 'browser_new_tab' || !tab || (args.tab === undefined && !tab.used)) {
        tab = browser.newTab(null)
        if (!tab) throw new Error('Twenty tabs are open. Close one, or use browser_open in a tab you have.')
      }
    } else {
      // A step back or forward leaves the page: what counts is the page it goes to.
      const { navigationHistory } = tab!.contents
      const to = STEPS[tool] ? navigationHistory.getEntryAtIndex(navigationHistory.getActiveIndex() + STEPS[tool])?.url : undefined
      const at = to ?? tab!.url
      if (!allows(word, at)) return needsSite(at)
    }
    if (!tab || tab.contents.isDestroyed()) throw new Error('The tab closed.')
    tab.used = true
    this.#tab = tab
    if (browser.active !== tab) browser.select(tab)
    this.show()
    // A page that sleeps loads first: the agent reads what is there.
    if (browser.wake(tab)) await this.#loaded(tab)
    // While it loaded, a redirect may have taken it elsewhere.
    if (!opens && !allows(word, tab.url)) return needsSite(tab.url)

    clearTimeout(this.#quiet)
    this.browser.agent.doing = DOING[tool]!
    // A page that nobody sees draws nothing, and then has no picture to give.
    tab.contents.setBackgroundThrottling(false)
    browser.changed()
    try {
      const answer = await this.#act(tool, tab, args, url, word, still)
      check()
      if (asksGate(answer)) return answer
      // Where the page went is another site's business until the person says yes to that one.
      if (!allows(word, tab.url)) return needsSite(tab.url, { tab: tab.id })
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

  /** Runs in the page, if that is still on a host the gate allows. */
  #page(tab: Tab, word: Word, ...call: Parameters<typeof onPage> extends [Tab, ...infer Rest] ? Rest : never) {
    if (!allows(word, tab.url)) throw new Error(MOVED)
    return onPage(tab, ...call)
  }

  #target(): Tab | null {
    const { tabs, active } = this.browser
    if (this.#tab && tabs.includes(this.#tab) && this.#tab.used && !this.#tab.person) return this.#tab
    return active?.person ? null : active
  }
  /** A tab of the person alone (`Tab.person`) is not there for the agent. */
  #find(id: unknown): Tab | null {
    const tab = this.browser.find(id)
    return tab && !tab.person ? tab : null
  }

  /** A tab on a host without a yes shows its host alone: its page stays the person's. A tab of the person alone is not listed. */
  #tabs(word: Word) {
    const { tabs, active } = this.browser
    return {
      active: active && !active.person ? active.id : null,
      tabs: tabs.filter((tab) => !tab.person).map((tab) => {
        const allowed = allows(word, tab.url)
        return { tab: tab.id, url: allowed ? tab.url : (hostOf(tab.url) ?? ''), ...(allowed && { title: tab.asleep?.title ?? tab.contents.getTitle() }), active: tab === active, loading: tab.contents.isLoadingMainFrame(), agentAllowed: allowed }
      }),
    }
  }

  async #act(tool: string, tab: Tab, args: Args, url: string | null, word: Word, still: () => Promise<void>): Promise<unknown> {
    const { contents } = tab
    if (url && (tool === 'browser_open' || tool === 'browser_new_tab')) {
      this.browser.go(tab, url)
      await this.#loaded(tab)
      return { url: tab.url, title: contents.getTitle() }
    }
    if (tool === 'browser_back' || tool === 'browser_forward' || tool === 'browser_reload') {
      const { navigationHistory } = contents
      if (tool === 'browser_back' && !navigationHistory.canGoBack()) throw new Error('There is no page to go back to.')
      if (tool === 'browser_forward' && !navigationHistory.canGoForward()) throw new Error('There is no page to go forward to.')
      this.browser.move(tab, tool === 'browser_back' ? 'back' : tool === 'browser_forward' ? 'forward' : 'reload')
      await this.#loaded(tab)
      return { url: tab.url, title: contents.getTitle() }
    }
    if (tool === 'browser_console') {
      if (!allows(word, tab.url)) throw new Error(MOVED)
      return { logs: tab.logs }
    }
    await this.#loaded(tab)
    await still()
    if (tool === 'browser_screenshot') return this.#screenshot(tab, word)
    if (tool === 'browser_read') return { ...withoutSecrets(await this.#page(tab, word, 'read')) }

    const at = text(args.selector, 2_000, 'A selector is required.')
    if (tool === 'browser_type') {
      const words = text(args.text, 16_000, 'Text is required.')
      const field = await this.#page(tab, word, 'describe', at)
      const secret = secretOf(field)
      if (secret) {
        this.browser.agent.handOver = secret
        this.browser.changed()
        this.show()
        tellOfAsk(this.browser.session, `Type ${secret} on ${siteOf(tab.url)}. The agent cannot.`)
        throw new Error(`This field asks for ${secret}. Only the person can type it, and they were told. Wait for them, then read the page again.`)
      }
      const asked = purchaseCheck(word, tab.url, JSON.stringify([field, tab.url]))
      if (asked) return asked
      await still()
      return { result: await this.#page(tab, word, 'type', at, words, JSON.stringify(field)) }
    }

    const control = (await this.#page(tab, word, 'control', at)) as Control
    const { text: said, label, title, outer, page } = control
    if (word.purchase === 'unsaid' && looksLikePurchase([said, label, title].join(' '))) throw new Error(UNSAID)
    // The control as the person says yes to it. The page presses no other in its place (website.js, `click`).
    const print = JSON.stringify([said, label, title, outer, page.url])
    const asked = purchaseCheck(word, tab.url, print)
    if (asked) return asked
    await still()
    const result = await this.#page(tab, word, 'click', at, print)
    // A click often opens the next page. The next read should see that one.
    await wait(150)
    await this.#loaded(tab)
    return { result, url: tab.url }
  }

  async #screenshot(tab: Tab, word: Word) {
    if (!allows(word, tab.url)) throw new Error(MOVED)
    const picture = await this.browser.picture(tab)
    if (!allows(word, tab.url)) throw new Error(MOVED)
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

  /** The person speaks. Pause and Take over keep what Nexus allowed: they only stop the agent until Resume. */
  say(say: WebSay) {
    const { agent } = this.browser
    if (say === 'pause') agent.paused = true
    else if (say === 'resume') {
      agent.paused = false
      agent.handOver = null
    } else if (say === 'take-over') {
      // What runs now stops, and the next call waits for the person.
      this.#epoch++
      agent.paused = true
      this.#go()
    } else if (say === 'stop') {
      this.revoke()
      log('info', 'the person stopped the agent from the Browser')
      this.stopSession()
    }
    if (!agent.paused) this.#go()
    this.browser.changed()
  }
  #go() {
    for (const resolve of this.#resume) resolve()
    this.#resume.clear()
  }
  /** The session stopped or ended: what runs stops, and the agent's tabs are the person's again. */
  revoke() {
    this.#epoch++
    this.browser.agent = { allowed: false, paused: false, doing: null, handOver: null }
    // A sign-in of the person goes on.
    for (const tab of this.browser.tabs.filter(({ person }) => !person)) {
      tab.used = false
      if (!tab.contents.isDestroyed() && tab.contents.isLoadingMainFrame()) tab.contents.stop()
    }
    this.#go()
  }
}

/** What the gate's purchase word asks of an action on the control `print` on the page at `url`: an answer instead of the action, or null to go on. */
function purchaseCheck(word: Word, url: string, print: string) {
  if (word.purchase === 'check') return needsPurchase(url, print)
  if (typeof word.purchase === 'object' && word.purchase !== null && word.purchase.confirmed !== print) throw new Error(CHANGED)
  return null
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
