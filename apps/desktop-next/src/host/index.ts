import { join } from 'node:path'
import type { MessagePortMain } from 'electron'
import type { HostEventName, HostEvents, HostMethod } from '@shared/contract'
import type { CoreServerName } from '@shared/core'
import type { FromHost, MainToHost, RpcResponse, ToHost } from '@shared/ipc'
import { errorSeen } from '@shared/errorReport'
import { refusalOf } from '@shared/ipc'
import { startClock } from '@shared/stoodStill'
import { restHandlers } from '@shared/rest'
import { servedTransport } from '@shared/served'
import { filmPlace } from './code/filmPlace'
import { Auth } from './auth'
import { Carry } from './carry'
import { ownFolders } from './carry/own'
import { bringConnectors, bringSettings, endOlder, oldSecret, oldSignIn, stoppedByUpdate, working } from './carry/takeOver'
import { oldKeyStore, Remote } from './remote'
import { Cloud } from './cloud'
import { codeOf } from './rpc/code'
import type { HostContext } from './context'
import { bridge, cutsWindows, TOKEN_EXPIRED } from './core'
import { installedLatex } from './latex/installed'
import { LocalService, wsTransport } from './local'
import { localTurns } from './localBots'
import { log, toMain } from './log'
import { NexusAgent, serveHere } from './nexus'
import { dataDir, INSTALLED_ID, installedAppThere, installedDataDir, tookPlace } from './paths'
import { Plans } from './plans'
import { dropApprovals } from './plans/approval'
import { withoutTokens } from '@shared/planToken'
import { ownHandlers } from './rpc'
import { SealOff, sealWith } from './sealed'
import { readSettings } from './settings'
import { serveSpeech } from './speech'
import { NewsWatch } from './watch'
import { BotWatch, restReads } from '@shared/botWatch'

// The host utility process. It owns every socket and the sign-in, so the renderer stays a sandboxed page that never
// sees a token. Each window talks to it over its own MessagePort. It answers three things: its own calls (./rpc),
// Gateway's REST calls (src/shared/rest), and connections of the core protocol (./core.ts).

interface Host {
  context: HostContext
  open(server: CoreServerName, port: MessagePortMain): void
  news: NewsWatch
  bots: BotWatch
}

const ports = new Map<number, MessagePortMain>()
/** What main reads of the administrator's policy, which can come after the config. */
let sayAllowed!: (allowed: boolean) => void
const allowed = new Promise<boolean>((resolve) => (sayAllowed = resolve))
let markReady!: (host: Host) => void
const ready = new Promise<Host>((resolve) => (markReady = resolve))

function broadcast<E extends HostEventName>(event: E, payload: HostEvents[E]) {
  for (const port of ports.values()) port.postMessage({ kind: 'push', event, payload } as FromHost)
}

/** What main seals or opens now, by number. */
const seals = new Map<number, (answer: Extract<MainToHost, { kind: 'sealed' }>) => void>()
let lastSeal = 0
const askSeal = (text: string, open: boolean) =>
  new Promise<string | null>((resolve, reject) => {
    const id = ++lastSeal
    seals.set(id, ({ text, off }) => (off ? reject(new SealOff()) : resolve(text)))
    toMain({ kind: 'seal', id, open, text })
  })
sealWith({ seal: async (text) => (await askSeal(text, false)) ?? '', open: (text) => askSeal(text, true) })

/** Main reads these, by number. */
const secrets = new Map<number, (text: string | null) => void>()
const askOldSecret = oldSecret(
  (account) =>
    new Promise((resolve) => {
      const id = ++lastSeal
      secrets.set(id, resolve)
      toMain({ kind: 'old-secret', id, account })
    }),
)

