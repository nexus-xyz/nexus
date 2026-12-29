// What says that money or a limit stopped a call. Most sessions never show it, so it loads when one does (`late.ts`).
import { StopLine } from './Problem'
import { budgetStop } from './stop'

export { StopLine } from './Problem'
export { stopOf } from './stop'

/** The line for an organization's budget with nothing left. */
export const BudgetLine = ({ org, resumes }: { org: string; resumes?: string }) => <StopLine stop={budgetStop(org, true, 0, resumes)} />
