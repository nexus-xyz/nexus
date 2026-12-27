import { readFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { isAbsolute, join } from 'node:path'

// The one choice of today's app (nexus-desktop-gpui) that this app takes over: whether errors are sent without asking.
// Nothing here writes in its folder. The file and the key: nexus: crates/nexus-desktop-services/src/paths.rs
// (`app_settings_file`, `error_reports`).

function settingsFile(env: NodeJS.ProcessEnv, platform: NodeJS.Platform, home: string): string {
  const folder =
    platform === 'darwin'
      ? join(home, 'Library', 'Application Support')
      : platform === 'win32'
        ? (env.APPDATA ?? join(home, 'AppData', 'Roaming'))
        : env.XDG_CONFIG_HOME && isAbsolute(env.XDG_CONFIG_HOME)
          ? env.XDG_CONFIG_HOME
          : join(home, '.config')
  return join(folder, 'nexus-desktop-gpui', 'settings.json')
}

/** Null: the person chose nothing there, or it cannot be read. */
export async function earlierReports(env: NodeJS.ProcessEnv = process.env, platform = process.platform, home = homedir()): Promise<boolean | null> {
  try {
    const { errorReports } = JSON.parse(await readFile(settingsFile(env, platform, home), 'utf8')) as { errorReports?: unknown }
    return typeof errorReports === 'boolean' ? errorReports : null
  } catch {
    return null
  }
}