async function start({ appVersion, hostBinary, packaged, replaces }: Extract<MainToHost, { kind: 'config' }>) {
  const client = `desktop-electron/${appVersion}`
  /** This build is installed over the older Nexus app, so what only one app may have is this one's now. */
  const place = replaces === INSTALLED_ID
  tookPlace(place)
  if (place) bringSettings()
  const auth = new Auth(client)
  if (place) auth.earlier = (gateway) => oldSignIn(gateway, askOldSecret)
  const local = new LocalService(auth, hostBinary, { version: appVersion, packaged, allowed })
  let restoring = true
  let markRestored!: () => void
  // The agent API from the settings file, for `privateAsk` (src/shared/agentApi.ts).
  const agents = readSettings().agentsApiUrl
  if (typeof agents === 'string') process.env.NEXUS_AGENTS_API_SETTING = agents
  const restored = new Promise<void>((resolve) => (markRestored = resolve))
  dropApprovals()
  const plans = new Plans(auth, (view) => broadcast('plans.state', view), { agents: () => local.agents() })
  // This build took the older app's place: the computer stays the device that app was, already trusted.
  const remote = new Remote(
    auth,
    local,
    place ? (gateway) => askOldSecret(`${gateway}#e2e-device`) : undefined,
    place ? () => oldKeyStore(installedDataDir()) : undefined,
  )
  local.signedIn = remote.signedIn
  auth.beforeSignOut = remote.beforeSignOut
  remote.watchOn((on) => toMain({ kind: 'remote-on', on }))
  const code = codeOf(local, broadcast)
  const root = join(dataDir(), 'latex')
  const latex = installedLatex(root, async shipped => {
    const { LatexService } = await import('./latex/service')
    const compiler = new LatexService({
      engine: code.engine,
      root,
      shipped,
      push: (state) => broadcast('latex.state', state),
    })
    process.once('SIGTERM', () => {
      compiler.stopNow()
      process.exit(0)
    })
    process.once('exit', () => compiler.stopNow())
    return compiler
  })
  const localBots = localTurns(auth, local)
  const context: HostContext = { auth, local, plans, bots: localBots, remote, code, latex, cloudOff: () => cloud.off, cloudLooked: (looks) => cloud.looked(looks), sessionOpened: (session) => carry.opened(session), botNews: () => bots.now(), authState: () => (restoring ? { status: 'checking' } : auth.state()) }

  /** Ends the windows' core connections, by server. */
  const open: Record<CoreServerName, Set<(code: number | null) => void>> = { local: new Set(), cloud: new Set(), nexus: new Set() }
  /** Another person or organization: the clients connect again at once, and wait here for the new token. */
  const endAll = (server: CoreServerName) => {
    for (const end of [...open[server]]) end(TOKEN_EXPIRED)
  }
  const cloud = new Cloud(auth, client, restored, {
    changed(off) {
      broadcast('cloud.off', off)
      // The windows connect again at once, to the other one of the two.
      endAll('cloud')
    },
    look: () => news.start('cloud', cloud.core),
  })

  const nexus = new NexusAgent(auth, client)
  /** Not before it is known who is signed in. */
  const own = () => restored.then(() => nexus.server())

  const news = new NewsWatch(appVersion, (open) => wsTransport(async () => open()), (news) => toMain({ kind: 'news', news }), (tool) => toMain(tool))
  const bots = new BotWatch(
    (news) => {
      toMain({ kind: 'bots', news })
      broadcast('host.bots', news)
    },
    (message) => log('warn', message),
  )
  const botReads = restReads((method, params) => answer(method, params, context))
  /** Main keeps each person's websites and notifications apart by this. */
  let was: string | null | undefined
  let wasPerson: string | null = null
  const tellAccount = () => {
    const { account } = auth
    const scope = account && [account.gateway, account.org, account.email].join('|')
    if (scope === was) return
    const person = account?.user ? [account.gateway, account.user].join('|') : null
    // The same person in another organization of theirs: their agents work on, with their browsers and their tools.
    const moved = !!was && !!scope && !!person && person === wasPerson
    // Its list comes back once the engine is signed in as them: main takes nothing of the one before for theirs.
    if (!moved) news.stop('local')
    toMain({ kind: 'account', scope, fresh: was === null && scope !== null, moved })
    was = scope
    wasPerson = person
    nexus.turnTo(scope)
    cloud.turnTo(scope)
    // A computer without a Nexus account has no bots.
    bots.turnTo(scope && !auth.goesWithout ? botReads : undefined)
    endAll('nexus')
    if (scope) news.start('cloud', cloud.core)
    else news.stop('cloud')
    if (nexus.server()) news.start('nexus', servedTransport(own))
    else news.stop('nexus')
  }

  const carry = new Carry(
    installedDataDir(),
    dataDir(),
    () => {
      const { gateway, org } = auth.engineSignIn() ?? {}
      return gateway && `${gateway}|${org}`
    },
    // The windows read their lists again when they connect.
    () => endAll('local'),
    undefined,
    place ? takePlace : undefined,
    (sessions) => place && toMain({ kind: 'agents-stopped-there', sessions }),
  )
  local.before = carry.before
  carry.unknown = () => local.missesInstalled()

  auth.device = (device) => broadcast('auth.device', device)
  auth.onChange((state) => {
    if (restoring) return
    broadcast('auth.state', state)
    void plans.settle()
    localBots.poke()
    endAll('cloud')
    tellAccount()
  })
  local.onChange((view) => {
    broadcast('local.state', view)
    if (cutsWindows(view)) endAll('local')
    // Each time the engine is there: one that ended halfway, or the older app that still ran, is asked again so.
    if (view.state === 'ready') void ownFolders({ from: installedDataDir(), to: dataDir(), replaced: place && !installedAppThere(), engine: local })
    if (view.state === 'ready' && place) void bringConnectors(local, askOldSecret).catch((error: Error) => log('warn', `connectors of the older app: ${error.message}`))
    // Once: an engine that says again that it is ready, as after a switch of organization, keeps the tools it runs.
    if (view.state === 'ready') news.has('local') || news.start('local', local.core())
    if (view.state === 'ready') localBots.poke()
    else if (view.state !== 'offline') news.stop('local')
  })

  markReady({
    context,
    news,
    bots,
    open(server, port) {
      const ended = () => void open[server].delete(end)
      const end =
        server === 'nexus' ? serveHere(port, own, ended)
        : server === 'cloud' && cloud.off ? serveHere(port, cloud.reads, ended)
        : bridge(port, server === 'local' ? local.core() : cloud.core, ended)
      open[server].add(end)
    },
  })

  auth.corrected = () => void local.start()
  await auth.restore().catch((error: Error) => log('warn', `restore: ${error.message}`))
  restoring = false
  tellAccount()
  markRestored()
  broadcast('auth.state', auth.state())
  void plans.settle().then(() => plans.bots.begin())
  // A turn that runs when the app quits stays on disk: the next start goes on with it while its lease holds.
  localBots.begin()
  await local.start()
}

