import { powerMonitor, powerSaveBlocker } from 'electron'
import type { SessionNews } from '@shared/news'
import { holdsAwake, localAtWork, onNews, sessions } from './news'
import { onPrefs, prefs } from './prefs'
import { onRemoteOn, remoteOn } from './remoteOn'

// The computer does not fall asleep by itself while its agents work. The screen may still turn off unless the person
// asked for it to stay on, and closing the lid still sleeps.
//
// Remote control has its own rule, as in the GPUI app (crates/nexus-desktop-keep-awake): while it is on, any agent turn
// here holds the computer, also with "keep awake" off, so a phone's turn is not cut by idle sleep. "Keep this computer
// awake while Remote control is on" holds it the whole time; on a laptop only while on power.

/** Whether Remote control holds the computer now. */
export const remoteHolds = (all: readonly SessionNews[], on: boolean, setting: boolean, onPower: boolean) => on && ((setting && onPower) || localAtWork(all).length > 0)

let held: { id: number; display: boolean } | null = null

function update() {
  const { keepAwake, keepAwakeSessions, keepDisplayOn, keepAwakeRemote } = prefs()
  const wanted = holdsAwake(sessions(), keepAwake, keepAwakeSessions) || remoteHolds(sessions(), remoteOn(), keepAwakeRemote, !powerMonitor.isOnBatteryPower())
  if (wanted === (held !== null) && (held === null || held.display === keepDisplayOn)) return
  if (held) powerSaveBlocker.stop(held.id)
  held = wanted ? { id: powerSaveBlocker.start(keepDisplayOn ? 'prevent-display-sleep' : 'prevent-app-suspension'), display: keepDisplayOn } : null
}

export function startAwake() {
  onNews(update)
  onPrefs(update)
  onRemoteOn(update)
  powerMonitor.on('on-ac', update)
  powerMonitor.on('on-battery', update)
}
