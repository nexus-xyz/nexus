import { readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { isAbsolute, join, relative } from 'node:path'
import { configDir, workFolders } from './paths'
import { uiUrlFor } from '@shared/webUrl'

// Two files in the shape of the Nexus app's settings.json (crates/nexus-desktop-core/src/settings.rs). This app only
// reads them.
// - `engine/settings.json` is the engine's. Every change goes through it: it started with `--settings` and changes one
//   setting at a time. Its folder is its own, apart from our sign-in: on Linux the engine keeps secrets beside this file.
// - `settings.json` is what a person wrote by hand, such as another server. What the engine has saved wins.

export type DesktopSettings = { gatewayUrl?: string; uiUrl?: string; org?: string; keepAgentsRunning?: boolean; [k: string]: unknown }

export const settingsPath = () => join(configDir(), 'engine', 'settings.json')
export const ownSettingsPath = () => join(configDir(), 'settings.json')

function read(path: string): DesktopSettings {
  try {
    return JSON.parse(readFileSync(path, 'utf8')) as DesktopSettings
  } catch {
    return {}
  }
}
export const readSettings = (): DesktopSettings => ({ ...read(ownSettingsPath()), ...read(settingsPath()) })

/** Where sessions work: the folders the person chose, else ours. The engine's command line wins over its settings, so it
 *  gets the chosen ones there too. */
export function foldersNow(settings = readSettings()): { worktrees: string; reviews: string } {
  const ours = workFolders()
  const chosen = (path: unknown, usual: string) => (typeof path === 'string' && isAbsolute(path.trim()) && !isInstalledApps(path.trim()) ? path.trim() : usual)
  return { worktrees: chosen(settings.worktreesDir, ours.worktrees), reviews: chosen(settings.reviewsDir, ours.reviews) }
}

/** The installed app's own folders: both apps would clean up in there, each by its own rules. */
const isInstalledApps = (path: string) => ['nexus-worktrees', 'nexus-reviews'].some((name) => !relative(join(homedir(), name), path).startsWith('..') && !isAbsolute(relative(join(homedir(), name), path)))

const LEGACY: Record<string, string> = { 'https://api.nexus.xyz': 'https://api.nexus.inc' }

export function gatewayUrl(settings = readSettings()): string {
  const raw = (settings.gatewayUrl as string | undefined) || process.env.NEXUS_URL || 'https://api.nexus.inc'
  const trimmed = raw.replace(/\/+$/, '')
  return LEGACY[trimmed] ?? trimmed
}

/** What an administrator presets for every Nexus client on the machine (`ManagedConfig` in GPUI). */
function managedUiUrl(): string | undefined {
  const path =
    process.env.NEXUS_MANAGED_CONFIG ??
    (process.platform === 'darwin'
      ? '/Library/Application Support/Nexus/managed.json'
      : process.platform === 'win32'
        ? join(process.env.ProgramData ?? 'C:\\ProgramData', 'Nexus', 'managed.json')
        : '/etc/nexus/managed.json')
  try {
    const value = (JSON.parse(readFileSync(path, 'utf8')) as { uiUrl?: unknown }).uiUrl
    return typeof value === 'string' && value ? value : undefined
  } catch {
    return undefined
  }
}

export function uiUrl(settings = readSettings()): string {
  return uiUrlFor(gatewayUrl(settings), { managed: managedUiUrl(), saved: settings.uiUrl, env: process.env })
}
