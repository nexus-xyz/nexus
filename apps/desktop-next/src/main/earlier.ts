import { app } from 'electron'
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { isAbsolute, join } from 'node:path'
import type { DesktopPrefs, EarlierLook } from '@shared/contract'
import type { MainToHost } from '@shared/ipc'
import { isShortcut } from '@shared/shortcut'
import { log } from './log'
import { prefs, setPrefs } from './prefs'

// What a build that took the older Nexus app's place finds of it, and that is main's to read (docs/ARCHITECTURE.md,
// "Taking the older app's place"): how that app was set up on this computer, and its items in the credential store.

type Obj = Record<string, unknown>
const obj = (value: unknown): Obj => (typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Obj) : {})
function json(path: string): Obj {
  try {
    return obj(JSON.parse(readFileSync(path, 'utf8')))
  } catch {
    return {}
  }
}
const base = () => process.env.NEXUS_CARRY_CONFIG ?? app.getPath('appData')

/** That app's words for keys: `Alt+Space`, `cmd+shift+KeyN`. */
export function shortcutOf(value: unknown): string | null {
  if (typeof value !== 'string') return null
  const names: Record<string, string> = { ctrl: 'Control', control: 'Control', alt: 'Alt', option: 'Alt', shift: 'Shift', cmd: 'Command', command: 'Command', super: process.platform === 'darwin' ? 'Command' : 'Super', meta: process.platform === 'darwin' ? 'Command' : 'Super', cmdorctrl: 'CommandOrControl', commandorcontrol: 'CommandOrControl' }
  const parts = value.split('+').map((part) => part.trim())
  const key = (parts.pop() ?? '').replace(/^(Key|Digit|Arrow)(?=.)/, '')
  const all = [...parts.map((part) => names[part.toLowerCase()] ?? part), key.length === 1 ? key.toUpperCase() : key].join('+')
  return isShortcut(all) ? all : null
}

/** Its settings as ours. `shared` is the file it has in common with older Nexus apps, `own` its own. */
export function prefsFrom(shared: Obj, own: Obj, version: string, usual: DesktopPrefs): Partial<DesktopPrefs> {
  const flag = (value: unknown, otherwise: boolean) => (typeof value === 'boolean' ? value : otherwise)
  const rules = obj(shared.notificationRules)
  const awake = obj(shared.keepAwakeOptions)
  const paused = rules.pausedUntil
  return {
    // It had Option+Space unless the person chose another.
    shortcut: shared.shortcut === undefined || shared.shortcut === null || shared.shortcut === '' ? 'Alt+Space' : shortcutOf(shared.shortcut),
    openAtLogin: flag(shared.launchAtLogin, usual.openAtLogin),
    startHidden: flag(shared.menuBarOnly, usual.startHidden),
    keepAwake: flag(shared.keepAwake, usual.keepAwake),
    keepDisplayOn: flag(awake.display, usual.keepDisplayOn),
    keepAwakeRemote: flag(shared.keepAwakeRemoteControl, usual.keepAwakeRemote),
    keepAgents: flag(shared.keepAgentsRunning, usual.keepAgents),
    notify: {
      ...usual.notify,
      sessions: flag(shared.sessionNotifications, usual.notify.sessions),
      servers: flag(rules.servers, usual.notify.servers),
      needsYou: flag(rules.needsYou, usual.notify.needsYou),
      finished: flag(rules.finished, usual.notify.finished),
      failed: flag(rules.errors, usual.notify.failed),
      pull: rules.pullRequests === 'every' || rules.pullRequests === 'off' ? rules.pullRequests : usual.notify.pull,
      // Its "until I resume" is a number that no date has.
      pausedUntil: typeof paused === 'number' ? Math.min(paused, 8.64e15) : null,
    },
    updates: {
      automatic: flag(own.automaticUpdates, usual.updates.automatic),
      channel: own.updateChannel === 'beta' || own.updateChannel === 'stable' ? own.updateChannel : version.includes('-') ? 'beta' : 'stable',
    },
    // They know the app: no first steps.
    onboarding: 'done',
  }
}

