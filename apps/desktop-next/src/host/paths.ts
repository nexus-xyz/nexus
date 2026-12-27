import { dirname, join, isAbsolute } from 'node:path'
import { chmodSync, existsSync, lstatSync, readFileSync, realpathSync, statSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { homedir, tmpdir } from 'node:os'

// This app's own folders. They have the shape of the installed Nexus app's (crates/nexus-workbench/src/accounts.rs
// `desktop_data_dir`, crates/nexus-desktop-core/src/service.rs `socket()`), under another name: the two apps share no
// sign-in, settings, session store, lock or service, so neither can harm the other. The installed app's name is
// `xyz.nexus.desktop`. Nothing here writes in its folders, and only the copy of its sessions (./carry) reads there.

export const APP_ID = 'xyz.nexus.desktop-electron'
/** The installed Nexus app's. */
export const INSTALLED_ID = 'xyz.nexus.desktop'

/**
 * The engine's own folder: its sessions, token and locks. Never the config folder, which holds the sign-in: agents work
 * in here, so the two must be apart for the config folder to be closed to them.
 */
export function dataDir(): string {
  if (process.env.NEXUS_DESKTOP_DATA_DIR) return process.env.NEXUS_DESKTOP_DATA_DIR
  const home = homedir()
  switch (process.platform) {
    case 'darwin':
      return join(home, 'Library', 'Application Support', `${APP_ID}.engine`)
    case 'win32':
      return join(process.env.LOCALAPPDATA ?? join(home, 'AppData', 'Local'), `${APP_ID}.engine`)
    default:
      return join(process.env.XDG_DATA_HOME && isAbsolute(process.env.XDG_DATA_HOME) ? process.env.XDG_DATA_HOME : join(home, '.local', 'share'), APP_ID)
  }
}

export function configDir(): string {
  const home = homedir()
  switch (process.platform) {
    case 'darwin':
      return join(home, 'Library', 'Application Support', APP_ID)
    case 'win32':
      return join(process.env.APPDATA ?? join(home, 'AppData', 'Roaming'), APP_ID)
    default:
      return join(process.env.XDG_CONFIG_HOME && isAbsolute(process.env.XDG_CONFIG_HOME) ? process.env.XDG_CONFIG_HOME : join(home, '.config'), APP_ID)
  }
}

let inPlace = false
/** This build took the place of the installed Nexus app. Said once, before anything reads a sign-in. */
export const tookPlace = (yes: boolean) => void (inPlace = yes)
export const isInPlace = () => inPlace
/**
 * A file that main sealed (./sealed.ts). On a Mac the app beside the installed one and the one in its place have two keys
 * (src/main/names.ts) and one folder, so each has files of its own: none opens, or sets aside, the other's.
 */
export const sealedFile = (name: string) => join(configDir(), `${name}${inPlace && process.platform === 'darwin' ? '-in-place' : ''}.bin`)

/** The agent sandbox, as the engine reads it (crates/nexus-desktop-core/src/agent_sandbox.rs). Off unless the person turned it on. */
export const sandboxOn = (env: NodeJS.ProcessEnv = process.env) => ['on', '1', 'true'].includes(env.NEXUS_DESKTOP_AGENT_SANDBOX?.trim().toLowerCase() ?? '')

/**
 * What the agent sandbox closes, beside what the engine closes itself: the folder with the sign-in and the plans'
 * approvals, and Electron's own, with the cookies of the Browser. No agent works in either: the engine refuses to
 * start when one of them holds its data, worktrees or reviews.
 */
export function closedToAgents(env: NodeJS.ProcessEnv = process.env): string[] {
  const closed = [configDir(), env.NEXUS_ELECTRON_USER_DATA].filter((folder) => !!folder) as string[]
  // Linux keeps the sign-in in a file, unless the person chose the keyring. Then the way to it is closed as well.
  const keyring = process.platform === 'linux' && env.NEXUS_DESKTOP_KEYCHAIN === 'os'
  return [...closed.flatMap((folder) => ['--close', folder]), ...(keyring ? ['--secret-service'] : [])]
}

/**
 * Where the installed Nexus app keeps its sessions. A home that was chosen for this app, as every test does, has none
 * unless it is named too: a test never reads the person's own.
 */
export function installedDataDir(env: NodeJS.ProcessEnv = process.env, platform = process.platform, home = homedir()): string | null {
  if (env.NEXUS_CARRY_FROM !== undefined) return env.NEXUS_CARRY_FROM || null
  if (env.NEXUS_DESKTOP_DATA_DIR) return null
  const name = INSTALLED_ID
  if (platform === 'darwin') return join(home, 'Library', 'Application Support', name)
  if (platform === 'win32') return join(env.APPDATA ?? join(home, 'AppData', 'Roaming'), name)
  return join(env.XDG_DATA_HOME && isAbsolute(env.XDG_DATA_HOME) ? env.XDG_DATA_HOME : join(home, '.local', 'share'), name)
}

/**
 * Whether the installed Nexus app can still be opened on this computer: its program is in one of its places, on the
 * PATH, or where its menu entry says. A place that cannot be looked at counts as yes. A build that took its place lies
 * there under the same name, and is not it.
 */
export function installedAppThere(env: NodeJS.ProcessEnv = process.env, platform = process.platform, home = homedir()): boolean {
  const program = 'nexus-desktop-gpui'
  if (platform === 'darwin') return ['/Applications', join(home, 'Applications')].some((folder) => mayBeThere(join(folder, 'Nexus.app/Contents/MacOS', program)))
  if (platform === 'win32') return ['Nexus', 'Nexus GPUI'].some((name) => mayBeThere(join(env.LOCALAPPDATA ?? join(home, 'AppData', 'Local'), 'Programs', name, `${program}.exe`)))
  const data = env.XDG_DATA_HOME && isAbsolute(env.XDG_DATA_HOME) ? env.XDG_DATA_HOME : join(home, '.local', 'share')
  const folders = [join(data, program), join(home, '.local/share', program), join(home, '.local/bin'), '/opt/nexus-desktop', '/usr/bin', '/usr/local/bin', ...(env.PATH ?? '').split(':').filter(isAbsolute)]
  return folders.some((folder) => mayBeThere(join(folder, program))) || mayBeThere(join(data, 'applications', `${program}.desktop`), (entry) => {
    // Exec=env NEXUS_DESKTOP_APP_ID=… "<folder>/nexus-desktop-gpui" %u
    const named = /^Exec=.*"([^"]+)"/m.exec(readFileSync(entry, 'utf8'))?.[1]
    return !named || !isAbsolute(named) || mayBeThere(named)
  })
}
function mayBeThere(path: string, and: (path: string) => boolean = (program) => !isThisApp(program)): boolean {
  try {
    lstatSync(path)
    return and(path)
  } catch (error) {
    return !['ENOENT', 'ENOTDIR'].includes((error as NodeJS.ErrnoException).code ?? '')
  }
}

