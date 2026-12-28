import { powerSaveBlocker } from 'electron'
import { holdsAwake, onNews, sessions } from './news'
import { onPrefs, prefs } from './prefs'

// The computer does not fall asleep by itself while its agents work. The screen may still turn off unless the person
// asked for it to stay on, and closing the lid still sleeps.

let held: { id: number; display: boolean } | null = null

function update() {
  const { keepAwake, keepAwakeSessions, keepDisplayOn } = prefs()
  const wanted = holdsAwake(sessions(), keepAwake, keepAwakeSessions)
  if (wanted === (held !== null) && (held === null || held.display === keepDisplayOn)) return
  if (held) powerSaveBlocker.stop(held.id)
  held = wanted ? { id: powerSaveBlocker.start(keepDisplayOn ? 'prevent-display-sleep' : 'prevent-app-suspension'), display: keepDisplayOn } : null
}

export function startAwake() {
  onNews(update)
  onPrefs(update)
}
