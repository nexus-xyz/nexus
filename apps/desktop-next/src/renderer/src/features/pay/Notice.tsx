import { useQuery } from '@tanstack/react-query'
import { useAccess } from '@/models/access'
import { part } from '@/models/registry'
import { useSessionRow } from '@/models/sessions'
import { call } from '@/services/platform'

const Pay = part(() => import('./Pay').then((m) => m.Pay))
const BudgetLine = part(() => import('./stopped').then((m) => m.BudgetLine))

/** Over the message box of a chat, and of a session whose agent Nexus bills: what stops, and what to do. */
export function SessionPay({ session }: { session: string }) {
  const billed = useBilled(session)
  const budget = useBudgetStop(billed)
  if (!billed) return null
  return budget ? <BudgetLine {...budget} /> : <Pay />
}

/** Whether Nexus bills the calls of this session, so its money and limits are the organization's. */
export function useBilled(session: string): boolean {
  const row = useSessionRow(session)
  const access = useAccess()
  const routes = useQuery({ queryKey: ['agents-access'], queryFn: () => call('agents.access'), enabled: access.signedIn && row?.kind === 'code' })
  return !!row && (row.kind === 'chat' || routes.data?.agents.find((one) => one.agent === row.agent)?.route === 'gateway')
}

/** The organization's budget when nothing is left of it: it blocks sending. */
export function useBudgetStop(billed: boolean): { org: string; resumes?: string } | undefined {
  const access = useAccess()
  const spend = useQuery({ queryKey: ['usage', 'spend'], queryFn: () => call('usage.spend'), enabled: billed && access.signedIn, refetchInterval: 60_000, retry: false }).data
  if (!billed || !spend || spend.budgetUsd === null || (spend.remainingUsd ?? 1) > 0) return undefined
  const resumes = spend.resetsAt ? new Date(spend.resetsAt).toLocaleDateString('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' }) : undefined
  return { org: access.orgName || 'Your organization', resumes }
}
