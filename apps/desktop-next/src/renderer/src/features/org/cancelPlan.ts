import type { Billing } from '@shared/rest/billing'

/** Cancel shows where Nexus can cancel the plan itself, and only when nothing already waits for the period's end. */
export const canCancel = ({ cancels, live }: Billing) => !!cancels && !!live && !live.ends && !live.pending

/** What the person agrees to, with the day from the preview. */
export const cancelWords = (who: NonNullable<Billing['cancels']>, on: string) =>
  who === 'personal'
    ? `Your plan ends on ${on}. Your included usage stays until then.`
    : `Your plan ends on ${on}. Nothing is charged or refunded. Your seats and included usage stay until then. After that, the organization is on Free.`
