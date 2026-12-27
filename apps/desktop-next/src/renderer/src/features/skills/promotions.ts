// Who may do what with a promotion request, and how two versions are compared
// (crates/nexus-desktop-pages/src/skills_promotions_model.rs). Gateway decides again; this only hides what it refuses.

import type { Decision, Promotion } from '@shared/rest/catalog'

export interface Viewer {
  userId: string
  personal: boolean
  can(permission: string): boolean
  teams: { id: string; parentId: string; lead: boolean }[]
}

export const requests = (v: Viewer) => !!v.userId && !v.personal && v.can('skills.promote')
export const approver = (v: Viewer) => v.can('skills.approve_org') || v.can('skills.approve_team')

function mayApprove(p: Promotion, v: Viewer) {
  if (v.can('skills.approve_org')) return true
  if (p.scope !== 'team' || !v.can('skills.approve_team')) return false
  // A lead of the team or of one above it. A team outside the person's own can't be walked: Gateway says.
  let next = p.teamId
  for (let i = 0; next && i < 32; i++) {
    const team = v.teams.find((t) => t.id === next)
    if (!team) return true
    if (team.lead) return true
    next = team.parentId
  }
  return false
}

export function allows(p: Promotion, action: Decision, v: Viewer): boolean {
  if (!requests(v)) return false
  const own = v.userId === p.requestedBy
  const may = mayApprove(p, v)
  if (action === 'approve' || action === 'refuse') return p.state === 'held' && may && !own
  if (action === 'withdrawAll') return p.state === 'approved' && may
  return (p.state === 'held' && (own || may)) || (p.state === 'approved' && may)
}

const ending = (text: string) => {
  if (text.includes('\r\n')) return /[\r\n]/.test(text.replaceAll('\r\n', '')) ? 'mixed' : 'CRLF'
  return text.includes('\r') ? 'mixed' : 'LF'
}

/** The changed middle: what was removed with "-", then what was added with "+". */
export function diff(before: string, after: string): string {
  if (before === after) return 'No changes to the approved text.'
  const [a, b] = [before, after].map((text) => text.match(/[^\n]*\n|[^\n]+$/g) ?? [])
  let prefix = 0
  while (prefix < a!.length && prefix < b!.length && a![prefix] === b![prefix]) prefix++
  let suffix = 0
  while (suffix < a!.length - prefix && suffix < b!.length - prefix && a![a!.length - 1 - suffix] === b![b!.length - 1 - suffix]) suffix++
  const part = (mark: string, lines: string[]) => lines.map((line) => mark + (line.endsWith('\n') ? line : `${line}\n\\ No newline at end of file\n`)).join('')
  const [gone, added] = [a!.slice(prefix, a!.length - suffix), b!.slice(prefix, b!.length - suffix)]
  return `--- previous approved version (${ending(before)})\n+++ requested version (${ending(after)})\n@@ -${prefix + 1},${gone.length} +${prefix + 1},${added.length} @@\n${part('-', gone)}${part('+', added)}`
}

/** A name as it reads: what differs only in case, spacing, dashes or look-alike letters is the same. */
export const reads = (name: string) => name.normalize('NFKC').toLowerCase().replace(/[\s\-_.\uFEFF]/g, '').replace(/[1i]/g, 'l').replaceAll('0', 'o').replaceAll('rn', 'm')
