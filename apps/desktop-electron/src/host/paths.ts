import { join, isAbsolute } from 'node:path'
import { existsSync, statSync } from 'node:fs'
import { homedir } from 'node:os'

// The same folders as the GPUI app (crates/nexus-workbench/src/accounts.rs `desktop_data_dir`,
// crates/nexus-desktop-core/src/service.rs `socket()`), so both apps share one session store and one service.

export const APP_ID = 'xyz.nexus.desktop'

export function dataDir(): string {
  if (process.env.NEXUS_DESKTOP_DATA_DIR) return process.env.NEXUS_DESKTOP_DATA_DIR
  const home = homedir()
  switch (process.platform) {
    case 'darwin':
      return join(home, 'Library', 'Application Support', APP_ID)
    case 'win32':
      return join(process.env.APPDATA ?? join(home, 'AppData', 'Roaming'), APP_ID)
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

export function socketPath(data = dataDir()): string {
  const runtime = process.env.XDG_RUNTIME_DIR
  if (process.platform !== 'darwin' && runtime && isAbsolute(runtime)) {
    try {
      if (statSync(runtime).isDirectory()) return join(runtime, APP_ID, 'service.sock')
    } catch {}
  }
  return join(data, 'run', 'service.sock')
}

export const servicePaths = (data = dataDir()) => ({
  data,
  socket: socketPath(data),
  token: join(data, 'token'),
  hostLock: join(data, 'run', 'host.lock'),
  storeLock: join(data, 'run', 'workbench.lock'),
  log: join(data, 'service.log'),
})

/** The installed GPUI app's binary, which runs the service with every desktop feature (hooks, plan usage, secrets). */
export function installedGpuiBinary(): string | null {
  const env = process.env.NEXUS_SERVICE_BINARY
  if (env && existsSync(env)) return env
  const home = homedir()
  const candidates =
    process.platform === 'darwin'
      ? ['/Applications/Nexus.app/Contents/MacOS/nexus-desktop-gpui', join(home, 'Applications/Nexus.app/Contents/MacOS/nexus-desktop-gpui')]
      : process.platform === 'linux'
        ? [join(home, '.local/bin/nexus-desktop-gpui'), '/usr/bin/nexus-desktop-gpui', '/opt/nexus/nexus-desktop-gpui', join(home, '.local/share/nexus/nexus-desktop-gpui')]
        : []
  return candidates.find((p) => existsSync(p)) ?? null
}