/** How that app looked. The page has these in its own storage and takes them once. */
export function lookFrom(own: Obj): EarlierLook {
  const zoom = typeof own.zoom === 'number' && own.zoom >= 0.5 && own.zoom <= 2 ? own.zoom : undefined
  return {
    ...((own.theme === 'light' || own.theme === 'dark') && { theme: own.theme }),
    ...(zoom && { zoom }),
    ...(typeof own.reduceMotion === 'boolean' && { reduceMotion: own.reduceMotion }),
    ...(typeof own.pinPrompt === 'boolean' && { pinPrompt: own.pinPrompt }),
    ...(typeof own.sidebarTeam === 'boolean' && { team: own.sidebarTeam }),
  }
}

const lookFile = () => join(app.getPath('userData'), 'earlier-look.json')

/** Once, before anything reads the settings. Somebody who used this app beside the older one keeps what they set here. */
export function takeEarlierPrefs() {
  const mark = join(app.getPath('userData'), 'earlier-prefs')
  if (existsSync(mark)) return
  const known = existsSync(join(app.getPath('userData'), 'desktop.json'))
  const shared = json(join(base(), 'xyz.nexus.desktop', 'settings.json'))
  const own = json(join(base(), 'nexus-desktop-gpui', 'settings.json'))
  try {
    if (Object.keys(shared).length + Object.keys(own).length > 0) {
      const all = prefsFrom(shared, own, app.getVersion(), prefs())
      setPrefs(known ? { updates: all.updates } : all)
      if (!known) writeFileSync(lookFile(), JSON.stringify(lookFrom(own)), { mode: 0o600 })
    } else if (app.getVersion().includes('-')) setPrefs({ updates: { ...prefs().updates, channel: 'beta' } })
    dropLoginItem()
    writeFileSync(mark, '')
  } catch (error) {
    log('warn', `the older app's settings: ${(error as Error).message}`)
  }
}
export function takeEarlierLook(): EarlierLook | null {
  if (!existsSync(lookFile())) return null
  const look = json(lookFile()) as EarlierLook
  rmSync(lookFile(), { force: true })
  return look
}

/**
 * That app's own way to open at login, by its name (its prefs.rs): it would open this one a second time each day. Ours
 * is made from the setting that came over (./login.ts). On Windows both use one place, and the installer writes it.
 */
function dropLoginItem() {
  if (process.env.NEXUS_CARRY_CONFIG !== undefined) return
  if (process.platform === 'darwin') rmSync(join(homedir(), 'Library', 'LaunchAgents', 'Nexus.plist'), { force: true })
  if (process.platform === 'linux') rmSync(join(process.env.XDG_CONFIG_HOME && isAbsolute(process.env.XDG_CONFIG_HOME) ? process.env.XDG_CONFIG_HOME : join(homedir(), '.config'), 'autostart', 'Nexus.desktop'), { force: true })
}

/** Its names in the credential store (its keychain.rs). */
const SERVICE = process.platform === 'darwin' ? 'xyz.nexus.desktop-gpui' : 'xyz.nexus.desktop'

/** One item. It is read, and stays where it is: that app may come back. */
export async function oldSecret(account: string, allowed: boolean): Promise<string | null> {
  // Another build has another name: the Mac would ask for the person's password.
  if (!allowed) return null
  try {
    const { AsyncEntry } = await import('@napi-rs/keyring')
    return (await new AsyncEntry(process.env.NEXUS_CARRY_SERVICE ?? SERVICE, account).getPassword()) ?? null
  } catch (error) {
    log('info', `an item of the older app was not read: ${(error as Error).message.split('\n')[0]}`)
    return null
  }
}
export const answerOldSecret = async (id: number, account: string, allowed: boolean): Promise<MainToHost> => ({ kind: 'old-secret', id, text: await oldSecret(account, allowed) })