/** Before the sessions are read. False: somebody still has them, and what only one app may have stays there. */
async function takePlace() {
  const from = installedDataDir()
  if (!from) return {}
  // Before its service ends: that marks them as interrupted.
  const stopped = working(from)
  const whole = await endOlder(from)
  if (!whole) log('warn', 'the older app is still open, so its schedules and waiting messages stay there for now')
  return { whole, second: installedAppThere(), stopped: whole ? [...new Set([...stopped, ...stoppedByUpdate()])] : [] }
}

async function answer(method: HostMethod, params: unknown, { auth, ...rest }: HostContext): Promise<unknown> {
  const own = (ownHandlers as Record<string, (params: unknown, context: HostContext) => unknown>)[method]
  if (own) return own(params, { auth, ...rest })
  const call = Object.hasOwn(restHandlers, method) ? restHandlers[method] : undefined
  if (!call) throw new Error(`Unknown method ${method}.`)
  // Nothing of theirs goes to Gateway: no call leaves this computer but the one for notices of this build.
  if (auth.goesWithout && method !== 'notices.list') throw Object.assign(new Error('This needs a Nexus account.'), { status: 401, code: 'no_account' })
  return call(params, auth.gateway)
}

/** Also an error that nobody thought of carries no plan's token to a window. */
const safeRefusal = (error: unknown) => {
  const refusal = refusalOf(error)
  return { ...refusal, message: withoutTokens(refusal.message) }
}

