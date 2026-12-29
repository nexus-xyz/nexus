import { Frame, type FrameProps } from '@/features/stage'
import { navigate } from '@/models/navigation'
import { setSetupLeft, useSettings } from '@/models/settings'
import { goTo, stepsNow } from './state'
import { after, before, NAMES, type Step, STEPS } from './steps'

export function finish() {
  goTo('done')
  navigate('home', {})
}
export const settled = (step: Step) => setSetupLeft(useSettings.getState().setupLeft.filter((one) => one !== step))
export const later = (step: Step) => setSetupLeft([...new Set([...useSettings.getState().setupLeft, step])])
export function on(step: Step) {
  const next = after(stepsNow(), step)
  if (next === 'done') finish()
  else goTo(next)
}

/** What each step has the same: its place, the way back, and going on without it. `back`: where the first one goes.
 *  `done`: there is nothing left to skip. */
export function StepFrame({ step, back, done, ...rest }: { step: Step; done?: boolean } & Omit<FrameProps, 'at' | 'skip' | 'steps'>) {
  const steps = stepsNow()
  const last = before(steps, step)
  return (
    <Frame
      at={STEPS.indexOf(step) + 1}
      steps={{ names: steps.map((one) => NAMES[one]), now: steps.indexOf(step) }}
      back={last ? { run: () => goTo(last) } : back}
      skip={done ? undefined : { run: () => (later(step), on(step)) }}
      {...rest}
    />
  )
}
