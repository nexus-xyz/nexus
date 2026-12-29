import type { AuthState, DesktopPrefs } from '@shared/contract'

/** After the first card: the person's subscriptions, GitHub, and where their work is. */
export const STEPS = ['plan', 'github', 'work'] as const
export type Step = (typeof STEPS)[number]
export const NAMES: Record<Step, string> = { plan: 'Subscriptions', github: 'GitHub', work: 'Your work' }

/** Which of them this person gets. Without an account their own git does what GitHub's step is for, and there is no Nexus to find work. `plans`: some plan can be
 *  connected here, which in a browser is for the server to say. */
export const stepsFor = ({ account, plans }: { account: boolean; plans: boolean }): Step[] => STEPS.filter((step) => (step === 'plan' ? plans : account))

/** What to save when nothing is saved yet. Undefined: nothing. */
export function firstRun(saved: DesktopPrefs['onboarding'], auth: AuthState, sawSignedOut: boolean): 'plan' | 'done' | undefined {
  const inside = auth.status === 'signed-in' || (auth.status === 'signed-out' && !!auth.none)
  if (saved !== null || !inside) return undefined
  return sawSignedOut ? 'plan' : 'done'
}
/** The step to show for the one that was saved: that one may be gone since, with the account. */
export const at = (steps: readonly Step[], saved: Step): Step => steps.find((one) => STEPS.indexOf(one) >= STEPS.indexOf(saved)) ?? steps.at(-1) ?? 'plan'
export const after = (steps: readonly Step[], step: Step): Step | 'done' => steps[steps.indexOf(step) + 1] ?? 'done'
export const before = (steps: readonly Step[], step: Step): Step | undefined => steps[steps.indexOf(step) - 1]
/** What "Set up later" leaves for the sidebar. */
export const owed = (steps: readonly Step[], step: Step, saved: readonly string[]) => [...new Set([...saved, ...steps.slice(steps.indexOf(step))])]
/** What "Finish setup" lists: what was put off, is for this person, and is not known to be done. */
export const leftOf = (steps: readonly Step[], saved: readonly string[], done: readonly Step[]) => steps.filter((step) => saved.includes(step) && !done.includes(step))
