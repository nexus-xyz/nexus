import { readJson, writeJson } from '../persist'
import type { Api, AuthState, CloudOff, DesktopData, EventName, Events, Method, PlansView } from '@shared/contract'
import { withDefaultInterface } from '@shared/defaultInterface'
import { Gateway, GatewayError } from '@shared/gateway'
import { type Socket, type Transport, webSocketTransport } from '@shared/nexus-kit/protocol/client'
import { firstHandlers } from '@shared/rest/first'
import type { OrgChoice } from '@shared/rest/orgs'
import { PERSON_HEADER } from '@shared/siteBoot'
import { idle } from '@/lib/idle'
import { loadAgain } from '@/lib/whenLoaded'
import { asksOnce } from './absent'
import { leaveFor, onSite, orgPath, signInPath, site } from '../site'
import type { SpeechSocket } from '@shared/speech'
import type { plansPage } from './plansPage'
import type { Platform } from './types'

// The app in a normal browser: on the Nexus website (docs/WEB.md), and `npm run dev:web` against the fake server. There
// is no token in the page. On the website its server adds it to each call, by the person's cookie; the fake needs none.

/** Where the fake of `npm run dev:web` listens, or `self` when it also serves the page. Each tab has a world of its own, `?world=` names it. */
/** A browser has no engine beside it. Dialing the website for one would only fail, again and again. */
const NO_ENGINE: Transport = { open: () => ({ send: () => {}, close: () => {} }) }
const FAKE: string | undefined = import.meta.env.VITE_NEXUS_FAKE

function fakeBase(origin: string): string {
  const world = new URLSearchParams(location.search).get('world') ?? 'default'
  let tab = sessionStorage.getItem('nexus.tab')
  if (!tab) sessionStorage.setItem('nexus.tab', (tab = Math.random().toString(36).slice(2, 8)))
  return `${origin}/w/${world}@${tab}`
}

/** What the site or the fake answers. The installed app's own calls are not here: ask `has.desktop` first. */
type Own = { [M in Method as M extends `app.${'desktop' | 'web' | 'film'}.${string}` ? never : M extends `${'app' | 'auth' | 'code' | 'host' | 'latex' | 'local' | 'plans' | 'project' | 'remote' | 'secrets'}.${string}` ? M : never]: (params: Api[M]['params']) => Promise<Api[M]['result']> | Api[M]['result'] }
const remote = async () => {
  const { remoteNowhere, remoteSample } = await import('./remoteSample')
  return FAKE ? remoteSample : remoteNowhere
}

const NO_DATA: DesktopData = { settingsPath: '', hooks: [], mcpServers: [], worktreesDir: '', reviewsDir: '', usualFolders: { worktrees: '', reviews: '' }, branchPrefix: '', cleanup: { merged: false, archived: false, idleDays: null }, historyOn: false, outsideAccess: false, gateways: [], servers: [] }

/** A transport whose code comes with the first use. */
const later = (load: () => Promise<Transport>): Transport => ({
  open(events) {
    let socket: Socket | undefined
    let over = false
    void load().then((found) => !over && (socket = found.open(events)))
    return { send: (text) => socket?.send(text), close: () => ((over = true), socket?.close()) } as Socket
  },
})

/** Refuses while nobody is signed in, as the host process does (src/host/core.ts). The client stays stopped until a sign-in. */
const forSomebody = (nobody: () => boolean, transport: Transport): Transport => ({
  open(events) {
    if (!nobody()) return transport.open(events)
    let over = false
    queueMicrotask(() => !over && events.closed(1008))
    return { send: () => {}, close: () => void (over = true) }
  },
})

/** Every call to Gateway's REST API. What the first screen does not ask for comes with the first such call, or once the app is idle. */
const allHandlers = () => loadAgain(() => import('@shared/rest').then((m) => m.restHandlers))

const bytesOf = (base64: string) => Uint8Array.from(atob(base64), (char) => char.charCodeAt(0))

/** The browser's own download. The website's policy lets a page make `blob:` addresses, and a long `data:` one is refused. */
function save(name: string, content: string | Uint8Array<ArrayBuffer>): true {
  const link = document.createElement('a')
  link.href = URL.createObjectURL(new Blob([content], { type: 'application/octet-stream' }))
  link.download = name
  link.click()
  // The browser reads it a moment later.
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000)
  return true
}

