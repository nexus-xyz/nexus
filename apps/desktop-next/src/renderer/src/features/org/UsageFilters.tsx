import { useQuery } from '@tanstack/react-query'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { Select } from '@/ui'
import { type CallFilters, useView } from './usageDays'

/** Six filters: two lines of three, or three of two on a phone. */
export const FILTER_GRID = 'grid grid-cols-3 gap-2 @max-[480px]:grid-cols-2 @max-[320px]:grid-cols-1'
/** A select as wide as its place in there. */
export const WIDE = 'w-full min-w-0!'

export const setFilters = (filters: CallFilters) => useView.setState({ filters })

/** One filter of the calls and the agent sessions, in the words Gateway has for its values. */
export function Pick({ by, label, any, options, className }: { by: keyof CallFilters; label: string; any: string; options: readonly { value: string; label: string }[]; className?: string }) {
  const filters = useView((s) => s.filters)
  const picked = filters[by]
  // What a link picked is listed too, also when it is not among them.
  const all = [{ value: 'all', label: any }, ...options, ...(picked && !options.some((one) => one.value === picked) ? [{ value: picked, label: picked }] : [])]
  return <Select className={className} label={label} value={picked ?? 'all'} onValueChange={(value) => setFilters({ ...filters, [by]: value === 'all' ? undefined : value })} options={all} />
}

export function PickTeam({ className }: { className?: string }) {
  const access = useAccess()
  const teams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), enabled: !access.personal })
  if (access.personal) return null
  return <Pick by="team" label="Team" any="Any team" className={className} options={[{ value: 'unassigned', label: 'No team' }, ...(teams.data ?? []).map((t) => ({ value: t.slug, label: t.name }))]} />
}
