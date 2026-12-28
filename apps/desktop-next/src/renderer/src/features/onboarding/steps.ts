import type { AuthState, DesktopPrefs } from '@shared/contract'

/** After the first card: the person's subscriptions, GitHub, and where the first session works. */
export const STEPS = ['plan', 'github', 'project'] as const
export type Step = (typeof STEPS)[number]
export const NAMES: Record<Step, string> = { plan: 'Subscriptions', github: 'GitHub', project: 'Project' }

/** Which of them this person gets. Without an account their own git does what GitHub's step is for; in a browser there are
 *  no agents of a computer to sign in to. */
export const stepsFor = ({ account, computer }: { account: boolean; computer: boolean }): Step[] => STEPS.filter((step) => (step === 'plan' ? computer : step === 'github' ? account : true))

/** What to save when nothing is saved yet. Undefined: nothing. */
export function firstRun(saved: DesktopPrefs['onboarding'], auth: AuthState, sawSignedOut: boolean): 'plan' | 'done' | undefined {
  const inside = auth.status === 'signed-in' || (auth.status === 'signed-out' && !!auth.none)
  if (saved !== null || !inside) return undefined
  return sawSignedOut ? 'plan' : 'done'
}
/** The step to show for the one that was saved: another one may be gone since, with the account. */
export const at = (steps: readonly Step[], saved: Step): Step => steps.find((one) => STEPS.indexOf(one) >= STEPS.indexOf(saved)) ?? 'project'
export const after = (steps: readonly Step[], step: Step): Step | 'done' => steps[steps.indexOf(step) + 1] ?? 'done'
export const before = (steps: readonly Step[], step: Step): Step | undefined => steps[steps.indexOf(step) - 1]
/** What "Set up later" leaves for the sidebar. */
export const owed = (steps: readonly Step[], step: Step, saved: readonly string[]) => [...new Set([...saved, ...steps.slice(steps.indexOf(step))])]