/** The tab goes to another page of the website, so nothing comes after this. */
const leave = (path: string) => {
  leaveFor(path)
  return new Promise<never>(() => {})
}

export function browserPlatform(): Platform {
  const base = site ? `${location.origin}${site.gateway}` : FAKE ? fakeBase(FAKE === 'self' ? location.origin : FAKE) : (import.meta.env.VITE_NEXUS_GATEWAY ?? location.origin)
  const socket = base.replace(/^http/, 'ws')
  /** On the fake: `?none` in the address opens the app as somebody without an account has it. */
  let without = !!FAKE && new URLSearchParams(location.search).has('none')
  /** On the fake: `?reads=server` or `?reads=org`, a Gateway that offers no live cloud sessions (docs/ARCHITECTURE.md). */
  const reads = (FAKE ? new URLSearchParams(location.search).get('reads') : null) as Exclude<CloudOff, false> | null
  const gateway = new Gateway({
    base,
    token: null,
    nobody: () => without,
    client: `web/${__APP_VERSION__}`,
    ...(site && { byCookie: true, named: { [PERSON_HEADER]: site.person }, board: site.board && `${location.origin}${site.board}`, agent: site.agent && `${location.origin}${site.agent}`, refused: (code) => session?.check(code) }),
  })
  if (site) asksOnce(gateway)
  /** On the website only. */
  const session = onSite.session?.(gateway, (auth) => emit('auth.state', auth))
  /** Whose notes and places in PDFs are kept. Undefined: the website has not said yet who it is, so nothing is. */
  const reader = () => (session ? session.user : 'local')
  const agent = navigator.userAgent
  const listeners = new Map<EventName, Set<(payload: never) => void>>()
  const emit = <E extends EventName>(event: E, payload: Events[E]) => listeners.get(event)?.forEach((listener) => listener(payload as never))
  if (session) document.addEventListener('visibilitychange', () => !document.hidden && session.retry())
  const signedInElsewhere = () => {
    throw new Error('Sign in on the Nexus website.')
  }

  const loadAuth = async (): Promise<AuthState> => {
    if (session) return session.read()
    if (without) return { status: 'signed-out', none: true }
    try {
      return { status: 'signed-in', account: await gateway.account() }
    } catch (error) {
      if (error instanceof GatewayError && (error.status === 401 || error.status === 403)) return { status: 'signed-out' }
      throw error
    }
  }

  /** On the fake, a sign-in that begins in the open app: the code stays a while, as if the person was at the other page. */
  let cancelFake: (() => void) | undefined
  const fakeSignIn = async () => {
    emit('auth.device', { userCode: 'WXYZ-2345', url: 'https://nexus.inc/device', expiresAt: Date.now() + 600_000 })
    await new Promise<void>((done, fail) => {
      const timer = setTimeout(done, 5_000)
      cancelFake = () => (clearTimeout(timer), fail(new Error('Sign-in cancelled.')))
    })
    without = false
    const auth = await loadAuth()
    emit('auth.state', auth)
    return auth
  }

  /** Of the plans that the person connects here. Its code comes with the first one. */
  let connecting: ReturnType<typeof plansPage> | undefined
  const connects = async () => {
    if (connecting) return connecting
    const [{ plansPage }, keep] = await Promise.all([import('./plansPage'), import('./planKeep')])
    return (connecting ??= plansPage(gateway, () => session?.user, keep, async () => emit('plans.state', await plansNow())))
  }
  /** What the server keeps of the person's plans, and this browser. */
  const plansNow = async (maxAge?: number): Promise<PlansView> => {
    // Without an account no server is asked.
    if (without) return { approvals: [], approving: [], offers: {} }
    if (FAKE) return (await import('./plansSample')).view(gateway)
    const { readLogins } = await import('@shared/planLogins')
    const answer = await readLogins(gateway, maxAge).catch(() => undefined)
    // Only where the server knows of plans is there anything to look for in this browser.
    const page = answer?.offers.claude ? await connects() : connecting
    const machines = page?.machines() ?? {}
    return { approvals: [...((await page?.kept()) ?? []), ...(answer?.logins ?? [])], approving: page?.approving() ?? [], offers: answer?.offers ?? {}, ...(Object.keys(machines).length > 0 && { machines }), ...(answer?.signInAgain && { signInAgain: true }), ...(answer?.confirm && { confirm: answer.confirm }), ...(!answer && { unread: true }) }
  }
  /** `?update=old` and the like: what the page looks like while an update waits. */
  const updateSample = async () => {
    const wanted = new URLSearchParams(location.search).get('update')
    return wanted ? (await import('./updateSample')).updateSample(wanted) : undefined
  }
  const own: Own = {
    'host.state': async () => ({
      auth: await loadAuth(),
      local: FAKE ? { state: 'ready', error: null, ...(await updateSample()) } : { state: 'unsupported', error: null },
      gateway: 'https://api.nexus.inc',
      cloudOff: reads ?? false,
    }),
    'host.looked': () => {},
    'local.retry': () => {},
    'local.opened': () => {},
    'local.updateNow': () => {},
    // The pictures of agents at work in another organization (dev/shots/account.ts) set them.
    'local.liveRuns': async () => (FAKE && (globalThis as { liveRuns?: Record<string, number> }).liveRuns) || {},
    'local.agents': async () => (FAKE ? [{ agent: 'claude', installed: true, version: '2.1.0' }] : []),
    'local.projectFolders': async () => ({}),
    'local.botTurns': async () => null,
    'local.search': async ({ query }) => (FAKE ? (await import('./searchSample')).searchSample(query) : []),
    'local.desktopData': async () => (FAKE ? (await import('./desktopSample')).sample : NO_DATA),
    'local.history': async () => (FAKE ? (await import('./desktopSample')).conversations : []),
    'local.folderGone': async () => null,
    'local.folder': async ({ project }) => (await import('./folderSample')).readSample(project),
    'local.forgetSites': async () => {},
    'local.trustFolder': async ({ project, trusted }) => (await import('./folderSample')).trustSample(project, trusted),
    'local.startRequests': async ({ session }) => (await import('./startSample')).requestsSample(session),
    'local.answerStart': async ({ session, request }) => (await import('./startSample')).answerSample(session, request),
    'local.shareMemory': async ({ project, sharing }) => (await import('./folderSample')).shareSample(project, sharing),
    // A browser asks no engine for its secrets: only the fake has some, for its pictures.
    'secrets.active': async (params) => (await import('./secretsSample')).activeSample(params),
    'secrets.revoke': async (params) => (await import('./secretsSample')).revokeSample(params),
    // A browser has no engine on this computer: only the fake has Remote control, for its pictures.
    'remote.view': async () => (await remote())['remote.view'](),
    'remote.set': async (params) => (await remote())['remote.set'](params),
    'remote.answer': async (params) => (await remote())['remote.answer'](params),
    'remote.sameNetwork': async (params) => (await remote())['remote.sameNetwork'](params),
    'remote.controller': async (params) => (await remote())['remote.controller'](params),
    'remote.dismiss': async (params) => (await remote())['remote.dismiss'](params),
    'remote.requestApproval': async () => (await remote())['remote.requestApproval'](),
    'remote.confirmApprover': async (params) => (await remote())['remote.confirmApprover'](params),
    'remote.trustGateway': async () => (await remote())['remote.trustGateway'](),
    'remote.approveDevice': async (params) => (await remote())['remote.approveDevice'](params),
    'remote.controlledFrom': async (params) => (await remote())['remote.controlledFrom'](params),
    // The website's own pages do these, in this tab. The page is gone before there is an answer.
    'auth.signIn': () => (site ? leave(signInPath()) : FAKE ? fakeSignIn() : signedInElsewhere()),
    'auth.useKey': signedInElsewhere,
    'auth.cancel': () => cancelFake?.(),
    'auth.retry': () => session?.again(),
    'auth.signOut': () => {
      if (!FAKE) return onSite.signOut?.() ?? signedInElsewhere()
      emit('auth.state', { status: 'signed-out' })
    },
    'auth.continueWithout': () => {
      without = true
      const auth: AuthState = { status: 'signed-out', none: true }
      emit('auth.state', auth)
      return auth
    },
    'auth.switchOrg': async ({ org, to }) => {
      if (FAKE) {
        // The pictures of a switch on its way (dev/shots/account.ts) hold it.
        if ((globalThis as { holdSwitch?: boolean }).holdSwitch) return new Promise<never>(() => {})
        await gateway.post('/v1/orgs/switch', { org })
        return emit('auth.state', await loadAuth())
      }
      if (!site) return signedInElsewhere()
      // Its address has its name, and the switcher knows its id.
      const all = (await firstHandlers['orgs.list']!(undefined, gateway)) as OrgChoice[]
      // Settings stay open, at the same page. Nothing else is the same in another organization.
      const settings = to ? `/settings/${to}` : onSite.bar?.read()?.startsWith('/settings') ? location.pathname.slice(orgPath(site.org).length) + location.hash : ''
      return leave(orgPath(all.find(({ id }) => id === org)?.slug ?? org) + settings)
    },
    'app.info': async () => ({ version: __APP_VERSION__, packaged: !import.meta.env.DEV, system: `web ${(await import('@shared/device')).browserOf(agent)}`, localSaving: true }),
    // The fake has one folder to add, as in a picker.
    'app.pickProjectFolder': () => (FAKE ? window.prompt('Folder', '~/code/docs') : null),
    'app.pickFolder': () => (FAKE ? window.prompt('Folder', '~/code/website') : null),
    'app.pickSave': ({ name }) => (FAKE ? `/home/ana/Downloads/${name}` : null),
    'app.scanSetup': async ({ project }) => (FAKE ? (await import('./setupSample')).sample(project) : []),
    // The engine takes `~` as the person's home.
    'app.emptyWorkspace': () => '~/nexus',
    'app.openExternal': ({ url }) => {
      if (/^https?:\/\//.test(url)) window.open(url, '_blank', 'noopener')
    },
    // A browser has no other way to load it.
    'app.picture': ({ url }) => (/^https:\/\//i.test(url) ? url : null),
    'app.showInFolder': () => {},
    'app.comeForward': () => window.focus(),
    'app.openInEditor': () => {},
    'app.openFile': () => {},
    'app.newWindow': () => void window.open(location.href, '_blank', 'noopener'),
    'app.setTheme': () => {},
    'app.setGlass': () => {},
    'app.leaveDefaultInterface': () => location.replace(withDefaultInterface(location.href, false)),
    // A browser has this page only.
    'app.restoreDefaultInterface': () => emit('app.restoreDefaultInterface', null),
    'app.cue': () => false,
    'app.takeCrash': () => null,
    'app.takeErrors': () => [],
    'app.earlierReports': () => null,
    'app.takeResumable': () => null,
    'app.takeEarlierLook': () => null,
    'app.serverNotice': () => null,
    // Only the desktop app's host watches the bots. Here the page reads each one itself (features/bots), and the made-up page does as the host.
    'host.bots': () => {
      if (FAKE) requestIdleCallback(() => void import('./botsSample').then((m) => m.botsSample(gateway, (news) => emit('host.bots', news))))
      return null
    },
    // Connecting one is ./plansPage.ts, and only the dev page does as if.
    'plans.state': () => plansNow(),
    'plans.readAgain': async () => {
      if (FAKE) (await import('./plansSample')).readAgain()
      return plansNow(0)
    },
    'plans.approve': async (params) => {
      if (!FAKE) return (await connects()).approve(params)
      return (await import('./plansActsSample')).approve(params, gateway, emit)
    },
    'plans.cancel': async ({ agent }) => (FAKE ? (await import('./plansActsSample')).cancel(agent, emit) : connecting?.cancel(agent)),
    'plans.runs': async ({ session, approval }) => (FAKE ? (await import('./plansActsSample')).runs(session, approval, gateway, emit) : (await connects()).give(session)),
    // Reading the plans first says whether this server takes one from a browser.
    'plans.give': async ({ session, woke }) => (FAKE ? (await import('./plansActsSample')).give(session, gateway, emit) : (connecting || (await plansNow()), connecting?.give(session, woke))),
    'plans.takeCopied': () => {},
    // Only the desktop app starts them.
    'plans.startBots': async () => void (FAKE && (await (await import('./plansActsSample')).startBots(gateway))),
    'plans.forget': async ({ id }) => {
      if (FAKE) return (await import('./plansActsSample')).forget(id, emit)
      if (id.startsWith('pln_')) await (await import('@shared/planLogins')).removeLogin(gateway, id)
      else await (await connects()).forget()
      emit('plans.state', await plansNow())
    },
    // Only the dev page has a computer: `code.*` is not asked for elsewhere (models/workbench/head.ts).
    'code.blame': async ({ path }) => (await import('./codeSample')).blame(path),
    'code.open': async (params) => (await import('./codeSample')).open(params, emit),
    'code.change': async (params) => (await import('./codeSample')).change(params, emit),
    'code.saved': () => {},
    'code.close': () => {},
    'code.keep': () => [],
    'code.hover': async (params) => (await import('./codeSample')).hover(params),
    'code.definition': async () => ({ path: 'src/auth/next.ts', line: 2 }),
    'code.complete': async () => (await import('./codeSample')).completions,
    'code.format': async () => [],
    'code.suggestCheck': () => null,
    'code.suggest': async () => ({ text: JSON.stringify({ insert: "session.destroy(user, { reason: 'left' })" }) }),
    'latex.open': async (params) => (await import('./latexSample')).open(params, emit),
    'latex.keep': async (params) => (await import('./latexSample')).keep(params, emit),
    'latex.close': async (params) => (await import('./latexSample')).close(params, emit),
    'latex.compile': async (params) => (await import('./latexSample')).compile(params, emit),
    'latex.cancel': async (params) => (await import('./latexSample')).cancel(params, emit),
    'latex.pdf': async (params) => (await import('./latexSample')).pdf(params, emit),
    'latex.toPdf': async (params) => (await import('./latexSample')).toPdf(params, emit),
    'latex.toSource': async (params) => (await import('./latexSample')).toSource(params, emit),
    // The folder of the project that New session starts in.
    'project.folder': () => '~/code/website',
    'project.files': async () => (await import('./projectSample')).files(),
    'project.changes': () => [{ path: 'src/auth/login.ts', status: 'modified' }],
    'project.read': async ({ path }) => (await import('./projectSample')).read(path),
    // A browser reaches no cloud machine's engine: the fake's machines took the answer.
    'project.carryTrust': ({ sessions }) => Object.fromEntries(sessions.map((session) => [session, 'settled' as const])),
    // A browser has no way to ask for it.
    'app.keepStorage': () => {},
    // The browser asks the person itself, and has no page of settings that a website may open.
    // A browser has neither. The dev page does as a Mac does.
    'app.contacts': async (params) => (FAKE ? (await import('./contactsSample')).contacts(params) : { access: 'none', people: [] }),
    'app.message': () => !!FAKE,
    'app.contacts.settings': () => {},
    'app.microphone.ask': () => true,
    'app.microphone.done': () => {},
    'app.microphone.settings': () => false,
    'app.microphone.touchId': () => false,
    'app.microphone.confirm': () => false,
    'app.draftFile.keep': async (params) => (await import('./draftFiles')).keepFile(params),
    'app.draftFile.read': async (params) => (await import('./draftFiles')).readKept(params),
    'app.draftFile.drop': async (params) => (await import('./draftFiles')).dropKept(params),
    // Safari draws HEIC itself (features/composer/files.ts); other browsers have no way to.
    'app.jpegOf': () => null,
    'app.pdf.print': () => 'failed',
    // It takes only what is an hour old, so it can wait until the page has nothing else to do.
    'app.draftFile.sweep': async (params) => {
      await new Promise((resolve) => requestIdleCallback(resolve))
      await (await import('./draftFiles')).sweepKept(params)
    },
    'app.pdf.cacheGet': () => null,
    'app.pdf.cachePut': () => {},
    'app.pdf.reading': ({ file }) => {
      const person = reader()
      return person === undefined ? null : (readJson<Record<string, { reading: unknown }>>(`pdf-reading|${person}`, {})[file]?.reading ?? null)
    },
    'app.pdf.keepReading': ({ file, reading }) => {
      const person = reader()
      if (person === undefined) return
      const { [file]: _before, ...rest } = readJson<Record<string, unknown>>(`pdf-reading|${person}`, {})
      writeJson(`pdf-reading|${person}`, Object.fromEntries([...Object.entries(rest).slice(-199), [file, { reading, at: Date.now() }]]))
    },
    'app.pdf.notes': async (of) => {
      const person = reader()
      return person === undefined ? { notes: [], carried: false } : (await import('./pdfNotes')).readPdfNotes(person, of)
    },
    'app.pdf.keepNotes': async (of) => {
      const person = reader()
      return person !== undefined && (await import('./pdfNotes')).keepPdfNotes(person, of)
    },
    'app.pdf.imports': ({ key }) => {
      const person = reader()
      return (person !== undefined && readJson<Record<string, { imported: string[]; notNow: boolean }>>(`pdf-imports|${person}`, {})[key]) || { imported: [], notNow: false }
    },
    'app.pdf.keepImports': ({ key, imported, notNow }) => {
      const person = reader()
      if (person === undefined) return
      const { [key]: _before, ...rest } = readJson<Record<string, unknown>>(`pdf-imports|${person}`, {})
      writeJson(`pdf-imports|${person}`, Object.fromEntries([...Object.entries(rest).slice(-199), [key, { imported, notNow }]]))
    },
    // The made-up pages have the script in them (dev/fake/routes/library.ts): a browser puts none into a frame.
    'app.pointInPage': () => !!FAKE,
    'app.saveImage': ({ name, data }) => save(name, bytesOf(data)),
    'app.saveFile': ({ name, data }) => save(name, bytesOf(data)),
    'app.saveText': ({ name, text }) => save(name, text),
  }

  // Offline by then: the first call gets it.
  void idle().then(allHandlers).catch(() => {})

  const chrome = FAKE ? (new URLSearchParams(location.search).get('chrome') as 'mac' | 'windows' | null) : null
  return {
    kind: 'browser',
    // On the fake: `?chrome=mac` leaves the room of that system's window buttons, for pictures.
    os: chrome ?? (/Mac/.test(agent) ? 'mac' : /Windows/.test(agent) ? 'windows' : 'linux'),
    // On the fake: `?nexus-elsewhere` leaves out Nexus.
    has: { localEngine: !!FAKE, folderPicker: !!FAKE, revealInFolder: false, newWindow: false, ownTitleBar: !!chrome, glass: false, signIn: false, withoutAccount: !!FAKE, nexus: site ? !!site.agent : !!FAKE && !new URLSearchParams(location.search).has('nexus-elsewhere'), allowLogins: !site, pointing: !!FAKE, film: false, desktop: false },
    call: async (method, ...args) => {
      const mine = (own as unknown as Record<string, ((params: unknown) => unknown) | undefined>)[method]
      if (!mine && without && method !== 'notices.list') throw Object.assign(new Error('This needs a Nexus account.'), { status: 401, code: 'no_account' })
      const answer = mine ? await mine(args[0]) : await (firstHandlers[method] ?? (await allHandlers())[method])?.(args[0], gateway)
      return answer as never
    },
    on(event, listener) {
      let set = listeners.get(event)
      if (!set) listeners.set(event, (set = new Set()))
      set.add(listener as never)
      return () => void set.delete(listener as never)
    },
    onConnected(listener) {
      listener()
      return () => {}
    },
    ...(!FAKE && { pastePlan: async (text: string) => (await connects()).paste(text) }),
    core: (server) => {
      if (server === 'local') return FAKE ? webSocketTransport(`${socket}/engine`) : NO_ENGINE
      const nexus = () => later(() => import('./nexusPage').then((m) => m.nexusPage(gateway, () => session?.user)))
      if (session && server === 'nexus') return nexus()
      if (session) return session.core(`${location.origin.replace(/^http/, 'ws')}${site!.core}`)
      return forSomebody(() => without, FAKE && server === 'nexus' ? nexus() : FAKE && reads ? later(() => import('./readsPage').then((m) => m.readsPage(gateway))) : webSocketTransport(`${socket}/v1/core`))
    },
    // The address is asked for here and goes nowhere else: a view gets words.
    speech: async (tell) => {
      const { speechAddress, speechLine } = await import('@shared/speech')
      return speechLine(async () => speechAddress(await gateway.post('/v1/chat/voice-token')), (url) => new WebSocket(url) as unknown as SpeechSocket, tell)
    },
    film: async () => null,
    setZoom: (factor) => document.documentElement.style.setProperty('zoom', String(factor)),
  }
}
