import type { MessagePortMain } from 'electron'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import type { MainToHost, RpcMessage, RpcPush } from '@shared/rpc'
import { Auth } from './auth'
import { LocalService, localOnly } from './local'
import { Cloud } from './cloud'
import { log, toMain } from './log'

// The host utility process. It owns every socket and the sign-in, so a window reload or crash never drops a
// session link, and the renderer stays a sandboxed page. Each window talks to it over its own MessagePort.

const ports = new Map<number, MessagePortMain>()
let auth: Auth
let local: LocalService
let cloud: Cloud
let markReady!: () => void
const ready = new Promise<void>((r) => (markReady = r))
let restoring = true

function broadcast(event: string, payload: unknown) {
  const msg: RpcPush = { kind: 'push', event, payload }
  for (const port of ports.values()) port.postMessage(msg)
}

const run = promisify(execFile)

/** `owner/name` of a folder's GitHub remote, for starting a cloud session on the same repository. */
async function githubRepo(path: string): Promise<string | null> {
  try {
    const { stdout } = await run('git', ['-C', path, 'remote', 'get-url', 'origin'], { timeout: 3_000 })
    const m = stdout.trim().match(/github\.com[:/]([^/]+\/[^/]+?)(?:\.git)?$/)
    return m ? m[1]! : null
  } catch {
    return null
  }
}

type Handler = (params: any) => Promise<unknown> | unknown

const methods: Record<string, Handler> = {
  'app.state': () => ({ auth: restoring ? { status: 'checking' } : auth.state(), local: localView(), localOnly: localOnly() }),

  'auth.signIn': async () => {
    const s = await auth.signIn()
    await local.signedIn()
    return s
  },
  'auth.cancel': () => auth.cancel(),
  'auth.signOut': async () => {
    local.stop()
    cloud.close()
    await auth.signOut()
    await local.start()
  },
  'auth.orgs': () => auth.orgs(),
  'auth.switchOrg': async ({ org }) => {
    await auth.switchOrg(org)
    cloud.close()
    await local.signedIn()
  },

  'local.call': async ({ call, args }) => {
    if (!local.link) throw new Error(localMessage())
    return local.link.call(call, args ?? null)
  },
  'local.retry': () => local.start(),

  'cloud.sessions': () => cloud.sessions(),
  'cloud.start': async ({ prompt, agent, model, projectPath, payer }) => {
    const repo = projectPath ? await githubRepo(projectPath) : null
    const s = await cloud.start({ prompt, agent, model, repo, payer })
    // Report progress as pushes; the window opens the session once it has a thread.
    void cloud
      .settle(s.id, (u) => broadcast('cloud:session', u))
      .catch((e) => broadcast('cloud:session', { ...s, state: 'failed', error: (e as Error).message }))
    return { ...s, repo }
  },
  'cloud.connect': async ({ machine }) => {
    await cloud.link(machine)
    return null
  },
  'cloud.call': async ({ machine, call, args }) => (await cloud.link(machine)).call(call, args ?? null),
  'cloud.history': ({ machine, thread }) => cloud.history(machine, thread),
  'cloud.drop': ({ machine }) => cloud.drop(machine),
}

function localView() {
  const s = local.state
  if (s.state === 'link') return { state: s.link.state, error: 'error' in s.link ? s.link.error : null, host: s.link.state === 'ready' ? s.link.host : null }
  return { state: s.state, error: 'reason' in s ? s.reason : null, host: null }
}

function localMessage() {
  const v = localView()
  return v.error ?? 'Local sessions are not connected.'
}

function attach(windowId: number, port: MessagePortMain) {
  ports.get(windowId)?.close()
  ports.set(windowId, port)
  port.on('message', async (e) => {
    const msg = e.data as RpcMessage
    if (msg.kind !== 'req') return
    await ready
    const fn = methods[msg.method]
    try {
      if (!fn) throw new Error(`Unknown method ${msg.method}.`)
      const value = await fn(msg.params ?? {})
      port.postMessage({ kind: 'res', id: msg.id, ok: true, value: value ?? null })
    } catch (err) {
      port.postMessage({ kind: 'res', id: msg.id, ok: false, error: (err as Error).message || String(err) })
    }
  })
  port.start()
}

process.parentPort.on('message', async (e) => {
  const msg = e.data as MainToHost
  switch (msg.kind) {
    case 'config': {
      auth = new Auth(msg.appVersion)
      auth.device = (d) => broadcast('auth:device', d)
      auth.onChange((s) => broadcast('auth', s))
      local = new LocalService(auth, msg.paths.hostBinary, (event, payload) => broadcast('wb', { source: 'local', event, payload }))
      local.onState(() => broadcast('local', localView()))
      cloud = new Cloud(
        auth,
        msg.appVersion,
        (machine, event, payload) => broadcast('wb', { source: machine, event, payload }),
        (machine, status) => broadcast('cloud:link', { machine, status }),
      )
      markReady()
      try {
        await auth.restore()
      } catch (err) {
        log('warn', `restore: ${(err as Error).message}`)
      }
      restoring = false
      broadcast('auth', auth.state())
      await local.start()
      break
    }
    case 'attach':
      if (e.ports[0]) attach(msg.windowId, e.ports[0])
      break
    case 'detach':
      ports.get(msg.windowId)?.close()
      ports.delete(msg.windowId)
      break
  }
})

process.on('uncaughtException', (err) => toMain({ kind: 'log', level: 'error', message: err.stack ?? err.message }))
process.on('unhandledRejection', (err) => toMain({ kind: 'log', level: 'error', message: String(err) }))
