import { standingOf, useAccount } from '@/models/account'
import { useKept } from '@/models/cloudPlans'
import { setPrefs, useDesktop } from '@/models/desktop'
import { deviceStore } from '@/models/scope'
import { readJson, writeJson } from '@/services/persist'
import { call, platform } from '@/services/platform'
import { site } from '@/services/site'
import { keepsLogins } from '@shared/planLogins'
import { type Step, STEPS, stepsFor } from './steps'

// Which step the person is on. The installed app keeps it with its other settings, a browser keeps it itself. That the
// first run is over is with the server too, so no other device begins it again (./onWeb.ts).

/** Two people can use one browser, and the step of one is not the other's. */
const KEY = site ? `onboarding.${site.person}` : 'onboarding'
type Place = Step | 'done' | null
const isPlace = (value: unknown): value is Place => value === null || value === 'done' || STEPS.includes(value as Step)
/** `deciding`: whether this person gets the steps is being asked. */
export const useHere = deviceStore<{ step: Place; deciding: boolean }>(() => ({ step: readJson<Place>(KEY, null, isPlace), deciding: false }))
export function keepHere(step: Step | 'done') {
  useHere.setState({ step, deciding: false })
  writeJson(KEY, step)
}

/** On the website, the plans that the server keeps. While it has not said which, the step is there and waits. */
function plansHere(): boolean {
  if (platform().has.localEngine) return true
  const { view } = useKept.getState()
  if (!view || view.reading) return true
  return !view.signInAgain && Object.values(view.offers).some(keepsLogins)
}
/** The steps of who is here now. */
export const stepsNow = (): Step[] => stepsFor({ account: standingOf(useAccount.getState().auth) !== 'none', plans: plansHere() })

export function goTo(step: Step | 'done') {
  // A service that does not hear it begins the steps again at most on another device.
  if (step === 'done' && useAccount.getState().auth.status === 'signed-in') void call('nexus.introSeen').catch(() => {})
  if (platform().has.desktop) void setPrefs({ onboarding: step })
  else keepHere(step)
}

/** Undefined: the app is open. */
export function useStep(): Step | 'deciding' | undefined {
  const saved = useDesktop((s) => s.state?.prefs.onboarding)
  const { step, deciding } = useHere()
  if (deciding) return 'deciding'
  const now = saved && saved !== 'done' ? saved : step
  return now && now !== 'done' ? now : undefined
}
