import type { Group, Report } from '@shared/rest/usage'

/** One part of each day's bar, and its colour. */
export interface Part {
  key: string
  label: string
  /** A class with a background. */
  tone: string
}

const TONES = ['bg-chart-1', 'bg-chart-2', 'bg-chart-3', 'bg-chart-4', 'bg-chart-5']
export const REST: Part = { key: '', label: 'Other', tone: 'bg-icon' }

/** The groups that have a colour of their own, the most spent first. More than five can't be told apart: the rest are one. */
export function partsOf({ groups, days }: Pick<Report, 'groups' | 'days'>): Part[] {
  // Without the days' own amounts by group, or with one group, a bar has no parts.
  if (groups.length < 2 || !days.some((d) => d.by)) return []
  const named = groups.filter((g) => g.key !== 'others' && g.spentUsd > 0).slice(0, TONES.length)
  return [...named.map((g, at) => ({ key: g.key, label: nameOf(g), tone: TONES[at]! })), ...(groups.some((g) => g.spentUsd > 0 && !named.includes(g)) ? [REST] : [])]
}

/** What each part has of one day. What no part names goes to the rest. */
export function splitDay(by: Record<string, number> | undefined, all: number, parts: readonly Part[]) {
  if (!by || !parts.length) return undefined
  const named = parts.filter((p) => p.key).map((p) => ({ ...p, value: by[p.key] ?? 0 }))
  const rest = all - named.reduce((sum, one) => sum + one.value, 0)
  // Sums of decimals leave a crumb: under a hundredth of a cent there is no rest.
  return [...named, ...(rest > 0.0001 ? [{ ...REST, value: rest }] : [])].filter((one) => one.value > 0)
}

export const nameOf = (g: Pick<Group, 'label' | 'direct'>) => (g.direct ? `${g.label} itself` : g.label)

export const MACHINES = 'machines'
const isMachine = (key: string) => key.startsWith('boat/')

/** Cloud machines are charged like calls to a model, with a name nobody chose (`boat/…`). They are one line with their own name. */
export function foldMachines(report: Report): Report {
  const machines = report.groups.filter((g) => isMachine(g.key))
  if (!machines.length) return report
  const sum = (of: (g: Group) => number) => machines.reduce((all, g) => all + of(g), 0)
  const one: Group = { key: MACHINES, label: 'Cloud machines', calls: sum((g) => g.calls), spentUsd: sum((g) => g.spentUsd), share: sum((g) => g.share), inputTokens: sum((g) => g.inputTokens), outputTokens: sum((g) => g.outputTokens), failed: sum((g) => g.failed), errorRate: machines.length === 1 ? machines[0]!.errorRate : null }
  const days = report.days.map((d) => {
    if (!d.by) return d
    const by: Record<string, number> = {}
    for (const [key, usd] of Object.entries(d.by)) by[isMachine(key) ? MACHINES : key] = (by[isMachine(key) ? MACHINES : key] ?? 0) + usd
    return { ...d, by }
  })
  return { ...report, days, groups: [...report.groups.filter((g) => !isMachine(g.key)), one].sort((a, b) => b.spentUsd - a.spentUsd) }
}