/** When a window last asked for something. */
let askedAt = 0
const startedAt = Date.now()
startClock({
  worked: () => {
    const { user, system } = process.cpuUsage()
    return (user + system) / 1_000
  },
  late: (ms, until, worked) => toMain({ kind: 'stood-still', late: { who: 'host', ms, until, worked, doing: until - ms - startedAt < 10_000 ? 'starting' : askedAt >= until - ms - 1_500 ? 'asked' : 'nothing' } }),
})

function attach(windowId: number, port: MessagePortMain) {
  ports.get(windowId)?.close()
  ports.set(windowId, port)
  port.on('message', async ({ data, ports: [opened] }) => {
    const message = data as ToHost
    const { context, open, bots } = await ready
    if (message.kind === 'core') return opened && open(message.server, opened)
    if (message.kind === 'speech') return opened && serveSpeech(opened, () => context.auth.gateway)
    if (message.kind !== 'req') return
    askedAt = Date.now()
    const { id, method, params } = message
    const turn = bots.turn()
    const response: RpcResponse = await answer(method, params, context).then(
      (value) => {
        // What a window read of the bots, the watch need not read again.
        if (method.startsWith('bots.')) bots.heard(method, params, value, turn)
        return { kind: 'res', id, ok: true, value: value ?? null } as const
      },
      (error: Error) => ({ kind: 'res', id, ok: false, error: safeRefusal(error) }) as const,
    )
    port.postMessage(response)
  })
  port.start()
}

process.parentPort.on('message', ({ data, ports: [port] }) => {
  const message = data as MainToHost
  switch (message.kind) {
    case 'config':
      return void start(message)
    case 'policy':
      return sayAllowed(message.localSessions)
    case 'attach':
      return port && attach(message.windowId, port)
    case 'woke':
      return void ready.then(({ news, bots }) => {
        news.woke()
        bots.woke()
      })
    case 'at-work':
      return void ready.then(({ news }) => news.atWork()).catch(() => null).then((count) => toMain({ kind: 'at-work', count }))
    case 'stop-agents':
      return void ready.then(({ news }) => news.stopAgents()).finally(() => toMain({ kind: 'agents-stopped' }))
    case 'film-place':
      return void ready
        .then(({ context }) => filmPlace(context.code.engine, message.session))
        .catch(() => null)
        .then((place) => toMain({ kind: 'film-place', id: message.id, place }))
    case 'tool-answer':
      return void ready.then(({ news }) => news.answer(message.id, message.answer, message.error))
    case 'allow':
      return void ready.then(({ news }) => news.allow(message.session, message.request))
    case 'copied-token':
      return void ready.then(({ context }) => context.plans.copied(message.text))
    case 'sealed':
      seals.get(message.id)?.(message)
      return void seals.delete(message.id)
    case 'old-secret':
      secrets.get(message.id)?.(message.text)
      return void secrets.delete(message.id)
    case 'stop-session':
      return void ready.then(({ news }) => news.stopSession(message.session))
    case 'detach':
      ports.get(message.windowId)?.close()
      ports.delete(message.windowId)
  }
})

const broke = (error: unknown, message: string) => {
  toMain({ kind: 'log', level: 'error', message: withoutTokens(message) })
  const seen = errorSeen(error, { folder: __dirname })
  if (seen) toMain({ kind: 'error', seen })
}
process.on('uncaughtException', (error) => broke(error, error.stack ?? error.message))
process.on('unhandledRejection', (error) => broke(error, String(error)))
