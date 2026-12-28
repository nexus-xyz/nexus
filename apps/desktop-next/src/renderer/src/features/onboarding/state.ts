import { standingOf, useAccount } from '@/models/account'
import { setPrefs, useDesktop } from '@/models/desktop'
import { deviceStore } from '@/models/scope'
import { readJson, writeJson } from '@/services/persist'
import { platform } from '@/services/platform'
import { type Step, STEPS, stepsFor } from './steps'

// Which step the person is on. The installed app keeps it with its other settings; a browser keeps it itself, and there
// the steps begin only when somebody asks for them: the website has its own first run.

const KEY = 'onboarding'
const isStep = (value: unknown): value is Step | null => value === null || STEPS.includes(value as Step)
const useHere = deviceStore<{ step: Step | null }>(() => ({ step: readJson<Step | null>(KEY, null, isStep) }))

/** The steps of who is here now. */
export const stepsNow = (): Step[] => stepsFor({ account: standingOf(useAccount.getState().auth) !== 'none', computer: platform().has.localEngine })

export function goTo(step: Step | 'done') {
  if (platform().has.desktop) return void setPrefs({ onboarding: step })
  const at = step === 'done' ? null : step
  useHere.setState({ step: at })
  writeJson(KEY, at)
}

/** Undefined: the app is open. */
export function useStep(): Step | undefined {
  const saved = useDesktop((s) => s.state?.prefs.onboarding)
  const here = useHere((s) => s.step)
  return (saved && saved !== 'done' ? saved : here) ?? undefined
}
