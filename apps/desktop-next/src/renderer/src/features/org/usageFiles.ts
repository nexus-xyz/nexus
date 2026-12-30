import type { ArtifactUsage, CloudUsage } from '@shared/rest/analytics'
import type { Report } from '@shared/rest/usage'

// The files that are made here, of the figures a page shows.

export const AUDIENCES: Record<string, string> = { org: 'Organization', teams: 'Teams', people: 'Named people', external: 'External people', public: 'Public link' }

type Line = (string | number)[]

/** A name a spreadsheet would read as a formula is held as text. */
function csv(rows: Line[]) {
  const cell = (value: string | number) => {
    const text = typeof value === 'string' && /^[=+\-@\t\r]/.test(value) ? `'${value}` : String(value)
    return /[",\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text
  }
  return rows.map((row) => row.map(cell).join(',')).join('\r\n') + '\r\n'
}

/** Every figure of Artifacts. */
export function artifactsCsv(u: ArtifactUsage, nameOf: (id: string) => string) {
  const figures: [string, number | null][] = [['Shares', u.shared], ['Pages', u.pages], ['Sessions', u.sessions === null ? null : u.sessions + (u.chats ?? 0)], ['Readers outside', u.readers], ['External opens', u.opens], ['Access requests', u.requests], ['Reports', u.reports], ['Pages created', u.made?.pages ?? null], ['Page versions', u.made?.versions ?? null]]
  return csv([
    ['figure', 'name', 'count'],
    ...figures.filter(([, n]) => n !== null).map(([name, n]) => ['Total', name, n!]),
    ...u.audiences.map((one) => ['Audience', AUDIENCES[one.key] ?? one.key, one.count]),
    ...u.authors.map((one) => ['Author', nameOf(one.userId), one.count]),
    ...u.days.map((one) => ['Shares by day', one.date, one.count ?? '']),
    ...(['member', 'external', 'public'] as const).flatMap((who) => u.views.map((one) => [`Views by day, ${who}`, one.date, one.by?.[who] ?? ''])),
  ])
}

/** Every figure of Cloud. An empty cell was not counted, which is not 0. */
export function cloudCsv(u: CloudUsage, people: readonly { name: string; sessions: number | null; hours: number | null; planHours: number | null; spentUsd: number | null }[], money: Report | null, teams: Report | null) {
  const spent = new Map(money?.days.map((d) => [d.date, d.spentUsd]))
  return csv([
    ['figure', 'name', 'machines started', 'machine hours', 'hours from the plan', 'spend in USD'],
    ['Total', '', u.sessions ?? '', u.hours ?? '', u.planHours ?? '', money?.spentUsd ?? ''],
    ...u.days.map((d) => ['Day', d.date, '', d.count ?? '', '', money ? (spent.get(d.date) ?? 0) : '']),
    ...people.map((p) => ['Person', p.name, p.sessions ?? '', p.hours ?? '', p.planHours ?? '', p.spentUsd ?? '']),
    ...(teams?.groups ?? []).map((g) => ['Team', g.key === 'unassigned' ? 'No team' : g.label, '', '', '', g.spentUsd]),
  ])
}
