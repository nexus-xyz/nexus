// The app's pages at the website's addresses. The website is at one origin with this page, so a session here has the
// address it always had there (`/acme/sessions/cs_1`), and each old link still opens (docs/WEB.md, "Addresses").
//
// Inside the app a view keeps its own short address (`/session/cs_1`, models/navigation). These two functions go
// between the two. Paths here are those below the organization's name: `''` is its home.

/** A page that this app draws, as the website lists it for the page (`owns` in the boot data). Segments between `/`; `:name` fits one segment, but none in `not`. */
export interface Owned {
  pattern: string
  not?: readonly string[]
}

/** The website's pages that are a view of the app, one for one. The first that fits is the address the app shows. */
const PAGES: readonly (readonly [site: string, app: string])[] = [
  ['', '/'],
  ['/sessions/:session', '/session/:session'],
  ['/sessions/:session/pull/:number', '/session/:session/pull/:number'],
  ['/projects/:project', '/project/:project'],
  ['/bots/:bot', '/bot/:bot'],
  ['/nexus', '/nexus'],
  ['/notifications', '/inbox'],
  ['/library', '/library'],
  ['/board', '/channels'],
  ['/board/:channel', '/channel/:channel'],
  ['/meetings', '/meetings'],
  ['/meetings/:meeting', '/meeting/:meeting'],
]

/** Addresses of before, and pages of the website that are part of another view here. They open that view, and the address then says its own. */
const OLD: readonly (readonly [site: string, app: string])[] = [
  ['/sessions', '/'],
  ['/sessions/cloud', '/'],
  ['/sessions/cloud/:session', '/session/:session'],
  ['/inbox', '/inbox'],
  ['/artifacts', '/library'],
  ['/pages', '/library?tab=yours'],
  ['/artifacts/external', '/settings?section=external-shares'],
  ['/artifacts/:id', '/library?open=:id'],
  // `?v=` stays: an old version opens too.
  ['/pages/:id', '/library?open=page%3A:id'],
  ['/settings', '/settings?section=appearance'],
  ['/settings/teams/:team', '/settings?section=teams&row=team%3A:team'],
  ['/settings/data', '/settings?section=data'],
  ['/members', '/settings?section=members'],
  ['/repositories', '/settings?section=repositories'],
  // Where Stripe sends a person back.
  ['/billing', '/settings?section=billing'],
  ['/repositories/review', '/settings?section=repositories'],
  ['/usage/breakdown', '/settings?section=usage'],
  ['/usage/adoption', '/settings?section=usage'],
  ['/usage/limits', '/settings?section=usage-limits'],
  ['/spend', '/settings?section=usage&by=product'],
  ['/spend/calls/:call', '/settings?section=usage-calls&call=:call'],
  ['/products/:product', '/settings?section=usage&by=product'],
  ['/analytics', '/settings?section=usage'],
  ['/meetings/notes', '/meetings?tab=notes'],
  ['/meetings/series', '/meetings?tab=recurring'],
]

/** A page of Settings: where the website has it, when that is not `/settings/<section>`. */
const SETTINGS: Record<string, string> = {
  appearance: '/settings/preferences',
  notifications: '/settings/preferences#notifications',
  shortcuts: '/settings/preferences#shortcuts',
  agents: '/settings/subscriptions',
  assistant: '/settings/assistant',
  memory: '/settings/assistant/memory',
  personality: '/settings/assistant#personality',
  connections: '/settings/connectors',
  overview: '/overview',
  usage: '/usage',
  'usage-calls': '/usage/calls',
  'usage-agents': '/usage/coding-agents',
  'usage-cloud': '/usage/cloud',
  'usage-artifacts': '/usage/artifacts',
  'usage-limits': '/settings/budgets',
  referrals: '/referrals',
  skills: '/skills',
  bots: '/bots',
  models: '/models',
  'model-providers': '/models/providers',
  apps: '/apps',
}
/** One team, as Settings names it: `row=team:<slug>`. The website has a page for each. */
const TEAM = /^team:(.+)$/

/** The parts of Nexus's settings, as the website names them: `/settings/assistant/<part>`, and `/agent?view=<part>` before that. */
const AGENT: Record<string, string> = {
  memory: '/settings?section=memory',
  approvals: '/settings?section=assistant&row=approvals',
  watches: '/settings?section=assistant',
  vault: '/settings?section=assistant&row=vault',
  privacy: '/settings?section=assistant&row=privacy',
  meetings: '/settings?section=assistant&row=meetings',
}

/** The Inbox's filters that the website has under another name. */
const TABS: Record<string, string> = { requests: 'needs', agents: 'agents', system: 'system' }
/** `#m-<id>`: one message of a session. */
const MESSAGE = /^m-([\w-]+)$/

const parts = (path: string) => path.split('/').filter(Boolean)

