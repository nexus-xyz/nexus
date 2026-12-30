import type { ReviewWarning } from '@shared/rest/repoReview'

const WHO: Record<string, string> = { operator: 'Nexus', owner: 'An owner', owner_or_admin: 'An owner or admin', author: 'The author' }

/** "You can fix this: Allow comments on GitHub", or who can. Nothing when Review names no way. */
export function whoFixes({ who, fix }: ReviewWarning, can: { owner: boolean; admin: boolean }): string | undefined {
  if (!fix) return undefined
  const yours = who === 'owner' ? can.owner : who === 'owner_or_admin' && can.admin
  return yours ? `You can fix this: ${fix}` : `${WHO[who] ?? 'Someone else'} can fix this: ${fix}`
}