/** By what lies beside the program: on a Mac `Contents/MacOS/x`, on Linux a starter beside the AppImage (docs/RELEASE.md). */
export function isThisApp(program: string): boolean {
  const folder = dirname(realpathSync(program))
  return [join(folder, '..', 'Resources', 'app.asar'), join(folder, 'resources', 'app.asar'), join(folder, 'Nexus.AppImage')].some((path) => existsSync(path))
}

/** What a socket's path may take, in bytes: a Mac stops at 103, Linux at 107. */
const socketRoom = () => (process.platform === 'darwin' ? 103 : 107)

/**
 * Beside the data, or in the system's folder for this person's running programs. A data folder with a long name would
 * not fit into a socket's path: then it goes to a short place of its own, kept private (`privateFolder`).
 */
export function socketPath(data = dataDir()): string {
  const fits = (path: string) => Buffer.byteLength(path) <= socketRoom()
  const runtime = process.env.XDG_RUNTIME_DIR
  if (process.platform !== 'darwin' && runtime && isAbsolute(runtime)) {
    try {
      const path = join(runtime, APP_ID, 'service.sock')
      if (statSync(runtime).isDirectory() && fits(path)) return path
    } catch {}
  }
  const path = join(data, 'run', 'service.sock')
  // Windows listens on a port and has no socket.
  if (process.platform === 'win32' || fits(path)) return path
  const name = join(`nexus-electron-${process.getuid!()}-${createHash('sha256').update(data).digest('hex').slice(0, 8)}`, 'service.sock')
  const short = join(tmpdir(), name)
  return fits(short) ? short : join('/tmp', name)
}

/** A folder that only this person can enter: a socket in a shared folder for temporary files must be in one. */
export function privateFolder(path: string): boolean {
  if (process.platform === 'win32') return true
  try {
    const found = lstatSync(path)
    if (!found.isDirectory() || found.uid !== process.getuid!()) return false
    if (found.mode & 0o077) chmodSync(path, 0o700)
    return true
  } catch {
    return false
  }
}

/** Where sessions work. The installed app cleans up its own `~/nexus-worktrees` by its own rules, so ours are elsewhere. */
export const workFolders = () => ({ worktrees: join(homedir(), 'nexus-electron', 'worktrees'), reviews: join(homedir(), 'nexus-electron', 'reviews') })

export const servicePaths = (data = dataDir()) => ({
  data,
  socket: socketPath(data),
  /** Windows only: the service listens on a loopback port there, and writes it here (crates/nexus-host/src/local.rs). */
  port: join(data, 'run', 'host.port'),
  token: join(data, 'token'),
  hostLock: join(data, 'run', 'host.lock'),
  storeLock: join(data, 'run', 'workbench.lock'),
  log: join(data, 'service.log'),
})

/** Where the running service listens: an address, and the socket's file where there is one. Null: it does not say yet. */
export function serviceAddress(p = servicePaths(), platform = process.platform): { url: string; socket?: string } | null {
  if (platform !== 'win32') return existsSync(p.socket) ? { url: 'ws://localhost/', socket: p.socket } : null
  try {
    const port = Number(readFileSync(p.port, 'utf8').trim())
    return Number.isInteger(port) && port > 0 && port < 65536 ? { url: `ws://127.0.0.1:${port}/` } : null
  } catch {
    return null
  }
}

/**
 * The installed Nexus app's program. It holds the engine too, and runs it in the home we name. Only a build with no
 * engine of its own needs it (macOS and Windows: Nexus publishes the engine alone for Linux only).
 */
export function installedGpuiBinary(): string | null {
  const env = process.env.NEXUS_SERVICE_BINARY
  if (env && existsSync(env)) return env
  const home = homedir()
  const candidates =
    process.platform === 'darwin'
      ? ['/Applications/Nexus.app/Contents/MacOS/nexus-desktop-gpui', join(home, 'Applications/Nexus.app/Contents/MacOS/nexus-desktop-gpui')]
      : process.platform === 'linux'
        ? [join(home, '.local/share/nexus-desktop-gpui/nexus-desktop-gpui'), '/opt/nexus-desktop/nexus-desktop-gpui', join(home, '.local/bin/nexus-desktop-gpui'), '/usr/bin/nexus-desktop-gpui']
        : process.platform === 'win32'
          ? [join(process.env.LOCALAPPDATA ?? join(home, 'AppData', 'Local'), 'Programs', 'Nexus', 'nexus-desktop-gpui.exe')]
          : []
  return candidates.find((p) => existsSync(p) && !isThisApp(p)) ?? null
}