/** The segments that `pattern` names, or undefined when `path` is another page. */
function fit(pattern: string, path: string): Record<string, string> | undefined {
  const [want, have] = [parts(pattern), parts(path)]
  if (want.length !== have.length) return undefined
  const named: Record<string, string> = {}
  const fits = want.every((word, at) => (word.startsWith(':') ? ((named[word.slice(1)] = have[at]!), true) : word === have[at]!.toLowerCase()))
  return fits ? named : undefined
}
const fill = (pattern: string, named: Record<string, string>) => pattern.replace(/:(\w+)/g, (_, name: string) => named[name]!)
/** `query` after `address`, which may have one. What the address says itself wins. */
function join(address: string, query: URLSearchParams): string {
  const [path = '', own = ''] = address.split('?')
  const all = new URLSearchParams(query)
  for (const [name, value] of new URLSearchParams(own)) all.set(name, value)
  return all.size ? `${path}?${all}` : path
}

/** The website's address of a view of the app, below the organization. Undefined: the view has none there. */
export function toSite(address: string): string | undefined {
  const [path = '', search = ''] = address.split('?')
  const query = new URLSearchParams(search)
  if (path === '/settings') {
    const section = query.get('section') ?? 'appearance'
    const row = query.get('row')
    query.delete('section')
    query.delete('row')
    const team = section === 'teams' && TEAM.exec(row ?? '')?.[1]
    if (team) return join(`/settings/teams/${encodeURIComponent(team)}`, query)
    const [page = '', anchor] = (SETTINGS[section] ?? `/settings/${encodeURIComponent(section)}`).split('#')
    const hash = row ?? anchor
    return join(page, query) + (hash ? `#${encodeURIComponent(hash)}` : '')
  }
  for (const [site, app] of PAGES) {
    const named = fit(app, path)
    if (!named) continue
    const message = app === '/session/:session' && query.get('message')
    if (message) query.delete('message')
    const tab = app === '/inbox' && Object.keys(TABS).find((one) => TABS[one] === query.get('view'))
    if (tab) {
      query.delete('view')
      query.set('tab', tab)
    }
    return join(fill(site, named), query) + (message ? `#m-${message}` : '')
  }
  return undefined
}

/** The view of the app at an address of the website, below the organization. Undefined: the app has no such view. */
export function fromSite(path: string, search = '', hash = ''): string | undefined {
  const query = new URLSearchParams(search)
  const page = `/${parts(path).join('/')}`
  let anchor = hash.replace(/^#/, '')
  try {
    anchor = decodeURIComponent(anchor)
  } catch {
    // Kept as it is written.
  }
  if (page === '/agent') {
    const talk = query.get('c')
    return talk && /^[\w.-]{1,64}$/.test(talk) ? `/session/${talk}` : (AGENT[query.get('view') ?? ''] ?? '/nexus')
  }
  const about = fit('/settings/assistant/:part', page)?.part
  if (about && about !== 'memory' && AGENT[about]) return AGENT[about]
  // One page had three views, each with its own filters: they are pages here, and know those filters.
  if (page === '/observe') {
    const view = query.get('view')
    if (view !== 'sessions') query.delete('view')
    return join(`/settings?section=${view === 'spend' || view === 'sessions' ? 'usage-calls' : 'usage'}`, query)
  }
  if (page === '/board' && query.get('channel')) {
    const channel = query.get('channel')!
    query.delete('channel')
    return join(`/channel/${encodeURIComponent(channel)}`, query)
  }
  // One app, as emails and older notices name it.
  if (page === '/apps' && query.get('app')) {
    anchor = query.get('app')!
    query.delete('app')
  }
  // One repository's review settings.
  if (page === '/repositories/review' && query.get('repo')) {
    anchor = query.get('repo')!
    query.delete('repo')
  }
  for (const [site, app] of [...OLD, ...PAGES]) {
    const named = fit(site, page)
    if (!named) continue
    const message = app === '/session/:session' && MESSAGE.exec(anchor)?.[1]
    if (message) query.set('message', message)
    const tab = app === '/inbox' && query.get('tab')
    if (tab) {
      query.delete('tab')
      if (TABS[tab]) query.set('view', TABS[tab])
    }
    if (anchor && app.startsWith('/settings?') && !app.includes('&row=')) query.set('row', anchor)
    return join(fill(app, named), query)
  }
  // A page with an anchor of its own first: `/settings/preferences#shortcuts` is Shortcuts, `#theme` a row of the first.
  const named = Object.entries(SETTINGS).find(([, at]) => at === `${page}#${anchor}`)
  const settings = (section: string, row?: string) => {
    query.set('section', section)
    if (row) query.set('row', row)
    return `/settings?${query}`
  }
  if (named) return settings(named[0])
  // The website's tab of requests: here they are on the page of who may use each connector.
  if (page === '/settings/connectors' && query.get('view') === 'requests') {
    query.delete('view')
    return settings('connector-rules')
  }
  const section = Object.entries(SETTINGS).find(([, at]) => at === page)?.[0] ?? fit('/settings/:section', page)?.section
  if (!section) return undefined
  try {
    return settings(decodeURIComponent(section), anchor)
  } catch {
    return undefined
  }
}

/** Whether the website leaves `path` (below the organization, with or without query and hash) to the app. */
export function owned(path: string, owns: readonly Owned[]): boolean {
  const [page = ''] = path.split(/[?#]/)
  return owns.some(({ pattern, not = [] }) => {
    const named = fit(pattern, page)
    return !!named && !Object.values(named).some((value) => not.includes(value.toLowerCase()))
  })
}
