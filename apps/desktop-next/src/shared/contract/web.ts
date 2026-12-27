// The Browser: real web pages beside a session, for the person and for its agent. Main owns the pages (src/main/web).
// A window only says where to show them, and draws everything around them.

export interface WebTab {
  id: string
  /** Empty: a new tab. */
  url: string
  title: string
  /** Its picture, as a `data:` address. */
  icon: string | null
  loading: boolean
  /** Why the page did not load, for the person. */
  error: string | null
  back: boolean
  forward: boolean
  /** The agent may use this tab. */
  agent: boolean
}

/** What the agent waits for the person to say. */
export interface WebAsk {
  id: string
  kind: 'control' | 'purchase'
  /** The site it is about. A yes to `control` is for this one only. */
  site: string
  /** `control`: it opens the site in a new tab, not in the one that is there. */
  fresh?: boolean
  /** `purchase`: the button's words, when it does not say that it buys but the page has a price or a payment field. */
  button?: string
  /** Of a purchase, as the page shows it. */
  price: string | null
}
export interface WebAgent {
  /** It has the person's yes for at least one site. */
  allowed: boolean
  paused: boolean
  /** What it does now, such as `Clicking`. */
  doing: string | null
  ask: WebAsk | null
  /** A field that only the person may fill: a password, a card or an ID. */
  handOver: string | null
}

export interface WebState {
  session: string
  tabs: WebTab[]
  active: string | null
  /** Closed tabs that can come back. */
  closed: number
  /** Where the pages show: in the window that asks, in another one, or in one of their own. Null: nowhere. */
  holder: 'here' | 'elsewhere' | 'detached' | null
  agent: WebAgent
}
export interface Rect {
  x: number
  y: number
  width: number
  height: number
}
export interface WebServer {
  url: string
  title: string | null
}

/** A line of the page's console. */
export interface WebLog {
  level: string
  text: string
  line: number
  source: string
}
/** An element of the page that the person pointed at. All of it is the website's word. */
export interface WebPicked {
  url: string
  selector: string
  text: string
  html: string
}

export type WebAction = 'back' | 'forward' | 'reload' | 'stop' | 'reopen'
/** `allow-tab`, `allow-session`, `buy` and `deny` answer `ask`. */
export type WebSay = 'allow-tab' | 'allow-session' | 'buy' | 'deny' | 'pause' | 'resume' | 'take-over' | 'stop' | 'show'

export interface WebApi {
  /** Pushes `app.web.changed` for this session to the window from now on. */
  'app.web.watch': { params: { session: string; on: boolean }; result: WebState | null }
  /**
   * Shows the session's page over `rect` of this window, in CSS pixels. Null takes it away. While the size changes
   * from `view`, the page keeps its distance to the right and the bottom, and to the left when it `fills` the window:
   * it follows without waiting for this window.
   */
  'app.web.place': { params: { session: string; rect: Rect | null; view?: { width: number; height: number }; fills?: boolean }; result: void }
  /** A picture of the page as it is, to show while something of the app lies over it. */
  'app.web.still': { params: { session: string }; result: string | null }
  /** The pages come to this window from wherever they are, or get a window of their own. */
  'app.web.hold': { params: { session: string; where: 'here' | 'detached' }; result: void }
  /** Opens an address, or searches for the words. False: the Browser does not open it. */
  'app.web.open': { params: { session: string; address: string; newTab?: boolean }; result: boolean }
  'app.web.act': { params: { session: string; act: WebAction }; result: void }
  'app.web.select': { params: { session: string; tab: string }; result: void }
  'app.web.close': { params: { session: string; tab: string }; result: void }
  'app.web.newTab': { params: { session: string }; result: void }
  /** A JPEG of the page, base64. */
  'app.web.screenshot': { params: { session: string }; result: string | null }
  /** What the page wrote to its console since it loaded, the newest last. */
  'app.web.console': { params: { session: string }; result: WebLog[] }
  /** Lets the person point at an element of the page; `on: false` gives up. Null: nothing was picked. */
  'app.web.pick': { params: { session: string; on: boolean }; result: WebPicked | null }
  /** Of these addresses, the servers on this computer that answer. */
  'app.web.servers': { params: { urls: string[] }; result: WebServer[] }
  /** Signs out of every website, and forgets what they saved. */
  'app.web.clear': { params: void; result: void }
  /** This window's shortcuts, as `Mod+Shift+K`: they work while a website has the keyboard. */
  'app.web.keys': { params: { keys: string[] }; result: void }
  'app.web.say': { params: { session: string; say: WebSay; ask?: string }; result: void }
}
export interface WebEvents {
  'app.web.changed': WebState
  /** Something for the person, such as a refused download. */
  'app.web.notice': { session: string; text: string }
  /** The agent starts to use the Browser (`agent`), the person brings it back from its window (`show`), or a key in a page asks for something around it. */
  'app.web.wants': { session: string; what: 'agent' | 'show' | 'address' }
  /** To the small window over other apps only. */
  'app.web.pill': PillState
}
/** What the small window over other apps shows. */
export interface PillState {
  session: string
  title: string
  site: string
  agent: WebAgent
}
