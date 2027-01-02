import type { CloudOff, LocalView } from '@shared/contract'
import { reconnectCore } from '@/services/core'
import { forget, onOtherWindow, readJson, writeJson } from '@/services/persist'
import { call, platform } from '@/services/platform'
import { notify } from './notices'
import { deviceStore, resetScope } from './scope'

/** The engine on this computer, as the host process sees it. */
export const useConnection = deviceStore<LocalView>(() => ({ state: 'starting', error: null }))

export function setLocal(local: LocalView) {
  const { state: was, signInLeft, stillRunning } = useConnection.getState()
  useConnection.setState(local, true)
  // Only a ready engine with no update says that it came. While the connection is down, nothing is known of it.
  if (local.state === 'ready' && !local.update && useUpdateDismissed.getState()) {
    forget(DISMISSED)
    useUpdateDismissed.setState(false, true)
  }
  if (local.state === 'not-allowed') withoutComputer()
  if (local.signInLeft && !signInLeft) notify("You're signed out, but a saved sign-in is still on this computer", { tone: 'error', stays: true, description: "Nexus couldn't remove it. It tries again each time you open Nexus." })
  const still = local.stillRunning
  if (still && still !== stillRunning) notify(still === 1 ? 'An agent of the last account is still running' : `${still} agents of the last account are still running`, { tone: 'error', stays: true, description: `Nexus keeps trying to stop ${still === 1 ? 'it' : 'them'}.` })
  if (local.state === 'ready' && was !== 'ready') reconnectCore()
}

/** Said where a person looks for this computer. */
export const NOT_ALLOWED = "Your organization doesn't allow sessions on this computer."
export const useNotAllowed = () => useConnection((s) => s.state === 'not-allowed')
/** The administrator allows no sessions here: from now on the app is as on the website, with no engine beside it. */
function withoutComputer() {
  const { has } = platform()
  if (!has.localEngine) return
  Object.assign(has, { localEngine: false, folderPicker: false, withoutAccount: false })
  // What was drawn or asked with an engine in mind starts over. It is still the same person.
  resetScope(true)
}

/** Gateway serves cloud sessions live to nobody yet (`off`), or not to the organization of now (`org`). `reads`: this
 *  app then lists them and reads them all the same (src/shared/cloud-read). Without it nothing of them comes. */
export const useCloudOff = deviceStore<{ off: boolean; org: boolean; reads: boolean }>(() => ({ off: false, org: false, reads: false }))
export const takeCloudOff = (why: CloudOff) => useCloudOff.setState({ off: why === 'server', org: why === 'org', reads: !!why })
export const cloudIsOff = () => useCloudOff.getState().off || useCloudOff.getState().org

export const retryLocal = () => call('local.retry')
/** The person's press while an update waits: what works is stopped, and the new version starts. */
export const updateNow = () => call('local.updateNow')

const DISMISSED = 'update-dismissed'
const readDismissed = () => readJson<unknown>(DISMISSED, false) === true
/** The person dismissed the line about the update that waits: in every view and window, until that update came. */
export const useUpdateDismissed = deviceStore<boolean>(readDismissed)
onOtherWindow((key) => key === DISMISSED && useUpdateDismissed.setState(readDismissed(), true))
export function dismissUpdate() {
  writeJson(DISMISSED, true)
  useUpdateDismissed.setState(true, true)
}

export const useLocalReady = () => useConnection((s) => s.state === 'ready')

/** "Take over": the person was asked to quit the other app, and this waits for it. */
export const useTakingOver = deviceStore<{ waiting: boolean }>(() => ({ waiting: false }))

/**
 * Tries the engine every second for a minute, until the other app lets go of this computer's sessions. It does not
 * stop the other app: the person quits it.
 */
export async function takeOver(retry: () => Promise<unknown> = retryLocal, every = 1000, tries = 60) {
  if (useTakingOver.getState().waiting) return
  useTakingOver.setState({ waiting: true })
  try {
    for (let n = 0; n < tries; n++) {
      await retry()
      if (useConnection.getState().state !== 'held-by-gpui') return
      await new Promise((done) => setTimeout(done, every))
    }
  } finally {
    useTakingOver.setState({ waiting: false })
  }
}
