import { app, clipboard, MessageChannelMain, safeStorage, utilityProcess, type BrowserWindow, type UtilityProcess } from 'electron'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import type { HostToMain, MainToHost } from '@shared/ipc'
import { answerOldSecret } from './earlier'
import { noteError } from './errors'
import { leaveAgents } from './leftovers'
import { log } from './log'
import { policy } from './policy'
import { setRemoteOn } from './remoteOn'
import { openOutside } from './security'
import { noteLate } from './stoodStill'
import { replaces } from './updates'

// Starts the host utility process (src/host) and keeps it running.

let host: UtilityProcess | null = null
let stopped = false
let hear: (message: HostToMain) => void = () => {}
let windows: () => BrowserWindow[] = () => []
let ends: number[] = []

function binary(): string | null {
  const name = process.platform === 'win32' ? 'nexus-host.exe' : 'nexus-host'
  // A packaged app runs only what it shipped with.
  const places = [...(app.isPackaged ? [] : [process.env.NEXUS_HOST_BINARY]), join(process.resourcesPath ?? '', 'bin', name), join(app.getAppPath(), 'resources', 'bin', name)]
  return places.find((path) => path && existsSync(path)) ?? null
}

/** How long to wait before the next start: at once the first time, longer for one that keeps ending. */
export function pause(ends: readonly number[], now: number) {
  const lately = ends.filter((at) => now - at < 60_000).length
  return lately <= 1 ? 0 : Math.min(30_000, 500 * 2 ** (lately - 2))
}

export function startHost(options: { hear: typeof hear; windows: typeof windows }) {
  ;({ hear, windows } = options)
  open()
}

function open() {
  const latex = app.isPackaged ? join(process.resourcesPath, 'latex') : process.env.NEXUS_ELECTRON_LATEX || join(app.getAppPath(), 'resources', 'latex')
  const made = utilityProcess.fork(join(__dirname, 'host.js'), [], { serviceName: 'Nexus Host', stdio: 'inherit', env: { ...process.env, NEXUS_ELECTRON_LATEX: latex, NEXUS_ELECTRON_USER_DATA: app.getPath('userData') } })
  host = made
  tell({ kind: 'config', appVersion: app.getVersion(), packaged: app.isPackaged, hostBinary: binary(), replaces: replaces() })
  // On a Mac and on Windows a program is asked for it. The host starts nothing on this computer before it knows.
  void policy().then(({ localSaving }) => host === made && tell({ kind: 'policy', localSessions: localSaving }))
  made.on('message', (message: HostToMain) => {
    if (message.kind === 'open-external') void openOutside(message.url)
    else if (message.kind === 'log') console[message.level](`[host] ${message.message}`)
    else if (message.kind === 'error') noteError(message.seen)
    else if (message.kind === 'stood-still') noteLate(message.late)
    else if (message.kind === 'read-copied-token') void takeCopiedToken().then((text) => tell({ kind: 'copied-token', text }))
    else if (message.kind === 'seal') void (process.platform === 'darwin' ? sealedByMac(message) : Promise.resolve(sealed(message))).then((answer) => tell(answer))
    else if (message.kind === 'old-secret') void answerOldSecret(message.id, message.account, !!replaces()).then((answer) => tell(answer))
    else if (message.kind === 'agents-stopped-there') leaveAgents(message.sessions)
    else if (message.kind === 'remote-on') setRemoteOn(message.on)
    else hear(message)
  })
  made.on('exit', (code) => {
    if (host === made) host = null
    // The next host says again.
    setRemoteOn(false)
    if (stopped) return
    const now = Date.now()
    ends = [...ends.filter((at) => now - at < 60_000), now]
    const wait = pause(ends, now)
    log('warn', `the host process ended with ${code}, and starts again in ${wait} ms`)
    setTimeout(() => {
      if (stopped) return
      open()
      for (const win of windows()) connect(win)
    }, wait)
  })
}

/** The key is Windows's own for this person, and lies in the same closed folder as the Browser's cookies. */
export function sealed({ id, open, text }: Extract<HostToMain, { kind: 'seal' }>): Extract<MainToHost, { kind: 'sealed' }> {
  if (!safeStorage.isEncryptionAvailable()) return { kind: 'sealed', id, text: null, off: true }
  try {
    return { kind: 'sealed', id, text: open ? safeStorage.decryptString(Buffer.from(text, 'base64')) : safeStorage.encryptString(text).toString('base64') }
  } catch {
    return { kind: 'sealed', id, text: null, off: !open }
  }
}

/** Whether the Mac gave the app its key. Electron says that it can seal also when it has none, so this tries it. Asked once: after a Deny it stays no until the app is opened again. */
let macKey: Promise<boolean> | undefined
/** With the calls that do not hold up the windows while the system asks, and that share Chromium's own read of the key. */
async function sealedByMac({ id, open, text }: Extract<HostToMain, { kind: 'seal' }>): Promise<Extract<MainToHost, { kind: 'sealed' }>> {
  if (!(await (macKey ??= safeStorage.encryptStringAsync('x').then(() => true, () => false)))) return { kind: 'sealed', id, text: null, off: true }
  try {
    return { kind: 'sealed', id, text: open ? (await safeStorage.decryptStringAsync(Buffer.from(text, 'base64'))).result : (await safeStorage.encryptStringAsync(text)).toString('base64') }
  } catch {
    return { kind: 'sealed', id, text: null, off: !open }
  }
}

/** The person's Claude token, and nothing else that they copied. It does not stay on the clipboard for other programs. */
async function takeCopiedToken(): Promise<string | null> {
  const text = (await clipboard.readText()).trim()
  if (!/^sk-ant-oat[\w-]{20,500}$/.test(text)) return null
  await clipboard.clear()
  return text
}

export const tell = (message: MainToHost, ports?: Electron.MessagePortMain[]) => host?.postMessage(message, ports)

/** Gives a page its own port to the host process. */
export function connect(win: BrowserWindow) {
  if (!host || win.isDestroyed()) return
  const { port1, port2 } = new MessageChannelMain()
  tell({ kind: 'attach', windowId: win.id }, [port1])
  win.webContents.postMessage('host-port', null, [port2])
}

/** It closes its sockets. The engine and its agents go on. */
export function stopHost() {
  stopped = true
  host?.kill()
}
