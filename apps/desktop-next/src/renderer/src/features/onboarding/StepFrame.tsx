import { Frame, type FrameProps } from '@/features/stage'
import { readBegin } from '@/features/home'
import { navigate } from '@/models/navigation'
import { useLists } from '@/models/sessions'
import { setSetupLeft, useSettings } from '@/models/settings'
import { GETS_STARTED } from '@shared/nexus-agent/words'
import { nexusCanFind } from './finds'
import { goTo, stepsNow } from './state'
import { after, before, NAMES, type Step, STEPS } from './steps'

/** Somebody new lands in a session with Nexus, which looks for work in what they connected. Else New session is there. */
export function finish() {
  const opens = () => goTo('done')
  if (!nexusCanFind() || useLists.getState().sessions.size) return (opens(), navigate('home', {}))
  void readBegin()
    .then(({ begin }) => begin({ text: GETS_STARTED, server: 'nexus', chat: true }, { way: 'nexus', draft: 'bot:nexus', words: GETS_STARTED }))
    .catch(() => navigate('home', {}))
    .then(opens)
}
export const settled = (step: Step) => setSetupLeft(useSettings.getState().setupLeft.filter((one) => one !== step))
export const later = (step: Step) => setSetupLeft([...new Set([...useSettings.getState().setupLeft, step])])
export function on(step: Step) {
  const next = after(stepsNow(), step)
  if (next === 'done') finish()
  else goTo(next)
}

/** What each step has the same: its place, the way back, and going on without it. Its title says it all, with no line
 *  under it. `back`: where the first one goes.
 *  `done`: there is nothing left to skip. */
export function StepFrame({ step, back, done, ...rest }: { step: Step; done?: boolean } & Omit<FrameProps, 'at' | 'children' | 'skip' | 'steps'>) {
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
