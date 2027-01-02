import { app } from 'electron'
import { readFileSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { DesktopPrefs, NotifyPrefs, PrefsChange } from '@shared/contract'
import { isShortcut } from '@shared/shortcut'
import { log } from './log'

// `desktop.json` in the app's folder. A field that is missing or wrong gets its usual value, one by one.

export const USUAL: DesktopPrefs = {
  // The installed Nexus app has one already, and a shortcut works in one app only: the person turns ours on.
  shortcut: null,
  openAtLogin: false,
  startHidden: false,
  keepAwake: true,
  keepAwakeSessions: {},
  keepDisplayOn: false,
  keepAwakeRemote: false,
  keepAgents: false,
  openServers: false,
  notify: { sessions: true, servers: true, bots: true, needsYou: true, finished: true, failed: true, pull: 'untaken', pausedUntil: null, muted: [] },
  updates: { automatic: true, channel: 'stable' },
  onboarding: null,
  panel: null,
}
const MAX_MUTED = 50
const MAX_CHOICES = 200

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value)
const flag = (value: unknown, usual: boolean) => (typeof value === 'boolean' ? value : usual)
const size = (value: unknown): value is { width: number; height: number } => isObject(value) && [value.width, value.height].every((one) => Number.isInteger(one) && (one as number) >= 320 && (one as number) <= 2000)

/** What a file or a page gave, made whole. */
export function readPrefs(value: unknown, usual: DesktopPrefs = USUAL): DesktopPrefs {
  const v = isObject(value) ? value : {}
  const notify: Partial<Record<keyof NotifyPrefs, unknown>> = isObject(v.notify) ? v.notify : {}
  const updates: Partial<Record<'automatic' | 'channel', unknown>> = isObject(v.updates) ? v.updates : {}
  return {
    shortcut: v.shortcut === null || isShortcut(v.shortcut) ? v.shortcut : usual.shortcut,
    openAtLogin: flag(v.openAtLogin, usual.openAtLogin),
    startHidden: flag(v.startHidden, usual.startHidden),
    keepAwake: flag(v.keepAwake, usual.keepAwake),
    keepAwakeSessions: isObject(v.keepAwakeSessions)
      ? Object.fromEntries(Object.entries(v.keepAwakeSessions).filter((one): one is [string, 'always' | 'never'] => one[0].length < 200 && (one[1] === 'always' || one[1] === 'never')).slice(-MAX_CHOICES))
      : usual.keepAwakeSessions,
    keepDisplayOn: flag(v.keepDisplayOn, usual.keepDisplayOn),
    keepAwakeRemote: flag(v.keepAwakeRemote, usual.keepAwakeRemote),
    keepAgents: flag(v.keepAgents, usual.keepAgents),
    openServers: flag(v.openServers, usual.openServers),
    notify: {
      sessions: flag(notify.sessions, usual.notify.sessions),
      servers: flag(notify.servers, usual.notify.servers),
      bots: flag(notify.bots, usual.notify.bots),
      needsYou: flag(notify.needsYou, usual.notify.needsYou),
      finished: flag(notify.finished, usual.notify.finished),
      failed: flag(notify.failed, usual.notify.failed),
      pull: notify.pull === 'untaken' || notify.pull === 'every' || notify.pull === 'off' ? notify.pull : usual.notify.pull,
      pausedUntil: notify.pausedUntil === null || Number.isFinite(notify.pausedUntil) ? (notify.pausedUntil as number | null) : usual.notify.pausedUntil,
      muted: Array.isArray(notify.muted) ? [...new Set(notify.muted.filter((id): id is string => typeof id === 'string' && id.length < 200))].slice(0, MAX_MUTED) : usual.notify.muted,
    },
    updates: {
      automatic: flag(updates.automatic, usual.updates.automatic),
      channel: updates.channel === 'stable' || updates.channel === 'beta' ? updates.channel : usual.updates.channel,
    },
    // Until 12-24 `look` was the first step and `asks` the last, and until 12-28 `project` was.
    onboarding: v.onboarding === 'look' ? 'plan' : v.onboarding === 'asks' || v.onboarding === 'project' ? 'done' : v.onboarding === 'plan' || v.onboarding === 'github' || v.onboarding === 'work' || v.onboarding === 'done' || v.onboarding === null ? v.onboarding : usual.onboarding,
    panel: v.panel === null || size(v.panel) ? v.panel : usual.panel,
  }
}

const file = () => join(app.getPath('userData'), 'desktop.json')
let current: DesktopPrefs | undefined
const listeners = new Set<(prefs: DesktopPrefs, before: DesktopPrefs) => void>()

export function prefs(): DesktopPrefs {
  if (current) return current
  try {
    current = readPrefs(JSON.parse(readFileSync(file(), 'utf8')))
  } catch {
    // The first start, or a broken file.
    current = readPrefs(undefined)
  }
  return current
}

/** Changes what `change` names, saves it and tells everyone. */
export function setPrefs(change: PrefsChange): DesktopPrefs {
  const before = prefs()
  current = readPrefs(change, before)
  try {
    // A crash while writing keeps the old file.
    writeFileSync(`${file()}.new`, JSON.stringify(current, null, 2), { mode: 0o600 })
    renameSync(`${file()}.new`, file())
  } catch (error) {
    log('warn', `the settings were not saved: ${(error as Error).message}`)
  }
  for (const listener of listeners) listener(current, before)
  return current
}
export const onPrefs = (listener: (prefs: DesktopPrefs, before: DesktopPrefs) => void) => void listeners.add(listener)
