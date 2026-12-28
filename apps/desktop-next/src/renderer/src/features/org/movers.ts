import type { Report } from '@shared/rest/usage'

/** Reports have six decimal places, and subtraction leaves a fraction of the last one: 0.03 - 0.02 is under a cent (nexus #2805). */
const difference = (now: number, before: number) => Math.round((now - before) * 1_000_000) / 1_000_000

/** The five that changed most against the days before, among models and teams (GPUI's `movers`). */
export function movers(sets: [string, Pick<Report, 'groups'>, Pick<Report, 'groups'>][]) {
  return sets
    .flatMap(([kind, now, before]) =>
      [...new Set([...now.groups, ...before.groups].map((g) => g.key))]
        .filter((key) => key !== 'unassigned' && key !== 'others')
        .map((key) => {
          const is = now.groups.find((g) => g.key === key)
          const was = before.groups.find((g) => g.key === key)
          return { id: `${kind} ${key}`, label: (is ?? was)!.label, kind, change: difference(is?.spentUsd ?? 0, was?.spentUsd ?? 0), was: was?.spentUsd ?? 0 }
        }),
    )
    .filter((m) => Math.abs(m.change) >= 0.01)
    .sort((a, b) => Math.abs(b.change) - Math.abs(a.change))
    .slice(0, 5)
}
